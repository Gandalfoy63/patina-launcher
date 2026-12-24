//! What a launch is waiting for, from Play until the game's window is on
//! screen. Only states Patina can see are told: neither Proton nor a game
//! says how far it is, so there is no percentage.

use std::path::{Path, PathBuf};
use std::time::Duration;

use serde::Serialize;
use sysinfo::{ProcessRefreshKind, ProcessesToUpdate, RefreshKind, System, UpdateKind};
use tauri::{AppHandle, Emitter, Manager};
use ts_rs::TS;

use crate::state::AppState;

pub const LAUNCH_PROGRESS_EVENT: &str = "launch-progress";
/// Set for the game and all it starts, to know its windows from others.
pub const GAME_VARIABLE: &str = "PATINA_GAME_ID";
/// The program Steam prepares shaders with, before the game.
const STEAM_SHADER_PROGRAM: &str = "fossilize_replay";
const POLL_INTERVAL: Duration = Duration::from_secs(1);
/// Past this the window is not coming, or cannot be seen from here.
const WINDOW_WAIT: Duration = Duration::from_secs(300);
/// How long a game whose window cannot be seen counts as opening.
const UNSEEN_WINDOW_WAIT: Duration = Duration::from_secs(10);

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, TS)]
#[serde(rename_all = "snake_case")]
#[ts(export)]
pub enum LaunchStep {
    /// Asking the Depot for newer saves.
    CheckingSaves,
    /// Scripts, screen mode, mods and the game's command.
    Preparing,
    /// The first start of a Windows game on Linux makes its Windows folder.
    SettingUpWindows,
    /// The store's own app has to start the game.
    WaitingForStore,
    /// Steam prepares shaders before it starts the game.
    PreparingShaders,
    /// The game runs and has no window yet.
    WaitingForWindow,
}

/// `step` is null when the launch is over: the window is there, or it failed.
#[derive(Debug, Clone, Serialize, TS)]
#[ts(export)]
pub struct LaunchProgress {
    pub game_id: String,
    pub step: Option<LaunchStep>,
}

pub fn tell(app: &AppHandle, game_id: &str, step: Option<LaunchStep>) {
    let _ = app.emit(
        LAUNCH_PROGRESS_EVENT,
        LaunchProgress {
            game_id: game_id.to_owned(),
            step,
        },
    );
}

