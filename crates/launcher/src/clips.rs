//! Automatic clips: a rolling replay buffer while a game runs, saved on a
//! hotkey, from the overlay, or when a tracked achievement unlocks. Patina
//! drives external recorders (owner's choice, `docs/decisions.md`):
//! gpu-screen-recorder on Linux (replay mode, saved on SIGUSR1) and FFmpeg
//! on Windows (Desktop Duplication into a ring of two-second segments, cut
//! on save). Both encode on the GPU. Clips stay on this device.
//!
//! Every action on a clip takes its id from the gallery Patina lists, never
//! a path from the page, so no other file can be read or removed.

use std::path::{Path, PathBuf};
use std::sync::Mutex;
use std::time::{Duration, SystemTime};

use serde::Serialize;
use tauri::{AppHandle, Emitter, Manager};
use tokio::process::{Child, Command};
use ts_rs::TS;

use crate::db::now_seconds;
use crate::error::{CommandError, CommandResult, ErrorCode};
use crate::settings::Settings;
use crate::state::AppState;

const CLIPS_DIR: &str = "clips";
const BUFFER_DIR: &str = "clip-buffer";
const CLIPS_EVENT: &str = "clips-changed";
pub use patina_inject::snapshot::SAVE_CLIP_FLAG;
const WATCH_INTERVAL: Duration = Duration::from_secs(2);
const ACHIEVEMENT_POLL: Duration = Duration::from_secs(15);
/// How long a recorder may take to write a saved clip.
const SAVE_TIMEOUT: Duration = Duration::from_secs(30);
const SAVE_POLL: Duration = Duration::from_millis(250);
/// A recorder that quits this fast could not open its encoder.
const START_PROBE: Duration = Duration::from_secs(3);
const FRAMERATE: u32 = 60;
const STEAM_TIMEOUT: Duration = Duration::from_secs(10);
const GSR_PROGRAM: &str = "gpu-screen-recorder";
const GSR_FLATPAK: &str = "com.dec05eba.gpu_screen_recorder";
const FLATPAK_TIMEOUT: Duration = Duration::from_secs(10);
/// FFmpeg cuts the buffer into segments this long, in seconds.
const SEGMENT_SECONDS: u32 = 2;
/// Hardware encoders tried in order; each takes the Desktop Duplication frames.
const WINDOWS_ENCODERS: [&str; 2] = ["h264_nvenc", "h264_amf"];

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, TS)]
#[serde(rename_all = "snake_case")]
#[ts(export)]
pub enum ClipTrigger {
    Hotkey,
    Achievement,
    Overlay,
}

impl ClipTrigger {
    fn as_str(self) -> &'static str {
        match self {
            Self::Hotkey => "hotkey",
            Self::Achievement => "achievement",
            Self::Overlay => "overlay",
        }
    }

    fn parse(text: &str) -> Self {
        match text {
            "achievement" => Self::Achievement,
            "overlay" => Self::Overlay,
            _ => Self::Hotkey,
        }
    }
}

#[derive(Debug, Clone, Serialize, TS)]
#[ts(export)]
pub struct Clip {
    #[ts(type = "number")]
    pub id: i64,
    pub game_id: String,
    pub path: String,
    pub trigger: ClipTrigger,
    #[ts(type = "number")]
    pub size_bytes: i64,
    #[ts(type = "number")]
    pub created_at: i64,
}

/// What can record on this computer.
#[derive(Debug, Clone, Serialize, TS)]
#[serde(tag = "kind", rename_all = "snake_case")]
#[ts(export)]
pub enum RecorderStatus {
    /// gpu-screen-recorder from the system or Flatpak.
    GpuScreenRecorder { is_flatpak: bool },
    /// FFmpeg on Windows; `is_patina` when Patina downloaded it.
    Ffmpeg { is_patina: bool },
    /// Nothing found: Linux points at gpu-screen-recorder, Windows offers
    /// to download FFmpeg.
    Missing { can_install: bool },
}

#[derive(Debug, Clone, PartialEq, Eq)]
enum Tool {
    GpuScreenRecorder { program: PathBuf, is_flatpak: bool },
    Ffmpeg { program: PathBuf, is_patina: bool },
}

struct Recording {
    child: Child,
    tool: Tool,
    game_id: String,
    buffer: PathBuf,
    seconds: u32,
}

/// The running recorder, and a flag that asks the watcher to start over
/// with new settings.
#[derive(Default)]
pub struct ClipControl {
    recording: tokio::sync::Mutex<Option<Recording>>,
    restart: Mutex<bool>,
}

