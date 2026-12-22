//! The in-game overlay: playtime, friends and clips over the running game.
//! Owner's choice (`docs/decisions.md`): a transparent always-on-top window
//! by default; on Linux only inside gamescope, which draws a window marked
//! `GAMESCOPE_EXTERNAL_OVERLAY` above the game; elsewhere a notification.
//! On Windows a game can be opted in to the injected overlay, never when it
//! has anti-cheat.

use std::path::PathBuf;

use serde::Serialize;
use tauri::{AppHandle, Emitter, Manager, WebviewUrl, WebviewWindowBuilder};
use tauri_plugin_notification::NotificationExt;
use ts_rs::TS;

use crate::anticheat::{self, AntiCheat};
use crate::db::now_seconds;
use crate::error::{CommandError, CommandResult, ErrorCode};
use crate::i18n::translate_with;
use crate::state::AppState;

pub use patina_inject::snapshot::SCREENSHOT_FLAG;

pub const OVERLAY_LABEL: &str = "overlay";
/// Opens or closes the overlay: for desktop shortcuts on Wayland.
pub const OVERLAY_FLAG: &str = "--overlay";
/// Lets the overlay window or the game redraw without the overlay first.
const SCREENSHOT_DELAY: std::time::Duration = std::time::Duration::from_millis(300);
pub const SCREENSHOTS_CHANGED_EVENT: &str = "screenshots-changed";
/// Set by gamescope for every program it starts.
const GAMESCOPE_ENV: &str = "GAMESCOPE_WAYLAND_DISPLAY";
const SECONDS_PER_MINUTE: i64 = 60;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, TS)]
#[serde(rename_all = "snake_case")]
#[ts(export)]
pub enum OverlayMode {
    /// A transparent always-on-top window.
    Window,
    /// The same window, marked for gamescope's overlay layer.
    Gamescope,
    /// Drawn inside the game on Windows, for exclusive fullscreen.
    Injected,
    /// A desktop notification with the same summary.
    Notification,
}

/// How the overlay shows for a game.
pub fn choose_mode(
    is_windows: bool,
    is_gamescope: bool,
    anti_cheat: Option<AntiCheat>,
    wants_injection: bool,
) -> OverlayMode {
    if is_windows {
        if wants_injection && anti_cheat.is_none() {
            return OverlayMode::Injected;
        }
        return OverlayMode::Window;
    }
    if is_gamescope {
        OverlayMode::Gamescope
    } else {
        OverlayMode::Notification
    }
}

/// What the overlay page shows.
#[derive(Debug, Clone, Serialize, TS)]
#[ts(export)]
pub struct OverlayState {
    pub game_id: String,
    pub title: String,
    #[ts(type = "number")]
    pub started_at: i64,
    pub mode: OverlayMode,
    pub anti_cheat: Option<AntiCheat>,
    pub quick_menu: QuickMenu,
}

/// What the quick menu offers for the running game (section 8.16).
#[derive(Debug, Clone, Serialize, TS)]
#[ts(export)]
pub struct QuickMenu {
    /// The emulator takes save and load state commands from Patina.
    pub can_use_states: bool,
    /// The power profile can switch. Off in Steam's Game Mode on a Steam
    /// Deck, where Steam's quick access menu already has it.
    pub can_set_power: bool,
    /// Patina switched to the performance profile for this session.
    pub is_power_boosted: bool,
    /// MangoHud runs in the game, so its frame rate cap and look change now.
    pub has_mangohud: bool,
    pub fps_limit: Option<u32>,
    pub hud_preset: Option<crate::system_profile::HudPreset>,
    /// The power cap this user may set. Off in Steam's Game Mode, which
    /// has its own.
    pub power_limit: Option<crate::system_profile::PowerLimitRange>,
    pub power_limit_watts: Option<u32>,
    /// The emulator takes a resolution scale from Patina, at its next start.
    pub can_scale_resolution: bool,
    pub resolution_scale: Option<u32>,
}

/// What a game's page says about the overlay drawn inside it.
#[derive(Debug, Clone, Serialize, TS)]
#[ts(export)]
pub struct OverlaySupport {
    /// Windows, with the overlay library shipped.
    pub can_inject: bool,
    pub is_opted_in: bool,
    pub anti_cheat: Option<AntiCheat>,
}

pub async fn support(
    app: &AppHandle,
    state: &AppState,
    game_id: &str,
) -> CommandResult<OverlaySupport> {
    Ok(OverlaySupport {
        can_inject: crate::injection::is_available(app),
        is_opted_in: crate::injection::is_opted_in(state, game_id).await?,
        anti_cheat: anti_cheat_for(state, game_id).await?,
    })
}

