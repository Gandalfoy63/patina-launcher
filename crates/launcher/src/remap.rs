//! Controller remapping for games Patina starts (section 8.14): a game's
//! layout, the shared layouts on the Depot, and the remapping that runs
//! while the game does. Linux uses uinput; Windows only with ViGEmBus,
//! when the person picked it in settings.

use std::collections::HashMap;
use std::sync::Mutex;

use patina_core::api::Rating;
use patina_core::controller::{ControllerFamily, ControllerLayout, NewSharedLayout, SharedLayout};
use serde::{Deserialize, Serialize};
use sqlx::SqlitePool;
use ts_rs::TS;

use crate::db::now_seconds;
use crate::error::{CommandError, CommandResult, ErrorCode};
use crate::state::AppState;

#[cfg(target_os = "linux")]
use patina_input::linux as backend;
#[cfg(windows)]
use patina_input::windows as backend;

/// Remappings running, by game.
#[derive(Default)]
pub struct RemapControl {
    #[cfg(any(target_os = "linux", windows))]
    running: Mutex<HashMap<String, backend::Remapping>>,
    #[cfg(not(any(target_os = "linux", windows)))]
    running: Mutex<HashMap<String, ()>>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, TS)]
#[serde(rename_all = "snake_case")]
#[ts(export)]
pub enum RemapProblem {
    /// Linux: `/dev/uinput` cannot be opened by this user.
    NoUinputAccess,
    /// Windows: no virtual gamepad driver is chosen in settings.
    NoDriverChosen,
    /// Windows: ViGEmBus is chosen but not installed or not answering.
    DriverMissing,
    NotThisPlatform,
}

#[derive(Debug, Clone, Serialize, TS)]
#[ts(export)]
pub struct PadSummary {
    pub name: String,
    pub family: ControllerFamily,
}

