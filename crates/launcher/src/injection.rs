//! The overlay drawn inside a game on Windows (`crates/overlay-hook`), for
//! exclusive fullscreen where no window shows above the game. Only for a
//! game the person opted in, never for one with anti-cheat (checked when
//! opting in and again before each load). When it cannot draw, the overlay
//! window shows instead.

use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::{Duration, SystemTime};

use patina_inject::snapshot::{
    FriendLine, HookStatus, LIBRARY_FILE, Labels, SNAPSHOT_FILE, Snapshot, hook_file,
};
use sysinfo::{ProcessRefreshKind, ProcessesToUpdate, RefreshKind, System, UpdateKind};
use tauri::{AppHandle, Manager};

use crate::error::{CommandError, CommandResult, ErrorCode};
use crate::i18n::{translate, translate_with};
use crate::settings::Language;
use crate::state::AppState;

const OVERLAY_DIR: &str = "overlay";
const INJECT_TIMEOUT: Duration = Duration::from_secs(10);
/// How long the DLL gets to hook the renderer and say so.
const HOOK_WAIT: Duration = Duration::from_secs(5);
const HOOK_POLL: Duration = Duration::from_millis(100);

/// Grows each time the person asks for the overlay; the DLL flips on a change.
static TOGGLES: AtomicU64 = AtomicU64::new(0);

pub async fn is_opted_in(state: &AppState, game_id: &str) -> CommandResult<bool> {
    let opted = sqlx::query_scalar!(
        "SELECT overlay_injection FROM launch_options WHERE game_id = ?",
        game_id
    )
    .fetch_optional(&state.pool)
    .await?;
    Ok(opted.is_some_and(|opted| opted != 0))
}

pub async fn set_opted_in(state: &AppState, game_id: &str, is_opted_in: bool) -> CommandResult<()> {
    if is_opted_in
        && crate::overlay::anti_cheat_for(state, game_id)
            .await?
            .is_some()
    {
        return Err(CommandError::new(
            ErrorCode::InvalidInput,
            "the overlay is never drawn inside a game with anti-cheat",
        ));
    }
    let value = i64::from(is_opted_in);
    sqlx::query!(
        "INSERT INTO launch_options (game_id, overlay_injection) VALUES (?, ?)
         ON CONFLICT (game_id) DO UPDATE SET overlay_injection = excluded.overlay_injection",
        game_id,
        value
    )
    .execute(&state.pool)
    .await?;
    Ok(())
}

/// The DLL shipped with Patina: in the installer's resources, or next to
/// the program in a workspace build.
fn bundled_library(app: &AppHandle) -> Option<PathBuf> {
    let resource = app
        .path()
        .resource_dir()
        .ok()
        .map(|folder| folder.join(OVERLAY_DIR).join(LIBRARY_FILE));
    let beside = std::env::current_exe()
        .ok()
        .and_then(|program| program.parent().map(|folder| folder.join(LIBRARY_FILE)));
    [resource, beside]
        .into_iter()
        .flatten()
        .find(|path| path.is_file())
}

/// The overlay can be drawn inside games on this computer.
pub fn is_available(app: &AppHandle) -> bool {
    cfg!(windows) && bundled_library(app).is_some()
}

/// Copies the DLL next to the snapshot when it changed. Windows keeps a
/// copy a game still holds from being replaced: that copy is kept.
fn prepare_library(source: &Path, folder: &Path) -> std::io::Result<PathBuf> {
    std::fs::create_dir_all(folder)?;
    let target = folder.join(LIBRARY_FILE);
    let wanted = std::fs::read(source)?;
    let is_current = std::fs::read(&target).is_ok_and(|current| current == wanted);
    if is_current {
        return Ok(target);
    }
    if let Err(error) = std::fs::write(&target, &wanted) {
        if !target.is_file() {
            return Err(error);
        }
        tracing::warn!(%error, "an older overlay library is still loaded in a game");
    }
    Ok(target)
}

