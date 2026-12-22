//! Controller buttons Patina answers outside its window. Holding the quit
//! combo (Select and Start unless changed) for a second quits a game Patina
//! started in an emulator (section 8.14), so PC games keep every button
//! combination; the save, load and screenshot combos go to RetroArch as
//! commands (PCSX2 has them as its own hotkeys). With no game running, the
//! Home button, or the quit combo where the system keeps Home for itself,
//! opens Big Picture (section 8.17).
//!
//! The same thread forwards the controller's state to the UI: WebKitGTK
//! may report no controller to the page at all (it needs libmanette), so the
//! UI uses this when the WebView sees none.

use std::time::{Duration, Instant};

use gilrs::{Axis, Button, Gamepad, Gilrs};
use patina_core::controller::{ComboAction, HotkeyCombos, PadButton};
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

fn gilrs_button(button: PadButton) -> Button {
    match button {
        PadButton::South => Button::South,
        PadButton::East => Button::East,
        PadButton::West => Button::West,
        PadButton::North => Button::North,
        PadButton::Back => Button::Select,
        PadButton::Guide => Button::Mode,
        PadButton::Start => Button::Start,
        PadButton::LeftStick => Button::LeftThumb,
        PadButton::RightStick => Button::RightThumb,
        PadButton::LeftShoulder => Button::LeftTrigger,
        PadButton::RightShoulder => Button::RightTrigger,
        PadButton::LeftTrigger => Button::LeftTrigger2,
        PadButton::RightTrigger => Button::RightTrigger2,
        PadButton::DpadUp => Button::DPadUp,
        PadButton::DpadDown => Button::DPadDown,
        PadButton::DpadLeft => Button::DPadLeft,
        PadButton::DpadRight => Button::DPadRight,
    }
}

/// True when one controller holds every button of a combo that is on.
fn is_combo_down(gilrs: &Gilrs, buttons: &[PadButton]) -> bool {
    !buttons.is_empty()
        && gilrs.gamepads().any(|(_, pad)| {
            buttons
                .iter()
                .all(|button| pad.is_pressed(gilrs_button(*button)))
        })
}

/// The combos sent on a press; quitting needs a hold.
const PRESS_ACTIONS: [ComboAction; 3] = [
    ComboAction::SaveState,
    ComboAction::LoadState,
    ComboAction::Screenshot,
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
    let mut was_down = [false; PRESS_ACTIONS.len()];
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
        let connected = gilrs
            .gamepads()
            .map(|(id, pad)| crate::big_picture::Controller {
                key: id.into(),
                name: pad.name().to_owned(),
            })
            .collect();
        crate::big_picture::set_controllers(app, connected);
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
        let game = newest_emulated_game(app);
        let combos = game.as_ref().map_or_else(
            || app.state::<AppState>().combos.global(),
            |(_, combos)| combos.clone(),
        );
        for (index, action) in PRESS_ACTIONS.iter().enumerate() {
            let buttons = combos
                .entries()
                .into_iter()
                .find(|(entry, _)| entry == action)
                .map(|(_, buttons)| buttons.to_vec())
                .unwrap_or_default();
            let is_down = is_combo_down(&gilrs, &buttons);
            if is_down
                && !was_down[index]
                && let Some((game_id, _)) = &game
            {
                app.state::<AppState>().combos.send(game_id, *action);
            }
            was_down[index] = is_down;
        }
        if !is_combo_down(&gilrs, &combos.quit) {
            held_since = None;
            has_fired = false;
            continue;
        }
        let since = *held_since.get_or_insert_with(Instant::now);
        if !has_fired && since.elapsed() >= HOLD_TO_QUIT {
            match &game {
                Some((game_id, _)) => quit_emulated_game(app, game_id),
                None if triggers(app).combo => crate::big_picture::open_from_controller(app),
                None => {}
            }
            has_fired = true;
        }
    }
}

fn triggers(app: &AppHandle) -> crate::big_picture::Triggers {
    app.state::<AppState>().big_picture.triggers()
}

/// The emulated game Patina started last, with its combos.
fn newest_emulated_game(app: &AppHandle) -> Option<(String, HotkeyCombos)> {
    let state = app.state::<AppState>();
    let running = state
        .running
        .lock()
        .expect("running lock is never poisoned");
    running
        .iter()
        .filter(|(_, running)| running.is_emulated)
        .max_by_key(|(_, running)| running.started_at)
        .map(|(game_id, running)| (game_id.clone(), running.combos.clone()))
}

fn quit_emulated_game(app: &AppHandle, game_id: &str) {
    tracing::info!("controller combo: quitting the emulated game");
    if let Err(error) = crate::launch::quit_game(app, game_id, true) {
        tracing::warn!(?error, "could not quit the game");
    }
}