impl ClipControl {
    /// A replay buffer is running, so a clip can be saved.
    pub async fn is_recording(&self) -> bool {
        self.recording.lock().await.is_some()
    }

    pub fn restart(&self) {
        *self.restart.lock().expect("clip lock is never poisoned") = true;
    }

    fn take_restart(&self) -> bool {
        std::mem::take(&mut *self.restart.lock().expect("clip lock is never poisoned"))
    }
}

/// Saves a clip in the background; the gallery and a notification follow.
pub fn request_save(app: &AppHandle, trigger: ClipTrigger) {
    let app = app.clone();
    tauri::async_runtime::spawn(async move {
        if let Err(error) = save(&app, trigger).await {
            tracing::warn!(?error, "could not save a clip");
        }
    });
}

fn search_path(program: &str) -> Option<PathBuf> {
    let paths = std::env::var_os("PATH")?;
    std::env::split_paths(&paths)
        .map(|folder| folder.join(program))
        .find(|candidate| candidate.is_file())
}

fn patina_ffmpeg(data_dir: &Path) -> PathBuf {
    data_dir.join("tools").join("ffmpeg").join("ffmpeg.exe")
}

async fn has_flatpak_recorder() -> bool {
    let Some(flatpak) = search_path("flatpak") else {
        return false;
    };
    let mut command = crate::host::async_command(flatpak);
    command
        .args(["info", GSR_FLATPAK])
        .stdout(std::process::Stdio::null())
        .stderr(std::process::Stdio::null())
        .kill_on_drop(true);
    matches!(
        tokio::time::timeout(FLATPAK_TIMEOUT, command.status()).await,
        Ok(Ok(status)) if status.success()
    )
}

async fn find_tool(data_dir: &Path) -> Option<Tool> {
    if cfg!(windows) {
        let bundled = patina_ffmpeg(data_dir);
        if bundled.is_file() {
            return Some(Tool::Ffmpeg {
                program: bundled,
                is_patina: true,
            });
        }
        return search_path("ffmpeg.exe").map(|program| Tool::Ffmpeg {
            program,
            is_patina: false,
        });
    }
    if let Some(program) = search_path(GSR_PROGRAM) {
        return Some(Tool::GpuScreenRecorder {
            program,
            is_flatpak: false,
        });
    }
    if has_flatpak_recorder().await {
        return search_path("flatpak").map(|program| Tool::GpuScreenRecorder {
            program,
            is_flatpak: true,
        });
    }
    None
}

pub async fn recorder_status(state: &AppState) -> RecorderStatus {
    match find_tool(&state.paths.data_dir).await {
        Some(Tool::GpuScreenRecorder { is_flatpak, .. }) => {
            RecorderStatus::GpuScreenRecorder { is_flatpak }
        }
        Some(Tool::Ffmpeg { is_patina, .. }) => RecorderStatus::Ffmpeg { is_patina },
        None => RecorderStatus::Missing {
            can_install: cfg!(windows),
        },
    }
}

/// gpu-screen-recorder's arguments for a replay buffer of `seconds`.
fn gsr_arguments(seconds: u32, buffer: &Path, has_audio: bool) -> Vec<String> {
    let mut arguments = vec![
        "-w".to_owned(),
        "screen".to_owned(),
        "-f".to_owned(),
        FRAMERATE.to_string(),
        "-c".to_owned(),
        "mp4".to_owned(),
        "-r".to_owned(),
        seconds.to_string(),
        "-o".to_owned(),
        buffer.to_string_lossy().into_owned(),
    ];
    if has_audio {
        arguments.extend(["-a".to_owned(), "default_output".to_owned()]);
    }
    arguments
}

/// Segments kept: the buffer, one being written, and one to spare.
fn segment_count(seconds: u32) -> u32 {
    seconds.div_ceil(SEGMENT_SECONDS) + 2
}

/// FFmpeg's arguments: the desktop, encoded on the GPU, into a ring of
/// segments in `buffer`.
fn ffmpeg_arguments(seconds: u32, buffer: &Path, encoder: &str) -> Vec<String> {
    let pattern = buffer.join("segment%03d.ts");
    vec![
        "-hide_banner".to_owned(),
        "-loglevel".to_owned(),
        "error".to_owned(),
        "-f".to_owned(),
        "lavfi".to_owned(),
        "-i".to_owned(),
        format!("ddagrab=framerate={FRAMERATE}"),
        "-c:v".to_owned(),
        encoder.to_owned(),
        // A keyframe at every segment start, so any segment can open a clip.
        "-g".to_owned(),
        (FRAMERATE * SEGMENT_SECONDS).to_string(),
        "-f".to_owned(),
        "segment".to_owned(),
        "-segment_time".to_owned(),
        SEGMENT_SECONDS.to_string(),
        "-segment_wrap".to_owned(),
        segment_count(seconds).to_string(),
        "-reset_timestamps".to_owned(),
        "1".to_owned(),
        pattern.to_string_lossy().into_owned(),
    ]
}

