//! Session reports (section 8.14): with reports on, a game Patina starts on
//! Linux runs with MangoHud logging every frame into a folder of its own.
//! When the game ends the log becomes a report on the game page (average
//! and 1 % low frame rate, stutters, temperatures, a chart) and the log is
//! deleted. A person may share a report's summary with the Depot.

use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::{LazyLock, Mutex};

use patina_core::emulator_data::HardwarePreset;
use patina_core::performance::{GamePerformance, NewPerformanceReport};
use serde::Serialize;
use ts_rs::TS;

use crate::error::{CommandError, CommandResult, ErrorCode};
use crate::frame_log;
use crate::mangohud;
use crate::state::AppState;

const SESSIONS_DIR: &str = "performance";
const CONFIG_FILE: &str = "MangoHud.conf";
/// Logs past this are not read: hours of play at a high frame rate fit.
const MAX_LOG_BYTES: u64 = 1024 * 1024 * 1024;
const SUMMARY_SUFFIX: &str = "_summary.csv";
const REPORTS_SHOWN: i64 = 20;

/// Sent when a session's report is ready, or there will be none.
pub const REPORT_EVENT: &str = "performance-report";

#[derive(Debug, Clone, Serialize, TS)]
#[ts(export)]
pub struct ReportEvent {
    pub game_id: String,
}

/// A running session's MangoHud config, rewritten when the quick menu
/// changes its look.
#[derive(Debug, Clone)]
struct LiveConfig {
    path: PathBuf,
    log_folder: Option<PathBuf>,
    is_overlay_shown: bool,
    look: mangohud::Look,
}

static LIVE: LazyLock<Mutex<HashMap<String, LiveConfig>>> =
    LazyLock::new(|| Mutex::new(HashMap::new()));

fn live() -> std::sync::MutexGuard<'static, HashMap<String, LiveConfig>> {
    LIVE.lock().expect("performance lock is never poisoned")
}

/// MangoHud runs in the game, so the quick menu can change its look.
pub fn has_mangohud(game_id: &str) -> bool {
    live().contains_key(game_id)
}

/// The look of the game's running session.
pub fn live_look(game_id: &str) -> Option<mangohud::Look> {
    live().get(game_id).map(|config| config.look)
}

/// Changes the running game's frame rate cap or MangoHud look now, and
/// keeps it for the game's next launch.
pub async fn change_look(
    state: &AppState,
    game_id: &str,
    change: impl FnOnce(&mut mangohud::Look),
) -> CommandResult<()> {
    let mut settings = crate::system_profile::for_game(state, game_id).await?;
    let mut look = mangohud::Look {
        hud: settings.hud_preset,
        fps_limit: settings.fps_limit,
    };
    change(&mut look);
    settings.hud_preset = look.hud;
    settings.fps_limit = look.fps_limit;
    crate::system_profile::set_for_game(state, game_id, &settings).await?;
    let config = live().get_mut(game_id).map(|config| {
        config.look = look;
        config.clone()
    });
    let Some(config) = config else {
        return Ok(());
    };
    let text = mangohud::config_text(
        config.log_folder.as_deref(),
        config.is_overlay_shown,
        config.look,
    );
    // Written in place: MangoHud watches this file, not its folder.
    tokio::fs::write(&config.path, text).await?;
    Ok(())
}

/// What Patina set up for one session.
#[derive(Debug, Clone)]
pub struct PerformanceSession {
    dir: PathBuf,
    is_logging: bool,
    emulator_id: Option<String>,
    settings_preset: Option<HardwarePreset>,
}

#[derive(Debug, Clone, Serialize, TS)]
#[ts(export)]
pub struct PerformanceTools {
    /// Session reports and MangoHud work on Linux only.
    pub is_supported: bool,
    pub mangohud: mangohud::Copy,
    pub mangohud_version: String,
}

#[derive(Debug, Clone, Serialize, TS)]
#[ts(export)]
pub struct PerformanceReport {
    #[ts(type = "number")]
    pub id: i64,
    #[ts(type = "number")]
    pub started_at: i64,
    pub duration_seconds: u32,
    pub frame_count: u32,
    pub average_fps: f32,
    pub low_fps: f32,
    pub stutter_count: u32,
    pub max_cpu_temp: Option<f32>,
    pub max_gpu_temp: Option<f32>,
    pub max_ram_gb: Option<f32>,
    /// The frame rate over the session, in equal slices of time.
    pub timeline: Vec<f32>,
    pub device: HardwarePreset,
    pub cpu: String,
    pub gpu: String,
    pub emulator_id: Option<String>,
    pub settings_preset: Option<HardwarePreset>,
    #[ts(type = "number | null")]
    pub shared_at: Option<i64>,
}

