//! Big Picture mode (section 8.17): the same app full screen in a 10-foot
//! layout. The backend owns whether it is on, so the controller's Home
//! button, a new main display, waking from sleep or the Linux session can
//! switch it as well as the UI.

use std::collections::HashMap;
use std::sync::Mutex;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::{Duration, SystemTime};

use serde::Serialize;
use tauri::{AppHandle, Emitter, Manager};
use ts_rs::TS;

use crate::error::{CommandError, CommandResult, ErrorCode};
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
    /// Controllers connected now, from the controller thread.
    controllers: Mutex<Vec<Controller>>,
    /// Game night seats: a controller held by someone with a local profile,
    /// whose playtime is recorded. Other controllers are guests.
    seats: Mutex<HashMap<usize, String>>,
}

/// A connected controller: gilrs' id, kept while it stays connected.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Controller {
    pub key: usize,
    pub name: String,
}

/// One controller at game night and who holds it.
#[derive(Debug, Clone, Serialize, TS)]
#[ts(export)]
pub struct GameNightSeat {
    #[ts(type = "number")]
    pub controller: usize,
    pub name: String,
    /// None: a guest, whose play is not recorded.
    pub profile_id: Option<String>,
}

/// The profiles seated on connected controllers, each once, in controller order.
fn seated_profiles_of(controllers: &[Controller], seats: &HashMap<usize, String>) -> Vec<String> {
    let mut profiles: Vec<String> = Vec::new();
    for controller in controllers {
        if let Some(profile) = seats.get(&controller.key)
            && !profiles.contains(profile)
        {
            profiles.push(profile.clone());
        }
    }
    profiles
}

impl BigPictureControl {
    pub fn is_on(&self) -> bool {
        self.is_on.load(Ordering::Relaxed)
    }

    pub fn is_game_night(&self) -> bool {
        self.is_game_night.load(Ordering::Relaxed)
    }

    /// Who plays this game night with a profile of their own: their
    /// playtime is recorded, the guests' is not.
    pub fn seated_profiles(&self) -> Vec<String> {
        let controllers = self
            .controllers
            .lock()
            .expect("controllers lock is never poisoned");
        let seats = self.seats.lock().expect("seats lock is never poisoned");
        seated_profiles_of(&controllers, &seats)
    }

    fn seat_views(&self) -> Vec<GameNightSeat> {
        let controllers = self
            .controllers
            .lock()
            .expect("controllers lock is never poisoned");
        let seats = self.seats.lock().expect("seats lock is never poisoned");
        controllers
            .iter()
            .map(|controller| GameNightSeat {
                controller: controller.key,
                name: controller.name.clone(),
                profile_id: seats.get(&controller.key).cloned(),
            })
            .collect()
    }

    fn clear_seats(&self) {
        self.seats
            .lock()
            .expect("seats lock is never poisoned")
            .clear();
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
    /// Connected controllers and who holds each, while game night is on.
    pub seats: Vec<GameNightSeat>,
}

pub fn is_session() -> bool {
    std::env::var_os(SESSION_VARIABLE).is_some_and(|value| value == "1")
}

pub fn current(app: &AppHandle) -> BigPictureState {
    BigPictureState {
        is_on: app.state::<AppState>().big_picture.is_on(),
        is_session: is_session(),
        is_game_night: app.state::<AppState>().big_picture.is_game_night(),
        seats: if app.state::<AppState>().big_picture.is_game_night() {
            app.state::<AppState>().big_picture.seat_views()
        } else {
            Vec::new()
        },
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
        control.clear_seats();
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
    if !control.is_game_night() {
        control.clear_seats();
    }
    let _ = app.emit(BIG_PICTURE_EVENT, current(app));
}

/// From the controller thread: the controllers connected now. A seat goes
/// with its controller, so a reconnected one starts as a guest.
pub fn set_controllers(app: &AppHandle, connected: Vec<Controller>) {
    let control = &app.state::<AppState>().big_picture;
    {
        let mut controllers = control
            .controllers
            .lock()
            .expect("controllers lock is never poisoned");
        if *controllers == connected {
            return;
        }
        control
            .seats
            .lock()
            .expect("seats lock is never poisoned")
            .retain(|key, _| connected.iter().any(|controller| controller.key == *key));
        *controllers = connected;
    }
    if control.is_game_night() {
        let _ = app.emit(BIG_PICTURE_EVENT, current(app));
    }
}

/// Seats a local profile on a connected controller, or makes it a guest.
/// The caller has checked that the profile exists.
pub fn seat(app: &AppHandle, controller: usize, profile_id: Option<String>) -> CommandResult<()> {
    let control = &app.state::<AppState>().big_picture;
    if !control.is_game_night() {
        return Err(CommandError::new(
            ErrorCode::InvalidInput,
            "game night is not on",
        ));
    }
    let is_connected = control
        .controllers
        .lock()
        .expect("controllers lock is never poisoned")
        .iter()
        .any(|connected| connected.key == controller);
    if !is_connected {
        return Err(CommandError::new(
            ErrorCode::NotFound,
            "that controller is not connected",
        ));
    }
    let mut seats = control.seats.lock().expect("seats lock is never poisoned");
    match profile_id {
        Some(profile_id) => seats.insert(controller, profile_id),
        None => seats.remove(&controller),
    };
    drop(seats);
    let _ = app.emit(BIG_PICTURE_EVENT, current(app));
    Ok(())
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
    fn only_connected_seats_count_and_each_profile_once() {
        let controllers = vec![
            Controller {
                key: 0,
                name: "Pad".into(),
            },
            Controller {
                key: 2,
                name: "Pad".into(),
            },
            Controller {
                key: 3,
                name: "Pad".into(),
            },
        ];
        let seats = HashMap::from([
            (0, "ana".to_owned()),
            (1, "gone".to_owned()),
            (2, "ana".to_owned()),
            (3, "ben".to_owned()),
        ]);
        assert_eq!(seated_profiles_of(&controllers, &seats), vec!["ana", "ben"]);
    }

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