fn command(program: &Path) -> Command {
    let mut command = crate::host::async_command(program);
    command
        .stdin(std::process::Stdio::null())
        .stdout(std::process::Stdio::null())
        .stderr(std::process::Stdio::null())
        .kill_on_drop(true);
    #[cfg(windows)]
    {
        /// No console window flashes over the game.
        const CREATE_NO_WINDOW: u32 = 0x0800_0000;
        command.creation_flags(CREATE_NO_WINDOW);
    }
    command
}

/// Starts a recorder, or `None` when it quits at once (no encoder).
async fn spawn_checked(mut command: Command) -> CommandResult<Option<Child>> {
    let mut child = command.spawn()?;
    match tokio::time::timeout(START_PROBE, child.wait()).await {
        Ok(Ok(status)) => {
            tracing::info!(%status, "clip recorder quit at start");
            Ok(None)
        }
        Ok(Err(error)) => Err(error.into()),
        Err(_) => Ok(Some(child)),
    }
}

async fn start(
    state: &AppState,
    settings: &Settings,
    game_id: &str,
) -> CommandResult<Option<Recording>> {
    let Some(tool) = find_tool(&state.paths.data_dir).await else {
        return Ok(None);
    };
    let buffer = state.paths.data_dir.join(BUFFER_DIR);
    if buffer.exists() {
        tokio::fs::remove_dir_all(&buffer).await?;
    }
    tokio::fs::create_dir_all(&buffer).await?;
    let seconds = settings.clip_seconds;
    let child = match &tool {
        Tool::GpuScreenRecorder {
            program,
            is_flatpak,
        } => {
            let mut command = command(program);
            if *is_flatpak {
                command.args(["run", &format!("--command={GSR_PROGRAM}"), GSR_FLATPAK]);
            }
            command.args(gsr_arguments(seconds, &buffer, settings.clip_audio));
            spawn_checked(command).await?
        }
        Tool::Ffmpeg { program, .. } => {
            let mut started = None;
            for encoder in WINDOWS_ENCODERS {
                let mut command = command(program);
                command.args(ffmpeg_arguments(seconds, &buffer, encoder));
                started = spawn_checked(command).await?;
                if started.is_some() {
                    tracing::info!(encoder, "clip recorder started");
                    break;
                }
            }
            started
        }
    };
    Ok(child.map(|child| Recording {
        child,
        tool,
        game_id: game_id.to_owned(),
        buffer,
        seconds,
    }))
}

async fn stop(mut recording: Recording) {
    #[cfg(unix)]
    if let Some(pid) = recording.child.id() {
        // SIGINT lets gpu-screen-recorder close its files.
        signal_tree(pid, rustix::process::Signal::INT);
        if tokio::time::timeout(SAVE_TIMEOUT, recording.child.wait())
            .await
            .is_ok()
        {
            let _ = tokio::fs::remove_dir_all(&recording.buffer).await;
            return;
        }
    }
    if let Err(error) = recording.child.kill().await {
        tracing::warn!(%error, "could not stop the clip recorder");
    }
    let _ = tokio::fs::remove_dir_all(&recording.buffer).await;
}

/// Signals the recorder: the child itself, or under Flatpak the
/// gpu-screen-recorder processes started under it, never anyone else's.
#[cfg(unix)]
fn signal_tree(root: u32, signal: rustix::process::Signal) {
    use sysinfo::{Pid, ProcessRefreshKind, RefreshKind, System};
    let mut targets = vec![root];
    let system = match System::new_with_specifics(
        RefreshKind::nothing().with_processes(ProcessRefreshKind::nothing()),
    ) {
        Ok(system) => Some(system),
        Err(error) => {
            // The child alone still gets the signal: enough outside Flatpak.
            tracing::debug!(%error, "cannot list processes for the clip recorder");
            None
        }
    };
    let processes = system.as_ref().map(System::processes).into_iter().flatten();
    let root_pid = Pid::from_u32(root);
    for (pid, process) in processes {
        let mut parent = process.parent();
        let mut depth = 0;
        while let Some(current) = parent
            && depth < 8
        {
            if current == root_pid {
                if process.name() == GSR_PROGRAM {
                    targets.push(pid.as_u32());
                }
                break;
            }
            parent = system
                .as_ref()
                .and_then(|system| system.process(current))
                .and_then(sysinfo::Process::parent);
            depth += 1;
        }
    }
    for target in targets {
        let Some(pid) = i32::try_from(target)
            .ok()
            .and_then(rustix::process::Pid::from_raw)
        else {
            continue;
        };
        if let Err(error) = rustix::process::kill_process(pid, signal) {
            tracing::debug!(%error, "clip recorder signal not delivered");
        }
    }
}