pub async fn tools(state: &AppState) -> CommandResult<PerformanceTools> {
    let data_dir = state.paths.data_dir.clone();
    Ok(PerformanceTools {
        is_supported: cfg!(target_os = "linux"),
        mangohud: tokio::task::spawn_blocking(move || mangohud::find(&data_dir)).await?,
        mangohud_version: mangohud::VERSION.to_owned(),
    })
}

pub async fn install_mangohud(state: &AppState) -> CommandResult<PerformanceTools> {
    mangohud::install(&state.http, &state.paths.data_dir).await?;
    tools(state).await
}

/// Loads MangoHud into the game when the overlay or reports are on and a
/// copy is there. Never stops the game from starting.
pub async fn attach(
    state: &AppState,
    game_id: &str,
    command: &mut tokio::process::Command,
    is_emulated: bool,
) -> Option<PerformanceSession> {
    if !cfg!(target_os = "linux") {
        return None;
    }
    match prepare(state, game_id, command, is_emulated).await {
        Ok(session) => session,
        Err(error) => {
            tracing::warn!(%error, "the game starts without MangoHud");
            None
        }
    }
}

async fn prepare(
    state: &AppState,
    game_id: &str,
    command: &mut tokio::process::Command,
    is_emulated: bool,
) -> CommandResult<Option<PerformanceSession>> {
    let settings = crate::db::load_settings(&state.pool).await?;
    let game = crate::system_profile::for_game(state, game_id).await?;
    let look = mangohud::Look {
        hud: game.hud_preset,
        fps_limit: game.fps_limit,
    };
    // A game with its own cap or look loads MangoHud for it.
    let wants_look = look != mangohud::Look::default();
    if !settings.performance_overlay && !settings.performance_reports && !wants_look {
        return Ok(None);
    }
    let data_dir = state.paths.data_dir.clone();
    let copy = tokio::task::spawn_blocking({
        let data_dir = data_dir.clone();
        move || mangohud::find(&data_dir)
    })
    .await?;
    if copy == mangohud::Copy::Missing {
        return Ok(None);
    }
    let dir = data_dir
        .join(SESSIONS_DIR)
        .join(uuid::Uuid::new_v4().to_string());
    tokio::fs::create_dir_all(&dir).await?;
    let config = dir.join(CONFIG_FILE);
    let log_folder = settings.performance_reports.then_some(dir.as_path());
    tokio::fs::write(
        &config,
        mangohud::config_text(log_folder, settings.performance_overlay, look),
    )
    .await?;
    command.envs(mangohud::environment(&copy, &data_dir, &config));
    live().insert(
        game_id.to_owned(),
        LiveConfig {
            path: config.clone(),
            log_folder: log_folder.map(Path::to_path_buf),
            is_overlay_shown: settings.performance_overlay,
            look,
        },
    );
    let (emulator_id, settings_preset) = if is_emulated {
        crate::emulator_data::session_settings(state, game_id).await
    } else {
        (None, None)
    };
    Ok(Some(PerformanceSession {
        dir,
        is_logging: settings.performance_reports,
        emulator_id,
        settings_preset,
    }))
}

/// The largest frame log in the session folder: an emulator may start
/// helper processes that log a few frames of their own.
fn largest_log(dir: &Path) -> std::io::Result<Option<PathBuf>> {
    let mut largest: Option<(u64, PathBuf)> = None;
    for entry in std::fs::read_dir(dir)? {
        let entry = entry?;
        let name = entry.file_name().to_string_lossy().into_owned();
        if !name.ends_with(".csv") || name.ends_with(SUMMARY_SUFFIX) {
            continue;
        }
        let metadata = entry.metadata()?;
        if !metadata.is_file() || metadata.len() > MAX_LOG_BYTES {
            continue;
        }
        if largest
            .as_ref()
            .is_none_or(|(size, _)| metadata.len() > *size)
        {
            largest = Some((metadata.len(), entry.path()));
        }
    }
    Ok(largest.map(|(_, path)| path))
}