/// The game's process and when it started: the biggest process running
/// from an install folder, else the one Patina started.
fn game_process(folders: &[PathBuf], child: Option<u32>) -> Option<(u32, u64)> {
    let refresh = ProcessRefreshKind::nothing()
        .with_exe(UpdateKind::OnlyIfNotSet)
        .with_memory();
    let mut system =
        System::new_with_specifics(RefreshKind::nothing().with_processes(refresh)).ok()?;
    system.refresh_processes_specifics(ProcessesToUpdate::All, true, refresh);
    let in_folder = system
        .processes()
        .values()
        .filter(|process| {
            process
                .exe()
                .is_some_and(|exe| folders.iter().any(|folder| exe.starts_with(folder)))
        })
        .max_by_key(|process| process.memory());
    let process =
        in_folder.or_else(|| child.and_then(|id| system.process(sysinfo::Pid::from_u32(id))))?;
    Some((process.pid().as_u32(), process.start_time()))
}

/// What the DLL said in this process, unless the file is older than the
/// process (left by an earlier one with the same id).
async fn read_hook(folder: &Path, process_id: u32, started_at: u64) -> Option<HookStatus> {
    let path = hook_file(folder, process_id);
    let modified = tokio::fs::metadata(&path).await.ok()?.modified().ok()?;
    let modified = modified
        .duration_since(SystemTime::UNIX_EPOCH)
        .ok()?
        .as_secs();
    if modified < started_at {
        let _ = tokio::fs::remove_file(&path).await;
        return None;
    }
    let text = tokio::fs::read_to_string(&path).await.ok()?;
    serde_json::from_str(&text).ok()
}

fn activity(language: Language, presence: &patina_core::social::Presence) -> String {
    use patina_core::social::PresenceState;
    match (&presence.state, &presence.game) {
        (PresenceState::Playing, Some(game)) => translate_with(
            language,
            "overlay-friend-playing",
            &[("title", &game.title)],
        ),
        (PresenceState::Away, _) => translate(language, "overlay-friend-away"),
        _ => translate(language, "overlay-friend-online"),
    }
}

/// Friends online, from the linked Depot; none without one.
async fn friends(state: &AppState, language: Language) -> Vec<FriendLine> {
    let people = match crate::depot::client(state).await {
        Ok(client) => client.people().await,
        Err(error) => Err(error),
    };
    let people = match people {
        Ok(people) => people,
        Err(error) => {
            tracing::debug!(?error, "the overlay shows no friends");
            return Vec::new();
        }
    };
    people
        .friends
        .iter()
        .filter_map(|person| {
            let presence = person.presence.as_ref()?;
            Some(FriendLine {
                name: person.display_name.clone(),
                activity: activity(language, presence),
            })
        })
        .collect()
}

async fn write_snapshot(
    state: &AppState,
    folder: &Path,
    process_id: u32,
    game: &crate::overlay::OverlayState,
) -> CommandResult<()> {
    let settings = crate::db::load_settings(&state.pool).await?;
    let language = settings.resolved_language();
    let snapshot = Snapshot {
        process_id,
        toggles: TOGGLES.fetch_add(1, Ordering::SeqCst) + 1,
        title: game.title.clone(),
        started_at: game.started_at,
        friends: friends(state, language).await,
        can_clip: settings.clips_enabled && state.clips.is_recording().await,
        launcher: std::env::current_exe()?,
        labels: Labels {
            playing_for: translate(language, "overlay-playing-for"),
            friends: translate(language, "overlay-friends"),
            no_friends: translate(language, "overlay-no-friends"),
            save_clip: translate(language, "overlay-save-clip"),
            screenshot: translate(language, "overlay-screenshot"),
            close: translate(language, "overlay-close"),
        },
    };
    tokio::fs::create_dir_all(folder).await?;
    // Written whole, then renamed, so the game never reads half a file.
    let partial = folder.join(format!("{SNAPSHOT_FILE}.partial"));
    let text = serde_json::to_vec(&snapshot)
        .map_err(|error| CommandError::new(ErrorCode::Internal, error.to_string()))?;
    tokio::fs::write(&partial, text).await?;
    tokio::fs::rename(&partial, folder.join(SNAPSHOT_FILE)).await?;
    Ok(())
}