/// Keeps the recorder running while a tracked game does.
pub async fn run(app: AppHandle) {
    let mut last_poll = tokio::time::Instant::now();
    let mut unlocks: Option<(String, usize)> = None;
    loop {
        tokio::time::sleep(WATCH_INTERVAL).await;
        let state = app.state::<AppState>();
        let settings = match crate::db::load_settings(&state.pool).await {
            Ok(settings) => settings,
            Err(error) => {
                tracing::warn!(%error, "clip settings unreadable");
                continue;
            }
        };
        let playing = state
            .running
            .lock()
            .expect("running lock is never poisoned")
            .iter()
            .find(|(_, running)| running.is_tracked)
            .map(|(game_id, _)| game_id.clone());
        let wanted = playing.filter(|_| settings.clips_enabled);
        let is_restart = state.clips.take_restart();
        let mut recording = state.clips.recording.lock().await;
        let is_current = matches!(
            (&*recording, &wanted),
            (Some(current), Some(game_id)) if &current.game_id == game_id
        );
        let has_quit = match recording.as_mut() {
            Some(current) => !matches!(current.child.try_wait(), Ok(None)),
            None => false,
        };
        if is_current && !is_restart && !has_quit {
            drop(recording);
            if settings.clip_on_achievement && last_poll.elapsed() >= ACHIEVEMENT_POLL {
                last_poll = tokio::time::Instant::now();
                if let Some(game_id) = &wanted
                    && check_unlocks(&state, game_id, &mut unlocks).await
                {
                    request_save(&app, ClipTrigger::Achievement);
                }
            }
            continue;
        }
        if let Some(current) = recording.take() {
            stop(current).await;
        }
        unlocks = None;
        let Some(game_id) = wanted else {
            continue;
        };
        match start(&state, &settings, &game_id).await {
            Ok(started) => *recording = started,
            Err(error) => tracing::warn!(?error, "could not start the clip recorder"),
        }
        if recording.is_none() {
            // Nothing to record with, or no encoder: try again later, not every two seconds.
            drop(recording);
            tokio::time::sleep(WATCH_INTERVAL * 30).await;
        }
    }
}

/// Whether the Steam account unlocked something in the running game since
/// the last look. Only Steam copies, with the user's Web API key.
async fn check_unlocks(
    state: &AppState,
    game_id: &str,
    known: &mut Option<(String, usize)>,
) -> bool {
    match steam_unlock_count(state, game_id).await {
        Ok(Some(count)) => {
            let previous = known.replace((game_id.to_owned(), count));
            matches!(previous, Some((previous_game, previous_count)) if previous_game == game_id && count > previous_count)
        }
        Ok(None) => false,
        Err(error) => {
            tracing::debug!(?error, "achievement check for clips failed");
            false
        }
    }
}

async fn steam_unlock_count(state: &AppState, game_id: &str) -> CommandResult<Option<usize>> {
    let app_id = sqlx::query_scalar!(
        "SELECT external_id FROM game_sources WHERE game_id = ? AND store = 'steam' LIMIT 1",
        game_id
    )
    .fetch_optional(&state.pool)
    .await?;
    let Some(app_id) = app_id else {
        return Ok(None);
    };
    let key =
        tokio::task::spawn_blocking(|| crate::secrets::get(crate::secrets::Secret::SteamWebApiKey))
            .await??;
    let Some(key) = key else {
        return Ok(None);
    };
    let account = tokio::task::spawn_blocking(|| {
        patina_importers::steam::SteamSource::detect().and_then(|steam| steam.most_recent_account())
    })
    .await?;
    let Some(account) = account else {
        return Ok(None);
    };
    let unlocks = tokio::time::timeout(
        STEAM_TIMEOUT,
        patina_metadata::steam_achievements::player_unlocks(&state.http, &key, &account, &app_id),
    )
    .await
    .map_err(|_| CommandError::new(ErrorCode::Network, "Steam did not answer in time"))?
    .map_err(|error| CommandError::new(ErrorCode::Network, error.to_string()))?;
    Ok(Some(unlocks.len()))
}