fn read_log(dir: &Path) -> std::io::Result<Option<frame_log::FrameLog>> {
    let Some(path) = largest_log(dir)? else {
        return Ok(None);
    };
    let file = std::fs::File::open(path)?;
    frame_log::read(std::io::BufReader::new(file)).map(Some)
}

/// Turns the session's log into a report, then deletes the folder.
pub async fn after_session(
    state: &AppState,
    game_id: &str,
    session: PerformanceSession,
    started_at: i64,
) {
    live().remove(game_id);
    if session.is_logging
        && let Err(error) = save_report(state, game_id, &session, started_at).await
    {
        tracing::warn!(%error, "could not keep a session report");
    }
    if let Err(error) = tokio::fs::remove_dir_all(&session.dir).await {
        tracing::warn!(?error, "could not remove a session log");
    }
}

async fn save_report(
    state: &AppState,
    game_id: &str,
    session: &PerformanceSession,
    started_at: i64,
) -> CommandResult<()> {
    let dir = session.dir.clone();
    let summarized = tokio::task::spawn_blocking(move || -> std::io::Result<_> {
        let Some(log) = read_log(&dir)? else {
            return Ok(None);
        };
        let summary = frame_log::summarize(&log.frame_times);
        Ok(summary.map(|summary| (log, summary)))
    })
    .await??;
    let Some((log, summary)) = summarized else {
        return Ok(());
    };
    let hardware = tokio::task::spawn_blocking(crate::hardware::cached).await?;
    let cpu = log.cpu_name.clone().unwrap_or_else(|| hardware.cpu.clone());
    let gpu = log
        .gpu_name
        .clone()
        .or_else(|| hardware.gpu_name.clone())
        .or_else(|| hardware.gpu.as_ref().map(|gpu| gpu.driver.clone()))
        .unwrap_or_default();
    let profile_id = state.profile_id();
    let duration = summary.seconds.round() as i64;
    let frame_count = i64::try_from(summary.frame_count).unwrap_or(i64::MAX);
    let average_fps = f64::from(summary.average_fps);
    let low_fps = f64::from(summary.low_fps);
    let max_cpu_temp = log.max_cpu_temp.map(f64::from);
    let max_gpu_temp = log.max_gpu_temp.map(f64::from);
    let max_ram_gb = log.max_ram_gb.map(f64::from);
    let timeline = serde_json::to_string(&summary.timeline)
        .map_err(|error| CommandError::new(ErrorCode::Internal, error.to_string()))?;
    let device = hardware.preset.as_str();
    let settings_preset = session.settings_preset.map(HardwarePreset::as_str);
    sqlx::query!(
        "INSERT INTO performance_reports (game_id, profile_id, started_at, duration_seconds,
             frame_count, average_fps, low_fps, stutter_count, max_cpu_temp, max_gpu_temp,
             max_ram_gb, timeline, device, cpu, gpu, emulator_id, settings_preset)
         VALUES (?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?)",
        game_id,
        profile_id,
        started_at,
        duration,
        frame_count,
        average_fps,
        low_fps,
        summary.stutter_count,
        max_cpu_temp,
        max_gpu_temp,
        max_ram_gb,
        timeline,
        device,
        cpu,
        gpu,
        session.emulator_id,
        settings_preset
    )
    .execute(&state.pool)
    .await?;
    Ok(())
}

struct ReportRow {
    id: i64,
    started_at: i64,
    duration_seconds: i64,
    frame_count: i64,
    average_fps: f64,
    low_fps: f64,
    stutter_count: i64,
    max_cpu_temp: Option<f64>,
    max_gpu_temp: Option<f64>,
    max_ram_gb: Option<f64>,
    timeline: String,
    device: String,
    cpu: String,
    gpu: String,
    emulator_id: Option<String>,
    settings_preset: Option<String>,
    shared_at: Option<i64>,
}

