//! Box art, scans and manuals for an emulated game, looked up through the
//! Depot's ScreenScraper accounts (section 8.16). Files are kept under the
//! data folder, which the asset protocol serves, after their BLAKE3 sum is
//! checked against the one the Depot published.

use std::path::PathBuf;

use patina_core::scans::{ScanFormat, ScanLookup, ScanQuery, screenscraper_system};
use tauri::AppHandle;
use tauri_plugin_opener::OpenerExt;

use crate::error::{CommandError, CommandResult, ErrorCode};
use crate::state::AppState;

const SCANS_DIR: &str = "scans";
const MAX_IMAGE_BYTES: u64 = 32 * 1024 * 1024;
const MAX_MANUAL_BYTES: u64 = 300 * 1024 * 1024;

/// The ROM ScreenScraper knows: the original file, never a patched copy.
async fn query(state: &AppState, game_id: &str) -> CommandResult<Option<ScanQuery>> {
    let platform = crate::launch::game_platform(state, game_id).await?;
    if screenscraper_system(platform).is_none() {
        return Ok(None);
    }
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
    let Some(file_name) = rom
        .file_name()
        .and_then(|name| name.to_str())
        .map(str::to_owned)
    else {
        return Ok(None);
    };
    let size_bytes = tokio::fs::metadata(&rom).await?.len();
    let rom_crc32 = crate::identify::rom_crc32(&state.pool, &rom).await?;
    let serial = sqlx::query_scalar!(
        "SELECT serial FROM game_sources WHERE game_id = ? AND serial IS NOT NULL LIMIT 1",
        game_id
    )
    .fetch_optional(&state.pool)
    .await?
    .flatten();
    Ok(Some(ScanQuery {
        platform,
        rom_crc32,
        size_bytes,
        file_name,
        serial,
    }))
}

/// `None` when the game is not a ROM ScreenScraper could know.
pub async fn look_up(state: &AppState, game_id: &str) -> CommandResult<Option<ScanLookup>> {
    let Some(query) = query(state, game_id).await? else {
        return Ok(None);
    };
    let client = crate::depot::client(state).await?;
    client.scans(&query).await.map(Some)
}

/// The kept file of a medium, downloaded the first time.
pub async fn file(state: &AppState, media_id: i64, format: ScanFormat) -> CommandResult<PathBuf> {
    let folder = state.paths.data_dir.join(SCANS_DIR);
    let path = folder.join(format!("{media_id}.{}", format.extension()));
    if tokio::fs::try_exists(&path).await? {
        return Ok(path);
    }
    tokio::fs::create_dir_all(&folder).await?;
    let partial = folder.join(format!("{media_id}.partial"));
    let max_bytes = if format == ScanFormat::Pdf {
        MAX_MANUAL_BYTES
    } else {
        MAX_IMAGE_BYTES
    };
    let client = crate::depot::client(state).await?;
    let published = match client.download_scan(media_id, &partial, max_bytes).await {
        Ok(published) => published,
        Err(error) => {
            let _ = tokio::fs::remove_file(&partial).await;
            return Err(error);
        }
    };
    let check = partial.clone();
    let checksum =
        tokio::task::spawn_blocking(move || crate::downloads::blake3_file(&check)).await??;
    let start = {
        let check = partial.clone();
        tokio::task::spawn_blocking(move || -> std::io::Result<Vec<u8>> {
            use std::io::Read;
            let mut start = vec![0_u8; 8];
            let read = std::fs::File::open(&check)?.read(&mut start)?;
            start.truncate(read);
            Ok(start)
        })
        .await??
    };
    if published.as_deref() != Some(checksum.as_str()) || !format.matches(&start) {
        let _ = tokio::fs::remove_file(&partial).await;
        return Err(CommandError::new(
            ErrorCode::ChecksumMismatch,
            "the scan arrived damaged",
        ));
    }
    tokio::fs::rename(&partial, &path).await?;
    Ok(path)
}

/// A PDF manual's bytes, for the launcher's own viewer. The file was
/// checked when it was kept: its sum and its `%PDF` start.
pub async fn read_manual(state: &AppState, media_id: i64) -> CommandResult<Vec<u8>> {
    let path = file(state, media_id, ScanFormat::Pdf).await?;
    let size = tokio::fs::metadata(&path).await?.len();
    if size > MAX_MANUAL_BYTES {
        return Err(CommandError::new(
            ErrorCode::InvalidInput,
            "that manual is too big to show",
        ));
    }
    Ok(tokio::fs::read(&path).await?)
}

/// Opens a PDF manual in the system's viewer.
pub async fn open_manual(app: &AppHandle, state: &AppState, media_id: i64) -> CommandResult<()> {
    let path = file(state, media_id, ScanFormat::Pdf).await?;
    app.opener()
        .open_path(path.to_string_lossy(), None::<&str>)
        .map_err(|error| CommandError::new(ErrorCode::Internal, error.to_string()))
}
