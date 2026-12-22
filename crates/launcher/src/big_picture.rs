//! Big Picture mode (section 8.17): the same app full screen in a 10-foot
//! layout. The backend owns whether it is on, so the controller's Home
//! button, a new main display, waking from sleep or the Linux session can
//! switch it as well as the UI.

use std::sync::Mutex;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::{Duration, SystemTime};

use serde::Serialize;
use tauri::{AppHandle, Emitter, Manager};
use ts_rs::TS;

use crate::settings::Settings;
use crate::state::AppState;

pub const BIG_PICTURE_EVENT: &str = "big-picture";
/// Starts Patina in Big Picture: for the Linux session and a Steam shortcut.
pub const BIG_PICTURE_FLAG: &str = "--big-picture";
/// Set by the Patina session script, so the UI offers Switch to desktop.
pub const SESSION_VARIABLE: &str = "PATINA_SESSION";

const DISPLAY_CHECK_INTERVAL: Duration = Duration::from_secs(5);
const SLEEP_CHECK_INTERVAL: Duration = Duration::from_secs(10);
/// A check that wakes this much later than planned means the computer slept.
const SLEEP_GAP: Duration = Duration::from_secs(30);

/// What may open Big Picture on its own, mirrored from the settings so the
/// controller thread never waits on the database.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct Triggers {
    pub home_button: bool,
    pub combo: bool,
    pub new_display: bool,
    pub after_sleep: bool,
}

impl From<&Settings> for Triggers {
    fn from(settings: &Settings) -> Self {
        Self {
            home_button: settings.big_picture_home_button,
            combo: settings.big_picture_combo,
            new_display: settings.big_picture_on_new_display,
            after_sleep: settings.big_picture_after_sleep,
        }
    }
}

#[derive(Default)]
pub struct BigPictureControl {
    is_on: AtomicBool,
    /// On because another display became the main one, so it goes off when
    /// that display goes away.
    is_for_display: AtomicBool,
    /// Game night: guests play, so sessions record no playtime, presence or
    /// activity. In memory only, and it ends with Big Picture.
    is_game_night: AtomicBool,
    pub triggers: Mutex<Triggers>,
}

impl BigPictureControl {
    pub fn is_on(&self) -> bool {
        self.is_on.load(Ordering::Relaxed)
    }

    pub fn is_game_night(&self) -> bool {
        self.is_game_night.load(Ordering::Relaxed)
    }

    pub fn triggers(&self) -> Triggers {
        *self
            .triggers
            .lock()
            .expect("triggers lock is never poisoned")
    }

    pub fn set_triggers(&self, settings: &Settings) {
        *self
            .triggers
            .lock()
            .expect("triggers lock is never poisoned") = settings.into();
    }
}

#[derive(Debug, Clone, Serialize, TS)]
#[ts(export)]
pub struct BigPictureState {
    pub is_on: bool,
    /// Patina is the whole session (gamescope on Linux): Big Picture stays
    /// on and the power menu offers Switch to desktop.
    pub is_session: bool,
    pub is_game_night: bool,
}

pub fn is_session() -> bool {
    std::env::var_os(SESSION_VARIABLE).is_some_and(|value| value == "1")
}

pub fn current(app: &AppHandle) -> BigPictureState {
    BigPictureState {
        is_on: app.state::<AppState>().big_picture.is_on(),
        is_session: is_session(),
        is_game_night: app.state::<AppState>().big_picture.is_game_night(),
    }
}

/// Turns Big Picture on or off: full screen, in front, and tells the UI.
/// In the session it never goes off.
pub fn set(app: &AppHandle, is_on: bool) {
    let is_on = is_on || is_session();
    let control = &app.state::<AppState>().big_picture;
    control.is_on.store(is_on, Ordering::Relaxed);
    if !is_on {
        control.is_for_display.store(false, Ordering::Relaxed);
        control.is_game_night.store(false, Ordering::Relaxed);
    }
    if let Some(window) = app.get_webview_window("main") {
        if is_on {
            crate::tray::show_main_window(app);
        }
        if let Err(error) = window.set_fullscreen(is_on) {
            tracing::warn!(%error, "could not change full screen");
        }
    }
    let _ = app.emit(BIG_PICTURE_EVENT, current(app));
}

/// Starts or ends game night. It needs Big Picture; games already running
/// keep the tracking they started with.
pub fn set_game_night(app: &AppHandle, is_on: bool) {
    let control = &app.state::<AppState>().big_picture;
    control
        .is_game_night
        .store(is_on && control.is_on(), Ordering::Relaxed);
    let _ = app.emit(BIG_PICTURE_EVENT, current(app));
}

