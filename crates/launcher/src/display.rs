//! Display filters for emulated games (section 8.16): RetroArch's slang
//! shaders, chosen per platform in settings and switched off per game. The
//! shader pack is downloaded the first time a filter needs it.

use std::path::{Path, PathBuf};

use patina_core::display::{DisplayFilter, DisplayPreset, filter_for};
use patina_core::platform::Platform;
use patina_emulators::retroarch::ShaderChoice;
use patina_emulators::shaders;
use serde::Serialize;
use ts_rs::TS;

use crate::error::{CommandError, CommandResult, ErrorCode};
use crate::state::AppState;

#[derive(Debug, Clone, Serialize, TS)]
#[ts(export)]
pub struct ShaderPackStatus {
    /// RetroArch is installed by Patina, so filters can apply.
    pub is_available: bool,
    pub is_installed: bool,
    /// The platforms RetroArch plays, which filters apply to.
    pub platforms: Vec<Platform>,
}

#[derive(Debug, Clone, Serialize, TS)]
#[ts(export)]
pub struct GameDisplayFilter {
    /// The game runs in RetroArch installed by Patina.
    pub is_supported: bool,
    pub platform: Platform,
    pub platform_filter: DisplayFilter,
    pub is_enabled: bool,
}

/// RetroArch's data folder, when Patina installed it.
fn retroarch_data(state: &AppState) -> Option<PathBuf> {
    let emulator = patina_emulators::registry::find("retroarch")?;
    match crate::emulators::installation(&state.paths, emulator)? {
        patina_emulators::launch::Installation::Managed { data_dir, .. } => Some(data_dir),
        patina_emulators::launch::Installation::System { .. } => None,
    }
}

pub fn pack_status(state: &AppState) -> ShaderPackStatus {
    let platforms = patina_emulators::registry::find("retroarch")
        .map(|emulator| emulator.platforms.to_vec())
        .unwrap_or_default();
    let data = retroarch_data(state);
    ShaderPackStatus {
        is_available: data.is_some(),
        is_installed: data.as_deref().is_some_and(shaders::is_installed),
        platforms,
    }
}

/// Downloads and unpacks the shader pack into RetroArch's data folder.
pub async fn install_pack(state: &AppState) -> CommandResult<ShaderPackStatus> {
    let data = retroarch_data(state)
        .ok_or_else(|| CommandError::new(ErrorCode::EmulatorMissing, "retroarch"))?;
    ensure_pack(state, &data).await?;
    Ok(pack_status(state))
}

async fn ensure_pack(state: &AppState, data: &Path) -> CommandResult<()> {
    if shaders::is_installed(data) {
        return Ok(());
    }
    tokio::fs::create_dir_all(data).await?;
    let download = data.join("shaders_slang.zip.partial-file");
    let is_found = crate::http::download_to(
        &state.http,
        shaders::SHADERS_URL,
        &download,
        shaders::MAX_DOWNLOAD_BYTES,
        |_, _| {},
    )
    .await?;
    if !is_found {
        return Err(CommandError::new(
            ErrorCode::Network,
            "the shader pack is missing",
        ));
    }
    let data = data.to_owned();
    tokio::task::spawn_blocking(move || {
        let result = shaders::install(&download, &data);
        let _ = std::fs::remove_file(&download);
        result
    })
    .await??;
    tracing::info!("installed RetroArch's shader pack");
    Ok(())
}

async fn is_enabled_for(state: &AppState, game_id: &str) -> CommandResult<bool> {
    Ok(sqlx::query_scalar!(
        r#"SELECT is_enabled AS "is_enabled: bool" FROM game_display_filters WHERE game_id = ?"#,
        game_id
    )
    .fetch_optional(&state.pool)
    .await?
    .unwrap_or(true))
}

pub async fn for_game(state: &AppState, game_id: &str) -> CommandResult<GameDisplayFilter> {
    let platform = crate::launch::game_platform(state, game_id).await?;
    let settings = crate::db::load_settings(&state.pool).await?;
    let options = crate::library::load_launch_options(&state.pool, game_id).await?;
    let is_supported = retroarch_data(state).is_some()
        && crate::launch::game_emulator(state, game_id, &options)
            .await
            .is_ok_and(|(emulator, _)| emulator.id == "retroarch");
    Ok(GameDisplayFilter {
        is_supported,
        platform,
        platform_filter: filter_for(&settings.display_filters, platform),
        is_enabled: is_enabled_for(state, game_id).await?,
    })
}

pub async fn set_for_game(
    state: &AppState,
    game_id: &str,
    is_enabled: bool,
) -> CommandResult<GameDisplayFilter> {
    sqlx::query!(
        "INSERT INTO game_display_filters (game_id, is_enabled) VALUES (?, ?)
         ON CONFLICT (game_id) DO UPDATE SET is_enabled = excluded.is_enabled",
        game_id,
        is_enabled
    )
    .execute(&state.pool)
    .await?;
    for_game(state, game_id).await
}

/// The shader RetroArch loads for this launch. A filter whose pack cannot
/// be fetched never stops the game: it starts with the user's own setting.
pub async fn shader_for_launch(
    state: &AppState,
    game_id: &str,
    platform: Platform,
    data_dir: &Path,
) -> CommandResult<ShaderChoice> {
    let settings = crate::db::load_settings(&state.pool).await?;
    let filter = filter_for(&settings.display_filters, platform);
    if filter.preset == DisplayPreset::None {
        return Ok(ShaderChoice::Keep);
    }
    if !is_enabled_for(state, game_id).await? {
        return Ok(ShaderChoice::Off);
    }
    if let Err(error) = ensure_pack(state, data_dir).await {
        tracing::warn!(?error, "could not fetch the shader pack");
        return Ok(ShaderChoice::Keep);
    }
    Ok(shaders::preset_path(data_dir, filter, platform)
        .filter(|preset| preset.is_file())
        .map_or(ShaderChoice::Keep, ShaderChoice::Preset))
}