/// Files directly in `folder` with their modification time, oldest first.
fn files_by_age(folder: &Path, extension: &str) -> std::io::Result<Vec<(SystemTime, PathBuf)>> {
    let mut files = Vec::new();
    for entry in std::fs::read_dir(folder)? {
        let entry = entry?;
        let path = entry.path();
        let metadata = entry.metadata()?;
        if metadata.is_file() && path.extension().is_some_and(|found| found == extension) {
            files.push((metadata.modified()?, path));
        }
    }
    files.sort();
    Ok(files)
}

/// The newest segments that make up the last `seconds`, leaving out the
/// one FFmpeg is still writing.
fn segments_for_clip(segments: &[(SystemTime, PathBuf)], seconds: u32) -> Vec<PathBuf> {
    let Some((_, finished)) = segments.split_last() else {
        return Vec::new();
    };
    let wanted = usize::try_from(seconds.div_ceil(SEGMENT_SECONDS)).unwrap_or(usize::MAX);
    let skip = finished.len().saturating_sub(wanted);
    finished[skip..]
        .iter()
        .map(|(_, path)| path.clone())
        .collect()
}

/// FFmpeg's concat list for `segments`, quoting each path.
fn concat_list(segments: &[PathBuf]) -> String {
    segments
        .iter()
        .map(|path| {
            let text = path
                .to_string_lossy()
                .replace('\\', "/")
                .replace('\'', "'\\''");
            format!("file '{text}'\n")
        })
        .collect()
}

/// Asks the recorder for a clip and waits for its file.
async fn cut(recording: &Recording, staging: &Path) -> CommandResult<PathBuf> {
    match &recording.tool {
        Tool::GpuScreenRecorder { .. } => {
            let asked_at = SystemTime::now();
            #[cfg(unix)]
            if let Some(pid) = recording.child.id() {
                signal_tree(pid, rustix::process::Signal::USR1);
            }
            wait_for_new_file(&recording.buffer, asked_at).await
        }
        Tool::Ffmpeg { program, .. } => {
            let buffer = recording.buffer.clone();
            let seconds = recording.seconds;
            let segments = tokio::task::spawn_blocking(move || {
                files_by_age(&buffer, "ts").map(|files| segments_for_clip(&files, seconds))
            })
            .await??;
            if segments.is_empty() {
                return Err(CommandError::new(
                    ErrorCode::NotFound,
                    "nothing recorded yet",
                ));
            }
            let list = staging.join("segments.txt");
            tokio::fs::write(&list, concat_list(&segments)).await?;
            let output = staging.join(format!("clip-{}.mp4", now_seconds()));
            let mut command = command(program);
            command.args([
                "-hide_banner",
                "-loglevel",
                "error",
                "-f",
                "concat",
                "-safe",
                "0",
                "-i",
            ]);
            command.arg(&list).args(["-c", "copy", "-y"]).arg(&output);
            let status = tokio::time::timeout(SAVE_TIMEOUT, command.status())
                .await
                .map_err(|_| {
                    CommandError::new(ErrorCode::Internal, "FFmpeg took too long to save the clip")
                })??;
            let _ = tokio::fs::remove_file(&list).await;
            if !status.success() {
                return Err(CommandError::new(
                    ErrorCode::Internal,
                    "FFmpeg could not save the clip",
                ));
            }
            Ok(output)
        }
    }
}

/// gpu-screen-recorder writes the clip into its output folder: the first
/// new video whose size stops changing.
async fn wait_for_new_file(folder: &Path, asked_at: SystemTime) -> CommandResult<PathBuf> {
    let deadline = tokio::time::Instant::now() + SAVE_TIMEOUT;
    let mut last_size: Option<(PathBuf, u64)> = None;
    while tokio::time::Instant::now() < deadline {
        tokio::time::sleep(SAVE_POLL).await;
        let folder = folder.to_owned();
        let newest = tokio::task::spawn_blocking(move || {
            files_by_age(&folder, "mp4").map(|files| files.into_iter().last())
        })
        .await??;
        let Some((modified, path)) = newest else {
            continue;
        };
        if modified < asked_at {
            continue;
        }
        let size = tokio::fs::metadata(&path).await?.len();
        if size > 0 && last_size.as_ref() == Some(&(path.clone(), size)) {
            return Ok(path);
        }
        last_size = Some((path, size));
    }
    Err(CommandError::new(
        ErrorCode::Internal,
        "the recorder did not save a clip in time",
    ))
}