/// Anti-cheat in any installed copy of a game, or in its store tags.
pub async fn anti_cheat_for(state: &AppState, game_id: &str) -> CommandResult<Option<AntiCheat>> {
    let tags = sqlx::query_scalar!("SELECT tags FROM games WHERE id = ?", game_id)
        .fetch_optional(&state.pool)
        .await?
        .ok_or_else(|| CommandError::not_found("game"))?;
    let tags: Vec<String> = serde_json::from_str(&tags).unwrap_or_default();
    if let Some(found) = anticheat::from_tags(&tags) {
        return Ok(Some(found));
    }
    let folders: Vec<PathBuf> = sqlx::query_scalar!(
        "SELECT install_path FROM game_sources WHERE game_id = ? AND install_path IS NOT NULL",
        game_id
    )
    .fetch_all(&state.pool)
    .await?
    .into_iter()
    .flatten()
    .map(PathBuf::from)
    .collect();
    Ok(tokio::task::spawn_blocking(move || {
        folders
            .iter()
            .filter(|folder| folder.is_dir())
            .find_map(|folder| anticheat::detect(folder))
    })
    .await?)
}

/// The tracked game running now, with when it started.
fn running_game(state: &AppState) -> Option<(String, i64)> {
    state
        .running
        .lock()
        .expect("running lock is never poisoned")
        .iter()
        .find(|(_, running)| running.is_tracked)
        .map(|(game_id, running)| (game_id.clone(), running.started_at))
}

pub async fn current(state: &AppState) -> CommandResult<Option<OverlayState>> {
    let Some((game_id, started_at)) = running_game(state) else {
        return Ok(None);
    };
    let title = sqlx::query_scalar!("SELECT title FROM games WHERE id = ?", game_id)
        .fetch_optional(&state.pool)
        .await?
        .unwrap_or_default();
    let anti_cheat = anti_cheat_for(state, &game_id).await?;
    let wants_injection = crate::injection::is_opted_in(state, &game_id).await?;
    let mode = choose_mode(
        cfg!(windows),
        std::env::var_os(GAMESCOPE_ENV).is_some(),
        anti_cheat,
        wants_injection,
    );
    let is_steam_game_mode =
        std::env::var_os(GAMESCOPE_ENV).is_some() && crate::session::is_steam_deck();
    let capabilities = crate::system_profile::capabilities().await?;
    let saved = crate::system_profile::for_game(state, &game_id).await?;
    let is_emulated = state
        .running
        .lock()
        .expect("running lock is never poisoned")
        .get(&game_id)
        .is_some_and(|running| running.is_emulated);
    let emulator_id = if is_emulated {
        crate::emulator_data::session_settings(state, &game_id)
            .await
            .0
    } else {
        None
    };
    let can_scale_resolution = emulator_id.is_some_and(|emulator_id| {
        patina_emulators::game_settings::resolution_scale_setting(&emulator_id, 1).is_some()
    });
    let look = crate::performance::live_look(&game_id);
    let quick_menu = QuickMenu {
        can_use_states: state.combos.takes_commands(&game_id),
        can_set_power: !is_steam_game_mode && capabilities.can_set_power,
        is_power_boosted: crate::system_profile::is_power_boosted(state, &game_id).await?,
        has_mangohud: look.is_some(),
        fps_limit: look.and_then(|look| look.fps_limit),
        hud_preset: look.and_then(|look| look.hud),
        power_limit: capabilities.power_limit.filter(|_| !is_steam_game_mode),
        power_limit_watts: saved.power_limit_watts,
        can_scale_resolution,
        resolution_scale: saved.resolution_scale,
    };
    Ok(Some(OverlayState {
        game_id,
        title,
        started_at,
        mode,
        anti_cheat,
        quick_menu,
    }))
}

/// Opens or closes the overlay for the running game; nothing without one.
pub fn toggle(app: &AppHandle) {
    let app = app.clone();
    tauri::async_runtime::spawn(async move {
        if let Err(error) = toggle_now(&app).await {
            tracing::warn!(?error, "overlay could not open");
        }
    });
}

async fn toggle_now(app: &AppHandle) -> CommandResult<()> {
    if let Some(window) = app.get_webview_window(OVERLAY_LABEL)
        && window.is_visible().unwrap_or(false)
    {
        window.hide()?;
        return Ok(());
    }
    let state = app.state::<AppState>();
    if !crate::db::load_settings(&state.pool).await?.overlay_enabled {
        return Ok(());
    }
    let Some(overlay) = current(&state).await? else {
        return Ok(());
    };
    match overlay.mode {
        OverlayMode::Notification => notify(app, &state, &overlay).await,
        OverlayMode::Injected => {
            // The injected overlay draws itself; the window covers the moments it is not loaded.
            if crate::injection::toggle(app, &overlay).await? {
                return Ok(());
            }
            show_window(app, false)
        }
        OverlayMode::Window => show_window(app, false),
        OverlayMode::Gamescope => show_window(app, true),
    }
}

/// Takes a screenshot of the running game into its gallery, in the background.
pub fn request_screenshot(app: &AppHandle) {
    let app = app.clone();
    tauri::async_runtime::spawn(async move {
        if let Err(error) = screenshot(&app).await {
            tracing::warn!(?error, "could not take a screenshot");
        }
    });
}

