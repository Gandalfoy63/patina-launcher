//! Controller buttons Patina answers outside its window. Holding Select and
//! Start for a second quits a game Patina started in an emulator (section
//! 8.14), so PC games keep every button combination. With no game running,
//! the Home button, or the same combo where the system keeps Home for
//! itself, opens Big Picture (section 8.17).
//!
//! The same thread forwards the controller's state to the UI: WebKitGTK
//! may report no controller to the page at all (it needs libmanette), so the
//! UI uses this when the WebView sees none.

use std::time::{Duration, Instant};

use gilrs::{Axis, Button, Gamepad, Gilrs};
use serde::Serialize;
use tauri::{AppHandle, Emitter, Manager};
use ts_rs::TS;

use crate::state::AppState;

const HOLD_TO_QUIT: Duration = Duration::from_secs(1);
/// Fast enough for menu navigation while a controller is connected.
const ACTIVE_POLL_INTERVAL: Duration = Duration::from_millis(16);
const IDLE_POLL_INTERVAL: Duration = Duration::from_millis(100);
pub const CONTROLLER_STATE_EVENT: &str = "controller-state";
/// Stick values are rounded to tenths, so noise sends no events.
const AXIS_STEPS: f32 = 10.0;

/// Buttons in the order of the W3C standard gamepad mapping, so the UI reads
/// this like a browser `Gamepad`.
const STANDARD_BUTTONS: [Button; 17] = [
    Button::South,
    Button::East,
    Button::West,
    Button::North,
    Button::LeftTrigger,
    Button::RightTrigger,
    Button::LeftTrigger2,
    Button::RightTrigger2,
    Button::Select,
    Button::Start,
    Button::LeftThumb,
    Button::RightThumb,
    Button::DPadUp,
    Button::DPadDown,
    Button::DPadLeft,
    Button::DPadRight,
    Button::Mode,
];

/// One controller, as the standard mapping describes it.
#[derive(Debug, Clone, PartialEq, Serialize, TS)]
#[ts(export)]
pub struct ControllerState {
    /// Name and USB ids, like a browser's `Gamepad.id`.
    pub id: String,
    pub buttons: Vec<bool>,
    /// Left X, left Y, right X, right Y; down and right are positive.
    pub axes: Vec<f32>,
}

fn rounded(value: f32) -> f32 {
    (value * AXIS_STEPS).round() / AXIS_STEPS
}

fn controller_state(pad: &Gamepad<'_>) -> ControllerState {
    let vendor = pad.vendor_id().unwrap_or_default();
    let product = pad.product_id().unwrap_or_default();
    ControllerState {
        id: format!(
            "{} (Vendor: {vendor:04x} Product: {product:04x})",
            pad.name()
        ),
        buttons: STANDARD_BUTTONS
            .iter()
            .map(|button| pad.is_pressed(*button))
            .collect(),
        // gilrs counts up as positive; the standard mapping counts down.
        axes: vec![
            rounded(pad.value(Axis::LeftStickX)),
            rounded(-pad.value(Axis::LeftStickY)),
            rounded(pad.value(Axis::RightStickX)),
            rounded(-pad.value(Axis::RightStickY)),
        ],
    }
}

/// Watches controllers on a thread of its own: gilrs is not thread-safe.
pub fn start_quit_combo_watcher(app: AppHandle) {
    let spawned = std::thread::Builder::new()
        .name("patina-controllers".into())
        .spawn(move || watch(&app));
    if let Err(error) = spawned {
        tracing::warn!(%error, "could not start the controller watcher");
    }
}

fn watch(app: &AppHandle) {
    let mut gilrs = match Gilrs::new() {
        Ok(gilrs) => gilrs,
        Err(error) => {
            tracing::warn!(%error, "controllers are unavailable");
            return;
        }
    };
    let mut held_since: Option<Instant> = None;
    let mut was_home_down = false;
    // Fires once per press; the combo must be released before it fires again.
    let mut has_fired = false;
    let mut last_state: Option<ControllerState> = None;
    loop {
        let is_connected = gilrs.gamepads().next().is_some();
        std::thread::sleep(if is_connected {
            ACTIVE_POLL_INTERVAL
        } else {
            IDLE_POLL_INTERVAL
        });
        // Events update the button state; draining keeps it current.
        while gilrs.next_event().is_some() {}
        let state = gilrs
            .gamepads()
            .next()
            .map(|(_, pad)| controller_state(&pad));
        if state != last_state {
            let _ = app.emit(CONTROLLER_STATE_EVENT, &state);
            last_state = state;
        }
        let is_home_down = gilrs
            .gamepads()
            .any(|(_, pad)| pad.is_pressed(Button::Mode));
        if is_home_down && !was_home_down && triggers(app).home_button {
            // Home opens Big Picture between games and the overlay during one.
            if crate::big_picture::is_idle(app) {
                crate::big_picture::open_from_controller(app);
            } else {
                crate::overlay::toggle(app);
            }
        }
        was_home_down = is_home_down;
        let is_held = gilrs
            .gamepads()
            .any(|(_, pad)| pad.is_pressed(Button::Select) && pad.is_pressed(Button::Start));
        if !is_held {
            held_since = None;
            has_fired = false;
            continue;
        }
        let since = *held_since.get_or_insert_with(Instant::now);
        if !has_fired && since.elapsed() >= HOLD_TO_QUIT {
            if !quit_emulated_game(app) && triggers(app).combo {
                crate::big_picture::open_from_controller(app);
            }
            has_fired = true;
        }
    }
}

fn triggers(app: &AppHandle) -> crate::big_picture::Triggers {
    app.state::<AppState>().big_picture.triggers()
}

/// True when an emulated game was running, so the combo was for it.
fn quit_emulated_game(app: &AppHandle) -> bool {
    let state = app.state::<AppState>();
    let newest = state
        .running
        .lock()
        .expect("running lock is never poisoned")
        .iter()
        .filter(|(_, running)| running.is_emulated)
        .max_by_key(|(_, running)| running.started_at)
        .map(|(game_id, _)| game_id.clone());
    let Some(game_id) = newest else {
        return false;
    };
    tracing::info!("controller combo: quitting the emulated game");
    if let Err(error) = crate::launch::stop_game(&state, &game_id) {
        tracing::warn!(?error, "could not quit the game");
    }
    true
}