#[derive(Debug, Clone, Serialize, TS)]
#[ts(export)]
pub struct RemapStatus {
    pub problem: Option<RemapProblem>,
    pub pads: Vec<PadSummary>,
    /// Windows: games may see the real controller beside the virtual one.
    pub is_physical_pad_visible: bool,
    /// Linux and the Steam Deck read gyro; Windows has none.
    pub has_gyro: bool,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[ts(export)]
pub struct GameLayout {
    pub title: String,
    pub layout: ControllerLayout,
    #[ts(type = "number | null")]
    pub shared_from: Option<i64>,
    pub is_enabled: bool,
}

fn check(layout: &ControllerLayout) -> CommandResult<()> {
    match layout.problem() {
        Some(problem) => Err(CommandError::new(ErrorCode::InvalidInput, problem)),
        None => Ok(()),
    }
}

#[cfg(target_os = "linux")]
fn platform_problem(
    _state: &AppState,
    _settings: &crate::settings::Settings,
) -> Option<RemapProblem> {
    let is_writable = std::fs::OpenOptions::new()
        .write(true)
        .open("/dev/uinput")
        .is_ok();
    (!is_writable).then_some(RemapProblem::NoUinputAccess)
}

#[cfg(windows)]
fn platform_problem(
    _state: &AppState,
    settings: &crate::settings::Settings,
) -> Option<RemapProblem> {
    if settings.windows_gamepad_driver == crate::settings::GamepadDriver::None {
        return Some(RemapProblem::NoDriverChosen);
    }
    (!patina_input::windows::is_driver_installed()).then_some(RemapProblem::DriverMissing)
}

#[cfg(not(any(target_os = "linux", windows)))]
fn platform_problem(
    _state: &AppState,
    _settings: &crate::settings::Settings,
) -> Option<RemapProblem> {
    Some(RemapProblem::NotThisPlatform)
}

#[cfg(any(target_os = "linux", windows))]
fn list_pads() -> Vec<backend::PadInfo> {
    backend::list_pads()
}

pub async fn status(state: &AppState) -> CommandResult<RemapStatus> {
    let settings = crate::db::load_settings(&state.pool).await?;
    let problem = platform_problem(state, &settings);
    #[cfg(any(target_os = "linux", windows))]
    let pads = tokio::task::spawn_blocking(list_pads)
        .await?
        .into_iter()
        .map(|pad| PadSummary {
            family: ControllerFamily::from_ids(pad.vendor, pad.product),
            name: pad.name,
        })
        .collect();
    #[cfg(not(any(target_os = "linux", windows)))]
    let pads = Vec::new();
    Ok(RemapStatus {
        problem,
        pads,
        is_physical_pad_visible: cfg!(windows),
        has_gyro: cfg!(target_os = "linux"),
    })
}

pub async fn game_layout(pool: &SqlitePool, game_id: &str) -> CommandResult<Option<GameLayout>> {
    let row = sqlx::query!(
        "SELECT title, layout, shared_from, is_enabled FROM game_controller_layouts WHERE game_id = ?",
        game_id
    )
    .fetch_optional(pool)
    .await?;
    let Some(row) = row else {
        return Ok(None);
    };
    let Ok(layout) = serde_json::from_str::<ControllerLayout>(&row.layout) else {
        tracing::warn!("a stored controller layout no longer reads");
        return Ok(None);
    };
    Ok(Some(GameLayout {
        title: row.title,
        layout,
        shared_from: row.shared_from,
        is_enabled: row.is_enabled != 0,
    }))
}

pub async fn save_game_layout(
    pool: &SqlitePool,
    game_id: &str,
    layout: Option<&GameLayout>,
) -> CommandResult<()> {
    let Some(layout) = layout else {
        sqlx::query!(
            "DELETE FROM game_controller_layouts WHERE game_id = ?",
            game_id
        )
        .execute(pool)
        .await?;
        return Ok(());
    };
    check(&layout.layout)?;
    let text = serde_json::to_string(&layout.layout).expect("layouts serialize");
    let title = layout.title.trim();
    let now = now_seconds();
    sqlx::query!(
        "INSERT INTO game_controller_layouts (game_id, title, layout, shared_from, is_enabled, updated_at)
         VALUES (?, ?, ?, ?, ?, ?)
         ON CONFLICT (game_id) DO UPDATE SET title = excluded.title, layout = excluded.layout,
             shared_from = excluded.shared_from, is_enabled = excluded.is_enabled,
             updated_at = excluded.updated_at",
        game_id,
        title,
        text,
        layout.shared_from,
        layout.is_enabled,
        now
    )
    .execute(pool)
    .await?;
    Ok(())
}

/// Starts the game's remapping, if it has one and this computer can.
/// Returns environment variables for the game. A failure only logs: the
/// game still starts with the controller as it is.
pub async fn before_launch(state: &AppState, game_id: &str) -> Vec<(String, String)> {
    match start(state, game_id).await {
        Ok(environment) => environment,
        Err(error) => {
            tracing::warn!(%error, "the controller layout is not applied");
            Vec::new()
        }
    }
}

#[cfg(any(target_os = "linux", windows))]
async fn start(state: &AppState, game_id: &str) -> CommandResult<Vec<(String, String)>> {
    let Some(layout) = game_layout(&state.pool, game_id).await? else {
        return Ok(Vec::new());
    };
    let settings = crate::db::load_settings(&state.pool).await?;
    if !layout.is_enabled || platform_problem(state, &settings).is_some() {
        return Ok(Vec::new());
    }
    check(&layout.layout)?;
    let started = tokio::task::spawn_blocking(move || {
        let pad = list_pads()
            .into_iter()
            .next()
            .ok_or_else(|| CommandError::new(ErrorCode::NotFound, "no controller is connected"))?;
        let remapping = backend::Remapping::start(&pad, layout.layout)
            .map_err(|error| CommandError::new(ErrorCode::LaunchFailed, error.to_string()))?;
        Ok::<_, CommandError>((pad, remapping))
    })
    .await??;
    let (pad, remapping) = started;
    if let Some(previous) = state
        .remap
        .running
        .lock()
        .expect("remap lock is never poisoned")
        .insert(game_id.to_owned(), remapping)
    {
        drop_later(previous);
    }
    Ok(sdl_environment(&pad))
}

#[cfg(not(any(target_os = "linux", windows)))]
async fn start(_state: &AppState, _game_id: &str) -> CommandResult<Vec<(String, String)>> {
    Ok(Vec::new())
}

/// SDL games skip the grabbed pad, which sends nothing, unless it has the
/// virtual pad's own ids.
#[cfg(target_os = "linux")]
fn sdl_environment(pad: &backend::PadInfo) -> Vec<(String, String)> {
    const XBOX_360: (u16, u16) = (0x045e, 0x028e);
    if (pad.vendor, pad.product) == XBOX_360 {
        return Vec::new();
    }
    vec![(
        "SDL_GAMECONTROLLER_IGNORE_DEVICES".to_owned(),
        format!("0x{:04x}/0x{:04x}", pad.vendor, pad.product),
    )]
}

/// Windows cannot hide the physical pad from games; HidHide can.
#[cfg(windows)]
fn sdl_environment(_pad: &backend::PadInfo) -> Vec<(String, String)> {
    Vec::new()
}

/// Stopping joins the remapping thread, which may take a poll interval.
#[cfg(any(target_os = "linux", windows))]
fn drop_later(remapping: backend::Remapping) {
    tauri::async_runtime::spawn_blocking(move || drop(remapping));
}

pub fn after_session(state: &AppState, game_id: &str) {
    let removed = state
        .remap
        .running
        .lock()
        .expect("remap lock is never poisoned")
        .remove(game_id);
    #[cfg(any(target_os = "linux", windows))]
    if let Some(remapping) = removed {
        drop_later(remapping);
    }
    #[cfg(not(any(target_os = "linux", windows)))]
    let _ = removed;
}

pub async fn shared_layouts(state: &AppState, game_key: &str) -> CommandResult<Vec<SharedLayout>> {
    crate::depot::client(state)
        .await?
        .controller_layouts(game_key)
        .await
}

pub async fn share(
    state: &AppState,
    game_id: &str,
    game_key: &str,
    notes: &str,
) -> CommandResult<SharedLayout> {
    let layout = game_layout(&state.pool, game_id)
        .await?
        .ok_or_else(|| CommandError::not_found("layout"))?;
    let status = status(state).await?;
    let family = status
        .pads
        .first()
        .map_or(ControllerFamily::Other, |pad| pad.family);
    let shared = NewSharedLayout {
        game_key: game_key.to_owned(),
        family,
        title: layout.title.clone(),
        notes: notes.to_owned(),
        layout: layout.layout.clone(),
    };
    if let Some(problem) = shared.problem() {
        return Err(CommandError::new(ErrorCode::InvalidInput, problem));
    }
    let created = crate::depot::client(state)
        .await?
        .share_controller_layout(&shared)
        .await?;
    save_game_layout(
        &state.pool,
        game_id,
        Some(&GameLayout {
            shared_from: Some(created.id),
            ..layout
        }),
    )
    .await?;
    Ok(created)
}

/// Copies a shared layout into the game's own.
pub async fn use_shared(
    state: &AppState,
    game_id: &str,
    game_key: &str,
    layout_id: i64,
) -> CommandResult<()> {
    let shared = shared_layouts(state, game_key)
        .await?
        .into_iter()
        .find(|layout| layout.id == layout_id)
        .ok_or_else(|| CommandError::not_found("layout"))?;
    save_game_layout(
        &state.pool,
        game_id,
        Some(&GameLayout {
            title: shared.title,
            layout: shared.layout,
            shared_from: Some(shared.id),
            is_enabled: true,
        }),
    )
    .await
}

pub async fn rate(
    state: &AppState,
    layout_id: i64,
    is_positive: Option<bool>,
) -> CommandResult<SharedLayout> {
    crate::depot::client(state)
        .await?
        .rate_controller_layout(layout_id, &Rating { is_positive })
        .await
}

pub async fn delete_shared(state: &AppState, layout_id: i64) -> CommandResult<()> {
    crate::depot::client(state)
        .await?
        .delete_controller_layout(layout_id)
        .await
}