pub async fn save(app: &AppHandle, trigger: ClipTrigger) -> CommandResult<Clip> {
    let state = app.state::<AppState>();
    let guard = state.clips.recording.lock().await;
    let Some(recording) = guard.as_ref() else {
        return Err(CommandError::new(
            ErrorCode::NotFound,
            "no replay buffer is running",
        ));
    };
    let game_id = recording.game_id.clone();
    let folder = state.paths.data_dir.join(CLIPS_DIR).join(&game_id);
    tokio::fs::create_dir_all(&folder).await?;
    let made = cut(recording, &folder).await?;
    drop(guard);
    let created_at = now_seconds();
    let destination = folder.join(format!("clip-{created_at}-{}.mp4", trigger.as_str()));
    if made != destination {
        tokio::fs::rename(&made, &destination)
            .await
            .or_else(|_| std::fs::copy(&made, &destination).map(|_| ()))?;
        let _ = tokio::fs::remove_file(&made).await;
    }
    let size_bytes =
        i64::try_from(tokio::fs::metadata(&destination).await?.len()).unwrap_or(i64::MAX);
    let path = destination.to_string_lossy().into_owned();
    let profile_id = state.profile_id();
    let trigger_text = trigger.as_str();
    let id = sqlx::query_scalar!(
        r#"INSERT INTO clips (profile_id, game_id, path, trigger, size_bytes, created_at)
           VALUES (?, ?, ?, ?, ?, ?) RETURNING id AS "id!""#,
        profile_id,
        game_id,
        path,
        trigger_text,
        size_bytes,
        created_at
    )
    .fetch_one(&state.pool)
    .await?;
    let _ = app.emit(CLIPS_EVENT, &game_id);
    tracing::info!(trigger = trigger_text, "clip saved");
    Ok(Clip {
        id,
        game_id,
        path,
        trigger,
        size_bytes,
        created_at,
    })
}

pub async fn list(state: &AppState, game_id: &str) -> CommandResult<Vec<Clip>> {
    let profile_id = state.profile_id();
    let rows = sqlx::query!(
        r#"SELECT id AS "id!", game_id, path, trigger, size_bytes, created_at FROM clips
           WHERE game_id = ? AND profile_id = ? ORDER BY created_at DESC"#,
        game_id,
        profile_id
    )
    .fetch_all(&state.pool)
    .await?;
    Ok(rows
        .into_iter()
        .filter(|row| Path::new(&row.path).is_file())
        .map(|row| Clip {
            id: row.id,
            game_id: row.game_id,
            path: row.path,
            trigger: ClipTrigger::parse(&row.trigger),
            size_bytes: row.size_bytes,
            created_at: row.created_at,
        })
        .collect())
}

pub async fn delete(state: &AppState, clip_id: i64) -> CommandResult<()> {
    let profile_id = state.profile_id();
    let path = sqlx::query_scalar!(
        "SELECT path FROM clips WHERE id = ? AND profile_id = ?",
        clip_id,
        profile_id
    )
    .fetch_optional(&state.pool)
    .await?
    .ok_or_else(|| CommandError::not_found("clip"))?;
    match tokio::fs::remove_file(&path).await {
        Ok(()) => {}
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => {}
        Err(error) => return Err(error.into()),
    }
    sqlx::query!("DELETE FROM clips WHERE id = ?", clip_id)
        .execute(&state.pool)
        .await?;
    Ok(())
}

const SCREENSHOT_TIMEOUT: Duration = Duration::from_secs(20);

/// gpu-screen-recorder takes one picture when the output is an image
/// (`man gpu-screen-recorder`: `-w screen -o screenshot.jpg`).
fn gsr_screenshot_arguments(path: &Path) -> Vec<String> {
    vec![
        "-w".to_owned(),
        "screen".to_owned(),
        "-o".to_owned(),
        path.to_string_lossy().into_owned(),
    ]
}

/// One frame of the main display through `ddagrab`, copied off the graphics
/// card for the PNG encoder (FFmpeg's `ddagrab` documentation).
fn ffmpeg_screenshot_arguments(path: &Path) -> Vec<String> {
    [
        "-hide_banner",
        "-loglevel",
        "error",
        "-filter_complex",
        "ddagrab=output_idx=0,hwdownload,format=bgra",
        "-frames:v",
        "1",
        "-y",
    ]
    .into_iter()
    .map(str::to_owned)
    .chain([path.to_string_lossy().into_owned()])
    .collect()
}

