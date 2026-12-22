//! Quick resume for emulated games (section 8.16): finds the automatic
//! state an emulator saved on quit, so the game page can offer **Resume**.
//! The emulator side is in `patina_emulators::quick_resume`.

use std::path::{Path, PathBuf};

use serde::Serialize;
use ts_rs::TS;

use crate::error::{CommandError, CommandResult};
use crate::state::AppState;

#[derive(Debug, Clone, Serialize, TS)]
#[ts(export)]
pub struct QuickResumeStatus {
    /// The game's emulator saves a state on quit: RetroArch and PCSX2
    /// installed by Patina.
    pub is_supported: bool,
    /// When the state was saved, Unix seconds; `None` when there is none.
    #[ts(type = "number | null")]
    pub saved_at: Option<i64>,
}

const UNSUPPORTED: QuickResumeStatus = QuickResumeStatus {
    is_supported: false,
    saved_at: None,
};

/// The disc serial PCSX2 names its resume state after.
async fn serial(state: &AppState, game_id: &str) -> CommandResult<Option<String>> {
    Ok(sqlx::query_scalar!(
        "SELECT serial FROM game_sources WHERE game_id = ? AND serial IS NOT NULL ORDER BY id LIMIT 1",
        game_id
    )
    .fetch_optional(&state.pool)
    .await?
    .flatten())
}

/// PCSX2's resume state for the game, if any.
pub async fn pcsx2_state(
    state: &AppState,
    game_id: &str,
    data_dir: &Path,
) -> CommandResult<Option<PathBuf>> {
    let Some(serial) = serial(state, game_id).await? else {
        return Ok(None);
    };
    let data_dir = data_dir.to_owned();
    Ok(tokio::task::spawn_blocking(move || {
        patina_emulators::quick_resume::pcsx2_state(&data_dir, &serial)
    })
    .await?)
}

/// The game's quick-resume state file, or `None` when its emulator has no
/// quick resume. `Some(None)`: supported, nothing saved yet.
async fn state_file(state: &AppState, game_id: &str) -> CommandResult<Option<Option<PathBuf>>> {
    let options = crate::library::load_launch_options(&state.pool, game_id).await?;
    let Ok(source) = crate::launch::pick_source(state, game_id, &options).await else {
        return Ok(None);
    };
    if source.launch_kind.as_deref() != Some("rom") {
        return Ok(None);
    }
    let Some(rom) = source.launch_target.map(PathBuf::from) else {
        return Ok(None);
    };
    // A patched game keeps its own states, under the patched copy's name.
    let rom = crate::rom_patches::launch_path(state, game_id, &rom).await?;
    let Ok((emulator, installation)) = crate::launch::game_emulator(state, game_id, &options).await
    else {
        return Ok(None);
    };
    let patina_emulators::launch::Installation::Managed { data_dir, .. } = installation else {
        return Ok(None);
    };
    if emulator.id == "pcsx2" {
        return Ok(Some(pcsx2_state(state, game_id, &data_dir).await?));
    }
    if emulator.data_layout != patina_emulators::registry::DataLayout::RetroArchConfig {
        return Ok(None);
    }
    Ok(Some(
        tokio::task::spawn_blocking(move || {
            patina_emulators::quick_resume::retroarch_state(&data_dir, &rom)
        })
        .await?,
    ))
}

pub async fn status(state: &AppState, game_id: &str) -> CommandResult<QuickResumeStatus> {
    let Some(file) = state_file(state, game_id).await? else {
        return Ok(UNSUPPORTED);
    };
    let saved_at = file.and_then(|file| {
        let modified = std::fs::metadata(file).ok()?.modified().ok()?;
        let seconds = modified
            .duration_since(std::time::UNIX_EPOCH)
            .ok()?
            .as_secs();
        i64::try_from(seconds).ok()
    });
    Ok(QuickResumeStatus {
        is_supported: true,
        saved_at,
    })
}

pub async fn delete(state: &AppState, game_id: &str) -> CommandResult<()> {
    let file = state_file(state, game_id)
        .await?
        .flatten()
        .ok_or_else(|| CommandError::not_found("quick-resume state"))?;
    tokio::fs::remove_file(file).await?;
    Ok(())
}