/// A screenshot of the running game, without the overlay window on it.
pub async fn screenshot(app: &AppHandle) -> CommandResult<()> {
    hide(app)?;
    tokio::time::sleep(SCREENSHOT_DELAY).await;
    let state = app.state::<AppState>();
    let Some((game_id, _)) = running_game(&state) else {
        return Err(CommandError::new(ErrorCode::NotFound, "no game is running"));
    };
    crate::clips::screenshot(&state, &game_id).await?;
    let _ = app.emit(SCREENSHOTS_CHANGED_EVENT, &game_id);
    Ok(())
}

pub fn hide(app: &AppHandle) -> CommandResult<()> {
    if let Some(window) = app.get_webview_window(OVERLAY_LABEL) {
        window.hide()?;
    }
    Ok(())
}

fn show_window(app: &AppHandle, is_gamescope: bool) -> CommandResult<()> {
    let window = match app.get_webview_window(OVERLAY_LABEL) {
        Some(window) => window,
        None => {
            let window =
                WebviewWindowBuilder::new(app, OVERLAY_LABEL, WebviewUrl::App("index.html".into()))
                    .title("Patina")
                    .transparent(true)
                    .decorations(false)
                    .always_on_top(true)
                    .skip_taskbar(true)
                    .resizable(false)
                    .shadow(false)
                    .visible(false)
                    .build()?;
            if is_gamescope {
                mark_for_gamescope(&window);
            }
            window
        }
    };
    let monitor = window.current_monitor()?.or(app.primary_monitor()?);
    if let Some(monitor) = monitor {
        window.set_position(*monitor.position())?;
        window.set_size(*monitor.size())?;
    }
    window.show()?;
    window.set_focus()?;
    Ok(())
}

/// Marks the window for gamescope's overlay layer: a CARDINAL property it
/// reads as true when non-zero (`steamcompmgr.cpp`, `get_prop`).
#[cfg(target_os = "linux")]
fn mark_for_gamescope(window: &tauri::WebviewWindow) {
    use raw_window_handle::{HasWindowHandle, RawWindowHandle};
    use x11rb::connection::Connection;
    use x11rb::protocol::xproto::{AtomEnum, ConnectionExt, PropMode};
    use x11rb::wrapper::ConnectionExt as _;
    let id = match window.window_handle().map(|handle| handle.as_raw()) {
        Ok(RawWindowHandle::Xlib(handle)) => u32::try_from(handle.window).ok(),
        Ok(RawWindowHandle::Xcb(handle)) => Some(handle.window.get()),
        _ => None,
    };
    let Some(id) = id else {
        tracing::warn!("the overlay is not an X11 window; gamescope cannot layer it");
        return;
    };
    let result = (|| -> Result<(), Box<dyn std::error::Error>> {
        let (connection, _) = x11rb::connect(None)?;
        let atom = connection
            .intern_atom(false, b"GAMESCOPE_EXTERNAL_OVERLAY")?
            .reply()?
            .atom;
        connection.change_property32(PropMode::REPLACE, id, atom, AtomEnum::CARDINAL, &[1])?;
        connection.flush()?;
        Ok(())
    })();
    if let Err(error) = result {
        tracing::warn!(%error, "could not mark the overlay for gamescope");
    }
}

#[cfg(not(target_os = "linux"))]
fn mark_for_gamescope(_window: &tauri::WebviewWindow) {}

/// The overlay's summary as a desktop notification, where no window can
/// show above the game.
async fn notify(app: &AppHandle, state: &AppState, overlay: &OverlayState) -> CommandResult<()> {
    let settings = crate::db::load_settings(&state.pool).await?;
    let language = settings.resolved_language();
    let minutes = ((now_seconds() - overlay.started_at) / SECONDS_PER_MINUTE).to_string();
    let body = translate_with(
        language,
        "overlay-notification",
        &[("title", &overlay.title), ("minutes", &minutes)],
    );
    app.notification()
        .builder()
        .title("Patina")
        .body(body)
        .show()
        .map_err(|error| CommandError::new(ErrorCode::Internal, error.to_string()))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn injection_needs_windows_an_opt_in_and_no_anti_cheat() {
        assert_eq!(choose_mode(true, false, None, true), OverlayMode::Injected);
        assert_eq!(
            choose_mode(true, false, Some(AntiCheat::EasyAntiCheat), true),
            OverlayMode::Window
        );
        assert_eq!(choose_mode(true, false, None, false), OverlayMode::Window);
    }

    #[test]
    fn linux_uses_gamescope_or_notifications() {
        assert_eq!(choose_mode(false, true, None, true), OverlayMode::Gamescope);
        assert_eq!(
            choose_mode(false, false, None, false),
            OverlayMode::Notification
        );
        assert_eq!(
            choose_mode(false, true, Some(AntiCheat::BattlEye), false),
            OverlayMode::Gamescope,
            "a window drawn by gamescope touches nothing in the game"
        );
    }
}