/// A picture of the screen into the game's Patina gallery folder, taken
/// with the clip recorder.
pub async fn screenshot(state: &AppState, game_id: &str) -> CommandResult<PathBuf> {
    let Some(tool) = find_tool(&state.paths.data_dir).await else {
        return Err(CommandError::new(
            ErrorCode::NotInstalled,
            "screenshots need the clip recorder",
        ));
    };
    let folder = crate::screenshots::patina_folder(state, game_id)?;
    tokio::fs::create_dir_all(&folder).await?;
    let path = folder.join(format!("patina-{}.png", now_seconds()));
    let mut command = match &tool {
        Tool::GpuScreenRecorder {
            program,
            is_flatpak,
        } => {
            let mut command = command(program);
            if *is_flatpak {
                command.args(["run", &format!("--command={GSR_PROGRAM}"), GSR_FLATPAK]);
            }
            command.args(gsr_screenshot_arguments(&path));
            command
        }
        Tool::Ffmpeg { program, .. } => {
            let mut command = command(program);
            command.args(ffmpeg_screenshot_arguments(&path));
            command
        }
    };
    let status = tokio::time::timeout(SCREENSHOT_TIMEOUT, command.status())
        .await
        .map_err(|_| {
            CommandError::new(ErrorCode::LaunchFailed, "the screenshot took too long")
        })??;
    if !status.success() || !path.is_file() {
        return Err(CommandError::new(
            ErrorCode::LaunchFailed,
            "the recorder could not take a screenshot",
        ));
    }
    Ok(path)
}

/// BtbN's FFmpeg builds: a GPL build of the 8.1 branch and the release's checksums.
const FFMPEG_RELEASE: &str = "https://github.com/BtbN/FFmpeg-Builds/releases/download/latest";
const FFMPEG_ASSET: &str = "ffmpeg-n8.1-latest-win64-gpl-8.1.zip";
const FFMPEG_CHECKSUMS: &str = "checksums.sha256";
const MAX_FFMPEG_BYTES: u64 = 400 * 1024 * 1024;

/// The SHA-256 the checksum file gives for `asset` (`<hex>  <name>` lines).
fn checksum_for(checksums: &str, asset: &str) -> Option<String> {
    checksums.lines().find_map(|line| {
        let (hash, name) = line.split_once(char::is_whitespace)?;
        let name = name.trim().trim_start_matches('*');
        let is_hash = hash.len() == 64 && hash.bytes().all(|byte| byte.is_ascii_hexdigit());
        (name == asset && is_hash).then(|| hash.to_ascii_lowercase())
    })
}

/// Downloads FFmpeg for clips on Windows, checked against the release's
/// SHA-256 before anything is unpacked. Only `ffmpeg.exe` is kept.
pub async fn install_ffmpeg(state: &AppState) -> CommandResult<()> {
    if !cfg!(windows) {
        return Err(CommandError::new(
            ErrorCode::InvalidInput,
            "Patina downloads FFmpeg on Windows only",
        ));
    }
    let checksums =
        crate::http::get_text(&state.http, &format!("{FFMPEG_RELEASE}/{FFMPEG_CHECKSUMS}"))
            .await?
            .ok_or_else(|| {
                CommandError::new(ErrorCode::Network, "the FFmpeg checksums are missing")
            })?;
    let expected = checksum_for(&checksums, FFMPEG_ASSET).ok_or_else(|| {
        CommandError::new(
            ErrorCode::Network,
            "the FFmpeg build is not in its checksums",
        )
    })?;
    let target = patina_ffmpeg(&state.paths.data_dir);
    let folder = target
        .parent()
        .map(Path::to_path_buf)
        .ok_or_else(|| CommandError::new(ErrorCode::Internal, "no tools folder"))?;
    tokio::fs::create_dir_all(&folder).await?;
    let archive = folder.join("ffmpeg-download.zip");
    let is_found = crate::http::download_to(
        &state.http,
        &format!("{FFMPEG_RELEASE}/{FFMPEG_ASSET}"),
        &archive,
        MAX_FFMPEG_BYTES,
        |_, _| {},
    )
    .await?;
    if !is_found {
        return Err(CommandError::new(
            ErrorCode::Network,
            "the FFmpeg build is missing",
        ));
    }
    tokio::task::spawn_blocking(move || {
        let result = unpack_checked(&archive, &folder, &target, &expected);
        let _ = std::fs::remove_file(&archive);
        let _ = std::fs::remove_dir_all(folder.join("unpacked"));
        result
    })
    .await??;
    tracing::info!("FFmpeg installed for clips");
    Ok(())
}