impl ReportRow {
    /// Rows are written through `HardwarePreset`; one that no longer reads is skipped.
    fn into_report(self) -> Option<PerformanceReport> {
        let settings_preset = match self.settings_preset.as_deref() {
            Some(text) => Some(HardwarePreset::parse(text)?),
            None => None,
        };
        Some(PerformanceReport {
            id: self.id,
            started_at: self.started_at,
            duration_seconds: u32::try_from(self.duration_seconds).unwrap_or(0),
            frame_count: u32::try_from(self.frame_count).unwrap_or(u32::MAX),
            average_fps: self.average_fps as f32,
            low_fps: self.low_fps as f32,
            stutter_count: u32::try_from(self.stutter_count).unwrap_or(0),
            max_cpu_temp: self.max_cpu_temp.map(|value| value as f32),
            max_gpu_temp: self.max_gpu_temp.map(|value| value as f32),
            max_ram_gb: self.max_ram_gb.map(|value| value as f32),
            timeline: serde_json::from_str(&self.timeline).ok()?,
            device: HardwarePreset::parse(&self.device)?,
            cpu: self.cpu,
            gpu: self.gpu,
            emulator_id: self.emulator_id,
            settings_preset,
            shared_at: self.shared_at,
        })
    }
}

pub async fn reports(state: &AppState, game_id: &str) -> CommandResult<Vec<PerformanceReport>> {
    let profile_id = state.profile_id();
    let rows = sqlx::query_as!(
        ReportRow,
        "SELECT id, started_at, duration_seconds, frame_count, average_fps, low_fps,
             stutter_count, max_cpu_temp, max_gpu_temp, max_ram_gb, timeline, device, cpu, gpu,
             emulator_id, settings_preset, shared_at
         FROM performance_reports WHERE game_id = ? AND profile_id = ?
         ORDER BY started_at DESC LIMIT ?",
        game_id,
        profile_id,
        REPORTS_SHOWN
    )
    .fetch_all(&state.pool)
    .await?;
    Ok(rows
        .into_iter()
        .filter_map(ReportRow::into_report)
        .collect())
}

async fn report(state: &AppState, report_id: i64) -> CommandResult<(String, PerformanceReport)> {
    let profile_id = state.profile_id();
    let game_id = sqlx::query_scalar!(
        "SELECT game_id FROM performance_reports WHERE id = ? AND profile_id = ?",
        report_id,
        profile_id
    )
    .fetch_optional(&state.pool)
    .await?
    .ok_or_else(|| CommandError::not_found("performance report"))?;
    let report = reports(state, &game_id)
        .await?
        .into_iter()
        .find(|report| report.id == report_id)
        .ok_or_else(|| CommandError::not_found("performance report"))?;
    Ok((game_id, report))
}

pub async fn delete_report(state: &AppState, report_id: i64) -> CommandResult<()> {
    let profile_id = state.profile_id();
    sqlx::query!(
        "DELETE FROM performance_reports WHERE id = ? AND profile_id = ?",
        report_id,
        profile_id
    )
    .execute(&state.pool)
    .await?;
    Ok(())
}

/// Sends a report's summary to the Depot and marks it shared.
pub async fn share_report(
    state: &AppState,
    report_id: i64,
    game_key: &str,
) -> CommandResult<PerformanceReport> {
    let (_, report) = report(state, report_id).await?;
    let shared = NewPerformanceReport {
        game_key: game_key.to_owned(),
        device: report.device,
        cpu: report.cpu.clone(),
        gpu: report.gpu.clone(),
        emulator_id: report.emulator_id.clone(),
        settings_preset: report.settings_preset,
        average_fps: report.average_fps,
        low_fps: report.low_fps,
        stutter_count: report.stutter_count,
        duration_seconds: report.duration_seconds,
    };
    if !patina_core::performance::is_valid_report(&shared) {
        return Err(CommandError::new(
            ErrorCode::InvalidInput,
            "this report cannot be shared",
        ));
    }
    crate::depot::client(state)
        .await?
        .share_performance_report(&shared)
        .await?;
    let now = crate::db::now_seconds();
    sqlx::query!(
        "UPDATE performance_reports SET shared_at = ? WHERE id = ?",
        now,
        report_id
    )
    .execute(&state.pool)
    .await?;
    Ok(PerformanceReport {
        shared_at: Some(now),
        ..report
    })
}

pub async fn community(state: &AppState, game_key: &str) -> CommandResult<GamePerformance> {
    crate::depot::client(state)
        .await?
        .game_performance(game_key)
        .await
}
