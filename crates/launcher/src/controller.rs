//! The controller combo that quits an emulated game: hold Select and Start
//! for a second (section 8.14). It only applies to games Patina started in an
//! emulator, so PC games keep every button combination.

use std::time::{Duration, Instant};

use gilrs::{Button, Gilrs};
use tauri::{AppHandle, Manager};

use crate::state::AppState;

const HOLD_TO_QUIT: Duration = Duration::from_secs(1);
const POLL_INTERVAL: Duration = Duration::from_millis(100);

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
    // Fires once per press; the combo must be released before it fires again.
    let mut has_fired = false;
    loop {
        std::thread::sleep(POLL_INTERVAL);
        // Events update the button state; draining keeps it current.
        while gilrs.next_event().is_some() {}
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
            quit_emulated_game(app);
            has_fired = true;
        }
    }
}

fn quit_emulated_game(app: &AppHandle) {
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
        return;
    };
    tracing::info!("controller combo: quitting the emulated game");
    if let Err(error) = crate::launch::stop_game(&state, &game_id) {
        tracing::warn!(?error, "could not quit the game");
    }
}