fn unpack_checked(
    archive: &Path,
    folder: &Path,
    target: &Path,
    expected: &str,
) -> CommandResult<()> {
    use sha2::{Digest, Sha256};
    use std::io::Read;
    let mut file = std::fs::File::open(archive)?;
    let mut hasher = Sha256::new();
    let mut chunk = vec![0_u8; 1024 * 1024];
    loop {
        let read = file.read(&mut chunk)?;
        if read == 0 {
            break;
        }
        hasher.update(&chunk[..read]);
    }
    let actual: String = hasher
        .finalize()
        .iter()
        .map(|byte| format!("{byte:02x}"))
        .collect();
    if actual != expected {
        return Err(CommandError::new(
            ErrorCode::Network,
            "the FFmpeg download does not match its checksum",
        ));
    }
    let unpacked = folder.join("unpacked");
    std::fs::create_dir_all(&unpacked)?;
    patina_emulators::archive::unpack_zip(archive, &unpacked)?;
    let program = walkdir::WalkDir::new(&unpacked)
        .max_depth(4)
        .into_iter()
        .filter_map(Result::ok)
        .find(|entry| {
            entry.file_type().is_file() && entry.file_name().eq_ignore_ascii_case("ffmpeg.exe")
        })
        .map(walkdir::DirEntry::into_path)
        .ok_or_else(|| {
            CommandError::new(ErrorCode::Network, "the FFmpeg build has no ffmpeg.exe")
        })?;
    std::fs::rename(&program, target).or_else(|_| std::fs::copy(&program, target).map(|_| ()))?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn replay_mode_asks_for_the_buffer_length() {
        let arguments = gsr_arguments(30, Path::new("/tmp/buffer"), true);
        let joined = arguments.join(" ");
        assert!(joined.contains("-r 30"));
        assert!(joined.contains("-o /tmp/buffer"));
        assert!(joined.contains("-c mp4"));
        assert!(joined.ends_with("-a default_output"));
        assert!(!gsr_arguments(30, Path::new("/b"), false).contains(&"-a".to_owned()));
    }

    #[test]
    fn the_ffmpeg_ring_holds_the_buffer_and_two_spare_segments() {
        assert_eq!(segment_count(30), 17);
        assert_eq!(segment_count(31), 18);
        let arguments = ffmpeg_arguments(30, Path::new("buffer"), "h264_nvenc").join(" ");
        assert!(arguments.contains("ddagrab=framerate=60"));
        assert!(arguments.contains("-c:v h264_nvenc"));
        assert!(arguments.contains("-segment_wrap 17"));
        assert!(arguments.contains("-g 120"));
    }

    #[test]
    fn a_clip_takes_the_newest_finished_segments() {
        let at = |seconds: u64| SystemTime::UNIX_EPOCH + Duration::from_secs(seconds);
        let segments: Vec<(SystemTime, PathBuf)> = (0..10)
            .map(|index| (at(index), PathBuf::from(format!("segment{index:03}.ts"))))
            .collect();
        let chosen = segments_for_clip(&segments, 6);
        assert_eq!(
            chosen,
            vec![
                PathBuf::from("segment006.ts"),
                PathBuf::from("segment007.ts"),
                PathBuf::from("segment008.ts"),
            ],
            "the newest, still being written, is left out"
        );
        assert!(segments_for_clip(&segments[..1], 6).is_empty());
        assert_eq!(segments_for_clip(&segments[..3], 60).len(), 2);
    }

    #[test]
    fn concat_lists_quote_paths() {
        let list = concat_list(&[PathBuf::from("C:\\clips\\it's.ts")]);
        assert_eq!(list, "file 'C:/clips/it'\\''s.ts'\n");
    }

    #[test]
    fn screenshots_ask_for_one_picture() {
        let path = Path::new("shot.png");
        assert_eq!(
            gsr_screenshot_arguments(path),
            ["-w", "screen", "-o", "shot.png"]
        );
        let ffmpeg = ffmpeg_screenshot_arguments(path);
        assert_eq!(ffmpeg.last().map(String::as_str), Some("shot.png"));
        assert!(ffmpeg.windows(2).any(|pair| pair == ["-frames:v", "1"]));
    }

    #[test]
    fn finds_the_build_in_the_checksums() {
        let hash = "ab".repeat(32);
        let checksums = format!(
            "{}  ffmpeg-master-latest-win64-gpl.zip\n{hash}  {FFMPEG_ASSET}\n",
            "cd".repeat(32)
        );
        assert_eq!(checksum_for(&checksums, FFMPEG_ASSET), Some(hash));
        assert_eq!(checksum_for("nothing here", FFMPEG_ASSET), None);
        assert_eq!(
            checksum_for(&format!("short  {FFMPEG_ASSET}"), FFMPEG_ASSET),
            None
        );
    }
}