/// True when no game runs: the controller buttons belong to the game then.
pub fn is_idle(app: &AppHandle) -> bool {
    app.state::<AppState>()
        .running
        .lock()
        .expect("running lock is never poisoned")
        .is_empty()
}

/// Opens Big Picture from a controller button, when that button is turned on.
pub fn open_from_controller(app: &AppHandle) {
    if !is_idle(app) {
        return;
    }
    tracing::info!("controller: opening Big Picture");
    set(app, true);
}

/// Starts the watchers for a new main display and for waking from sleep.
pub fn start_watchers(app: &AppHandle) {
    tauri::async_runtime::spawn(watch_displays(app.clone()));
    tauri::async_runtime::spawn(watch_sleep(app.clone()));
}

fn main_display(app: &AppHandle) -> Option<String> {
    match app.primary_monitor() {
        Ok(monitor) => monitor.and_then(|monitor| monitor.name().cloned()),
        Err(error) => {
            tracing::debug!(%error, "could not read the main display");
            None
        }
    }
}

/// What a change of main display does.
#[derive(Debug, PartialEq, Eq)]
enum DisplayChange {
    None,
    Enter,
    Leave,
}

/// The desktop display is the one Patina started on. Another one becoming
/// the main display (a TV) enters Big Picture; the desktop display coming
/// back leaves it, when it was entered that way.
fn display_change(desktop: &str, main: &str, is_for_display: bool) -> DisplayChange {
    if main != desktop && !is_for_display {
        DisplayChange::Enter
    } else if main == desktop && is_for_display {
        DisplayChange::Leave
    } else {
        DisplayChange::None
    }
}

async fn watch_displays(app: AppHandle) {
    let mut desktop: Option<String> = None;
    let mut last: Option<String> = None;
    loop {
        tokio::time::sleep(DISPLAY_CHECK_INTERVAL).await;
        let Some(main) = main_display(&app) else {
            continue;
        };
        let desktop = desktop.get_or_insert_with(|| main.clone()).clone();
        let is_change = last.as_ref().is_some_and(|last| *last != main);
        last = Some(main.clone());
        if !is_change {
            continue;
        }
        let control = &app.state::<AppState>().big_picture;
        if !control.triggers().new_display {
            continue;
        }
        match display_change(
            &desktop,
            &main,
            control.is_for_display.load(Ordering::Relaxed),
        ) {
            DisplayChange::Enter if !control.is_on() => {
                tracing::info!("a new main display: opening Big Picture");
                set(&app, true);
                control.is_for_display.store(true, Ordering::Relaxed);
            }
            DisplayChange::Leave => {
                tracing::info!("the desktop display is back: leaving Big Picture");
                set(&app, false);
            }
            _ => {}
        }
    }
}

/// The wall clock moves on during sleep while the timer does not, so a
/// check that comes back much later than planned follows a wake.
fn has_slept(planned: Duration, wall_elapsed: Duration) -> bool {
    wall_elapsed > planned + SLEEP_GAP
}

async fn watch_sleep(app: AppHandle) {
    let mut before = SystemTime::now();
    loop {
        tokio::time::sleep(SLEEP_CHECK_INTERVAL).await;
        let now = SystemTime::now();
        let elapsed = now.duration_since(before).unwrap_or_default();
        before = now;
        if !has_slept(SLEEP_CHECK_INTERVAL, elapsed) {
            continue;
        }
        let control = &app.state::<AppState>().big_picture;
        if control.is_on() && control.triggers().after_sleep {
            tracing::info!("woke from sleep: back in Big Picture");
            set(&app, true);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_new_main_display_enters_and_the_desktop_one_leaves() {
        assert_eq!(display_change("DP-1", "DP-1", false), DisplayChange::None);
        assert_eq!(
            display_change("DP-1", "HDMI-A-1", false),
            DisplayChange::Enter
        );
        assert_eq!(
            display_change("DP-1", "HDMI-A-1", true),
            DisplayChange::None
        );
        assert_eq!(display_change("DP-1", "DP-1", true), DisplayChange::Leave);
    }

    #[test]
    fn only_a_long_gap_counts_as_sleep() {
        assert!(!has_slept(SLEEP_CHECK_INTERVAL, Duration::from_secs(11)));
        assert!(!has_slept(SLEEP_CHECK_INTERVAL, Duration::from_secs(35)));
        assert!(has_slept(SLEEP_CHECK_INTERVAL, Duration::from_secs(600)));
    }
}