/// How to recognise a started game.
#[derive(Debug, Clone)]
pub struct Started {
    /// The folder the game is in.
    pub folder: Option<PathBuf>,
    /// The process Patina started, when it started the game itself.
    pub process_id: Option<u32>,
    /// Whether this kind of game opens a window Patina can see.
    pub has_visible_window: bool,
    pub is_first_windows_start: bool,
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
struct Seen {
    has_process: bool,
    has_window: bool,
    is_preparing_shaders: bool,
}

fn step_of(seen: Seen, is_first_windows_start: bool) -> LaunchStep {
    if seen.has_process {
        if is_first_windows_start {
            LaunchStep::SettingUpWindows
        } else {
            LaunchStep::WaitingForWindow
        }
    } else if seen.is_preparing_shaders {
        LaunchStep::PreparingShaders
    } else {
        LaunchStep::WaitingForStore
    }
}

/// Follows the game until its window opens or it ends, without holding the
/// session's own tracking up.
pub fn follow(app: &AppHandle, game_id: &str, started: Started) {
    let app = app.clone();
    let game_id = game_id.to_owned();
    tauri::async_runtime::spawn(async move {
        let began = tokio::time::Instant::now();
        let mut process_since = None;
        while began.elapsed() < WINDOW_WAIT && app.state::<AppState>().is_running(&game_id) {
            let looked = {
                let (id, started) = (game_id.clone(), started.clone());
                tokio::task::spawn_blocking(move || look(&id, &started)).await
            };
            let seen = match looked {
                Ok(Ok(seen)) => seen,
                Ok(Err(error)) => {
                    tracing::warn!(%error, "cannot watch processes, a launch is not followed");
                    break;
                }
                Err(error) => {
                    tracing::warn!(%error, "could not follow a launch");
                    break;
                }
            };
            if seen.has_window {
                break;
            }
            if seen.has_process {
                let since = *process_since.get_or_insert_with(tokio::time::Instant::now);
                if !started.has_visible_window && since.elapsed() >= UNSEEN_WINDOW_WAIT {
                    break;
                }
            }
            let step = step_of(seen, started.is_first_windows_start);
            // Told at each look: a shortcut starts the game before the interface listens.
            tell(&app, &game_id, Some(step));
            tokio::time::sleep(POLL_INTERVAL).await;
        }
        tell(&app, &game_id, None);
    });
}

/// One look at the processes and windows. Blocks.
fn look(game_id: &str, started: &Started) -> Result<Seen, sysinfo::Error> {
    let refresh = ProcessRefreshKind::nothing()
        .with_exe(UpdateKind::OnlyIfNotSet)
        .with_cmd(UpdateKind::OnlyIfNotSet);
    let mut system = System::new_with_specifics(RefreshKind::nothing())?;
    system.refresh_processes_specifics(ProcessesToUpdate::All, true, refresh);
    let folder = started.folder.as_deref();
    let is_game = |process: &sysinfo::Process| {
        Some(process.pid().as_u32()) == started.process_id
            || folder.is_some_and(|folder| {
                process.exe().is_some_and(|exe| exe.starts_with(folder))
                    || process
                        .cmd()
                        .iter()
                        .any(|argument| Path::new(argument).starts_with(folder))
            })
    };
    Ok(Seen {
        has_process: system.processes().values().any(is_game),
        has_window: patina_system::open_windows::owners()
            .unwrap_or_default()
            .into_iter()
            .any(|owner| {
                system
                    .process(sysinfo::Pid::from_u32(owner))
                    .is_some_and(is_game)
                    || belongs_to(owner, game_id, folder)
            }),
        is_preparing_shaders: system.processes().values().any(|process| {
            process
                .name()
                .to_string_lossy()
                .starts_with(STEAM_SHADER_PROGRAM)
        }),
    })
}

/// Wine's programs name the game with a Windows path and leave their parent,
/// but keep the variables they were started with: Patina's own, or the game
/// folder Steam gives Proton.
#[cfg(target_os = "linux")]
fn belongs_to(process_id: u32, game_id: &str, folder: Option<&Path>) -> bool {
    // Another person's process cannot be read, and is not the game.
    std::fs::read(format!("/proc/{process_id}/environ"))
        .is_ok_and(|variables| is_environment_of(&variables, game_id, folder))
}

#[cfg(not(target_os = "linux"))]
fn belongs_to(_process_id: u32, _game_id: &str, _folder: Option<&Path>) -> bool {
    false
}

#[cfg(target_os = "linux")]
fn is_environment_of(variables: &[u8], game_id: &str, folder: Option<&Path>) -> bool {
    use std::os::unix::ffi::OsStrExt;
    variables.split(|byte| *byte == 0).any(|variable| {
        let Some(at) = variable.iter().position(|byte| *byte == b'=') else {
            return false;
        };
        let (name, value) = (&variable[..at], &variable[at + 1..]);
        (name == GAME_VARIABLE.as_bytes() && value == game_id.as_bytes())
            || (name == b"STEAM_COMPAT_INSTALL_PATH"
                && folder.is_some_and(|folder| folder.as_os_str().as_bytes() == value))
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_running_game_waits_for_its_window_whatever_steam_does() {
        let seen = Seen {
            has_process: true,
            is_preparing_shaders: true,
            ..Seen::default()
        };
        assert_eq!(step_of(seen, false), LaunchStep::WaitingForWindow);
        assert_eq!(step_of(seen, true), LaunchStep::SettingUpWindows);
    }

    #[test]
    fn a_store_game_waits_for_the_store_then_its_shaders() {
        assert_eq!(step_of(Seen::default(), false), LaunchStep::WaitingForStore);
        let seen = Seen {
            is_preparing_shaders: true,
            ..Seen::default()
        };
        assert_eq!(step_of(seen, false), LaunchStep::PreparingShaders);
    }

    #[cfg(target_os = "linux")]
    #[test]
    fn a_window_belongs_to_the_game_that_was_started() {
        let folder = Path::new("/games/Hades");
        let ours = b"HOME=/home/a\0PATINA_GAME_ID=one\0";
        assert!(is_environment_of(ours, "one", None));
        assert!(!is_environment_of(ours, "on", None));
        assert!(!is_environment_of(ours, "two", Some(folder)));
        let steam = b"STEAM_COMPAT_INSTALL_PATH=/games/Hades\0";
        assert!(is_environment_of(steam, "one", Some(folder)));
        assert!(!is_environment_of(
            steam,
            "one",
            Some(Path::new("/games/Hades II"))
        ));
        // The folder in another variable says nothing about the game.
        assert!(!is_environment_of(
            b"PWD=/games/Hades\0",
            "one",
            Some(folder)
        ));
    }
}