/// Shows or hides the overlay inside the game, loading it the first time.
/// False when it cannot draw there, so the caller shows the window.
pub async fn toggle(app: &AppHandle, game: &crate::overlay::OverlayState) -> CommandResult<bool> {
    let Some(source) = bundled_library(app) else {
        return Ok(false);
    };
    let state = app.state::<AppState>();
    // Checked again here: nothing is loaded into a game with anti-cheat.
    if crate::overlay::anti_cheat_for(&state, &game.game_id)
        .await?
        .is_some()
    {
        return Ok(false);
    }
    let folder = state.paths.data_dir.join(OVERLAY_DIR);
    let folders: Vec<PathBuf> = sqlx::query_scalar!(
        "SELECT install_path FROM game_sources WHERE game_id = ? AND install_path IS NOT NULL",
        game.game_id
    )
    .fetch_all(&state.pool)
    .await?
    .into_iter()
    .flatten()
    .map(|path| {
        let path = PathBuf::from(path);
        path.canonicalize().unwrap_or(path)
    })
    .collect();
    let child = state
        .running
        .lock()
        .expect("running lock is never poisoned")
        .get(&game.game_id)
        .and_then(|running| running.process_id);
    let Some((process_id, started_at)) =
        tokio::task::spawn_blocking(move || game_process(&folders, child)).await?
    else {
        return Ok(false);
    };
    let hook = read_hook(&folder, process_id, started_at).await;
    if hook == Some(HookStatus::Unsupported) {
        return Ok(false);
    }
    write_snapshot(&state, &folder, process_id, game).await?;
    if hook == Some(HookStatus::Active) {
        return Ok(true);
    }

    let library_folder = folder.clone();
    let library =
        tokio::task::spawn_blocking(move || prepare_library(&source, &library_folder)).await??;
    let injected = tokio::task::spawn_blocking(move || {
        patina_inject::inject(process_id, &library, INJECT_TIMEOUT)
    })
    .await?;
    if let Err(error) = injected {
        tracing::warn!(%error, "the overlay could not be drawn inside the game");
        return Ok(false);
    }
    let deadline = tokio::time::Instant::now() + HOOK_WAIT;
    while tokio::time::Instant::now() < deadline {
        if let Some(status) = read_hook(&folder, process_id, started_at).await {
            return Ok(status == HookStatus::Active);
        }
        tokio::time::sleep(HOOK_POLL).await;
    }
    Ok(false)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_library_copy_follows_the_build() {
        let folder = tempfile::tempdir().unwrap();
        let source = folder.path().join("source.dll");
        std::fs::write(&source, b"first").unwrap();
        let target = prepare_library(&source, &folder.path().join("overlay")).unwrap();
        assert_eq!(std::fs::read(&target).unwrap(), b"first");
        std::fs::write(&source, b"second build").unwrap();
        prepare_library(&source, &folder.path().join("overlay")).unwrap();
        assert_eq!(std::fs::read(&target).unwrap(), b"second build");
    }

    #[tokio::test]
    async fn hook_files_older_than_the_process_are_ignored() {
        let folder = tempfile::tempdir().unwrap();
        let path = hook_file(folder.path(), 7);
        std::fs::write(&path, b"\"active\"").unwrap();
        assert_eq!(
            read_hook(folder.path(), 7, 0).await,
            Some(HookStatus::Active)
        );
        assert_eq!(read_hook(folder.path(), 7, u64::MAX).await, None);
        assert!(!path.exists(), "a stale file is removed");
    }
}
