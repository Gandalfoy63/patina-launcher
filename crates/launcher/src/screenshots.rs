//! A game's screenshots: Patina's own folder (pictures added by hand or
//! fetched from the Depot) and Steam's screenshot folder. With a Depot
//! linked they are kept there too, by hand or by the sync setting.
//!
//! Every action takes a path from the gallery the backend lists itself,
//! never a path the page made up, so no other file can be read or removed.

use std::collections::HashMap;
use std::io::Read;
use std::path::{Path, PathBuf};
use std::time::Duration;

use patina_core::screenshots::{
    DepotScreenshot, ImageFormat, MAX_SCREENSHOT_BYTES, UploadScreenshotQuery,
};
use serde::Serialize;
use sha2::{Digest, Sha256};
use tauri::{AppHandle, Manager};
use ts_rs::TS;

use crate::db::now_seconds;
use crate::error::{CommandError, CommandResult, ErrorCode};
use crate::state::AppState;

const SCREENSHOTS_DIR: &str = "screenshots";
const SNIFF_BYTES: usize = 12;
/// More pictures than this in one folder are skipped past, newest kept.
const MAX_LISTED: usize = 500;
const SYNC_INTERVAL: Duration = Duration::from_secs(30 * 60);
const FIRST_SYNC_DELAY: Duration = Duration::from_secs(120);
/// Steam keeps each account's screenshots under `userdata/<id>/760/remote/<app id>/screenshots`.
const STEAM_SCREENSHOTS_APP: &str = "760";

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, TS)]
#[serde(rename_all = "snake_case")]
#[ts(export)]
pub enum ScreenshotSource {
    Patina,
    Steam,
}

#[derive(Debug, Clone, Serialize, TS)]
#[ts(export)]
pub struct LocalScreenshot {
    pub path: String,
    pub source: ScreenshotSource,
    #[ts(type = "number")]
    pub taken_at: i64,
    #[ts(type = "number")]
    pub size_bytes: i64,
    /// Its copy on the Depot, when there is one.
    pub depot_id: Option<String>,
}

#[derive(Debug, Clone, Serialize, TS)]
#[ts(export)]
pub struct ScreenshotGallery {
    pub local: Vec<LocalScreenshot>,
    /// Pictures on the Depot this device does not have.
    pub depot_only: Vec<DepotScreenshot>,
    pub is_depot_linked: bool,
    pub is_depot_unavailable: bool,
}

struct Found {
    path: PathBuf,
    source: ScreenshotSource,
    taken_at: i64,
    size_bytes: u64,
}

pub(crate) fn patina_folder(state: &AppState, game_id: &str) -> CommandResult<PathBuf> {
    if uuid::Uuid::try_parse(game_id).is_err() {
        return Err(CommandError::not_found("game"));
    }
    Ok(state.paths.data_dir.join(SCREENSHOTS_DIR).join(game_id))
}

fn steam_folders(app_id: &str) -> Vec<PathBuf> {
    let Some(steam) = patina_importers::steam::SteamSource::detect() else {
        return Vec::new();
    };
    let Ok(accounts) = std::fs::read_dir(steam.root().join("userdata")) else {
        return Vec::new();
    };
    accounts
        .flatten()
        .filter(|entry| {
            entry
                .file_name()
                .to_string_lossy()
                .bytes()
                .all(|byte| byte.is_ascii_digit())
        })
        .map(|entry| {
            entry
                .path()
                .join(STEAM_SCREENSHOTS_APP)
                .join("remote")
                .join(app_id)
                .join("screenshots")
        })
        .filter(|folder| folder.is_dir())
        .collect()
}

fn image_format(path: &Path) -> Option<ImageFormat> {
    let mut header = [0_u8; SNIFF_BYTES];
    let read = std::fs::File::open(path)
        .and_then(|mut file| file.read(&mut header))
        .ok()?;
    ImageFormat::sniff(&header[..read])
}

/// Pictures directly in `folder` (Steam's thumbnails folder is left out). Blocking.
fn scan_folder(folder: &Path, source: ScreenshotSource) -> Vec<Found> {
    let Ok(entries) = std::fs::read_dir(folder) else {
        return Vec::new();
    };
    let mut found: Vec<Found> = entries
        .flatten()
        .filter_map(|entry| {
            let metadata = entry.metadata().ok()?;
            if !metadata.is_file() || metadata.len() == 0 || metadata.len() > MAX_SCREENSHOT_BYTES {
                return None;
            }
            let path = entry.path();
            image_format(&path)?;
            let taken_at = metadata
                .modified()
                .ok()
                .and_then(|time| time.duration_since(std::time::UNIX_EPOCH).ok())
                .map_or(0, |age| i64::try_from(age.as_secs()).unwrap_or(0));
            Some(Found {
                path,
                source,
                taken_at,
                size_bytes: metadata.len(),
            })
        })
        .collect();
    found.sort_by_key(|item| std::cmp::Reverse(item.taken_at));
    found.truncate(MAX_LISTED);
    found
}

fn sha256_file(path: &Path) -> std::io::Result<String> {
    let mut file = std::fs::File::open(path)?;
    let mut hasher = Sha256::new();
    let mut buffer = vec![0_u8; 64 * 1024];
    loop {
        let read = file.read(&mut buffer)?;
        if read == 0 {
            break;
        }
        hasher.update(&buffer[..read]);
    }
    Ok(hasher
        .finalize()
        .iter()
        .map(|byte| format!("{byte:02x}"))
        .collect())
}

struct GameRef {
    game_key: String,
    steam_app_id: Option<String>,
}

async fn game_ref(state: &AppState, game_id: &str) -> CommandResult<GameRef> {
    let game_key = sqlx::query_scalar!("SELECT merge_key FROM games WHERE id = ?", game_id)
        .fetch_optional(&state.pool)
        .await?
        .ok_or_else(|| CommandError::not_found("game"))?;
    let steam_app_id = sqlx::query_scalar!(
        "SELECT external_id FROM game_sources WHERE game_id = ? AND store = 'steam'",
        game_id
    )
    .fetch_optional(&state.pool)
    .await?
    .filter(|id| patina_metadata::steam_news::is_app_id(id));
    Ok(GameRef {
        game_key,
        steam_app_id,
    })
}

/// Every picture of the game on this device, with its SHA-256.
async fn local_files(
    app: &AppHandle,
    state: &AppState,
    game_id: &str,
) -> CommandResult<Vec<(Found, String)>> {
    let game = game_ref(state, game_id).await?;
    let own = patina_folder(state, game_id)?;
    let app_id = game.steam_app_id.clone();
    let (found, steam) = tokio::task::spawn_blocking(move || {
        let mut found = scan_folder(&own, ScreenshotSource::Patina);
        let steam = app_id.as_deref().map(steam_folders).unwrap_or_default();
        for folder in &steam {
            found.extend(scan_folder(folder, ScreenshotSource::Steam));
        }
        (found, steam)
    })
    .await?;
    // Steam's folders are outside the data folder the page may show.
    for folder in steam {
        if let Err(error) = app.asset_protocol_scope().allow_directory(&folder, false) {
            tracing::warn!(%error, "could not show Steam screenshots");
        }
    }
    let mut hashed = Vec::with_capacity(found.len());
    for item in found {
        let checksum = checksum(state, &item).await?;
        hashed.push((item, checksum));
    }
    Ok(hashed)
}

/// The cached SHA-256, or a new one when the file changed.
async fn checksum(state: &AppState, item: &Found) -> CommandResult<String> {
    let path = item.path.to_string_lossy().into_owned();
    let size = i64::try_from(item.size_bytes).unwrap_or(i64::MAX);
    let cached = sqlx::query!(
        "SELECT size_bytes, modified_at, checksum FROM screenshot_hashes WHERE path = ?",
        path
    )
    .fetch_optional(&state.pool)
    .await?;
    if let Some(cached) = cached
        && cached.size_bytes == size
        && cached.modified_at == item.taken_at
    {
        return Ok(cached.checksum);
    }
    let file = item.path.clone();
    let checksum = tokio::task::spawn_blocking(move || sha256_file(&file)).await??;
    sqlx::query!(
        "INSERT INTO screenshot_hashes (path, size_bytes, modified_at, checksum) VALUES (?, ?, ?, ?)
         ON CONFLICT (path) DO UPDATE SET size_bytes = excluded.size_bytes,
             modified_at = excluded.modified_at, checksum = excluded.checksum",
        path,
        size,
        item.taken_at,
        checksum
    )
    .execute(&state.pool)
    .await?;
    Ok(checksum)
}

async fn is_linked(state: &AppState) -> bool {
    crate::depot::status(&state.pool, &state.profile_id())
        .await
        .is_ok_and(|status| status.is_linked)
}

pub async fn gallery(
    app: &AppHandle,
    state: &AppState,
    game_id: &str,
) -> CommandResult<ScreenshotGallery> {
    let files = local_files(app, state, game_id).await?;
    let is_depot_linked = is_linked(state).await;
    let mut remote: Vec<DepotScreenshot> = Vec::new();
    let mut is_depot_unavailable = false;
    if is_depot_linked {
        let game = game_ref(state, game_id).await?;
        match crate::depot::client(state)
            .await?
            .screenshots(&game.game_key)
            .await
        {
            Ok(list) => remote = list,
            Err(error) => {
                tracing::info!(?error, "could not list screenshots on the Depot");
                is_depot_unavailable = true;
            }
        }
    }
    let by_checksum: HashMap<&str, &DepotScreenshot> = remote
        .iter()
        .map(|shot| (shot.checksum.as_str(), shot))
        .collect();
    let local: Vec<LocalScreenshot> = files
        .iter()
        .map(|(item, checksum)| LocalScreenshot {
            path: item.path.to_string_lossy().into_owned(),
            source: item.source,
            taken_at: item.taken_at,
            size_bytes: i64::try_from(item.size_bytes).unwrap_or(i64::MAX),
            depot_id: by_checksum
                .get(checksum.as_str())
                .map(|shot| shot.id.clone()),
        })
        .collect();
    let here: std::collections::HashSet<&str> = files
        .iter()
        .map(|(_, checksum)| checksum.as_str())
        .collect();
    let depot_only = remote
        .iter()
        .filter(|shot| !here.contains(shot.checksum.as_str()))
        .cloned()
        .collect();
    Ok(ScreenshotGallery {
        local,
        depot_only,
        is_depot_linked,
        is_depot_unavailable,
    })
}

/// A file of the gallery, looked up by the path the page sends back.
async fn find_local(
    app: &AppHandle,
    state: &AppState,
    game_id: &str,
    path: &str,
) -> CommandResult<(Found, String)> {
    local_files(app, state, game_id)
        .await?
        .into_iter()
        .find(|(item, _)| item.path.to_string_lossy() == path)
        .ok_or_else(|| CommandError::not_found("screenshot"))
}

/// A gallery picture's bytes, for the editor: a page canvas cannot export
/// pictures loaded from the asset protocol.
pub async fn read_bytes(
    app: &AppHandle,
    state: &AppState,
    game_id: &str,
    path: &str,
) -> CommandResult<Vec<u8>> {
    let (item, _) = find_local(app, state, game_id, path).await?;
    if item.size_bytes > MAX_SCREENSHOT_BYTES {
        return Err(CommandError::new(
            ErrorCode::WrongFile,
            "the picture is too large",
        ));
    }
    Ok(tokio::fs::read(&item.path).await?)
}

/// Saves an edited picture from the editor as a new picture in Patina's
/// folder for the game; the original stays. Only PNG, JPEG or WebP.
pub async fn save_edited(state: &AppState, game_id: &str, bytes: Vec<u8>) -> CommandResult<String> {
    game_ref(state, game_id).await?;
    let format = ImageFormat::sniff(&bytes[..bytes.len().min(SNIFF_BYTES)])
        .filter(|_| u64::try_from(bytes.len()).is_ok_and(|size| size <= MAX_SCREENSHOT_BYTES))
        .ok_or_else(|| {
            CommandError::new(ErrorCode::WrongFile, "the edited picture is not valid")
        })?;
    let folder = patina_folder(state, game_id)?;
    tokio::fs::create_dir_all(&folder).await?;
    let path = folder.join(format!("{}.{}", uuid::Uuid::new_v4(), format.extension()));
    tokio::fs::write(&path, bytes).await?;
    Ok(path.display().to_string())
}

/// Copies picked pictures into Patina's folder for the game. Not a picture,
/// or too large: refused, and nothing is copied.
pub async fn add(state: &AppState, game_id: &str, paths: Vec<String>) -> CommandResult<()> {
    game_ref(state, game_id).await?;
    let folder = patina_folder(state, game_id)?;
    tokio::task::spawn_blocking(move || -> CommandResult<()> {
        let mut picked = Vec::with_capacity(paths.len());
        for path in paths.iter().map(PathBuf::from) {
            let metadata = std::fs::metadata(&path)?;
            let format = image_format(&path)
                .filter(|_| metadata.is_file() && metadata.len() <= MAX_SCREENSHOT_BYTES)
                .ok_or_else(|| {
                    CommandError::new(ErrorCode::WrongFile, "pick PNG, JPEG or WebP pictures")
                })?;
            picked.push((path, format));
        }
        std::fs::create_dir_all(&folder)?;
        for (path, format) in picked {
            let name = format!("{}.{}", uuid::Uuid::new_v4(), format.extension());
            std::fs::copy(&path, folder.join(name))?;
        }
        Ok(())
    })
    .await?
}

/// Deletes a picture from Patina's folder. Steam's pictures stay Steam's.
pub async fn delete(
    app: &AppHandle,
    state: &AppState,
    game_id: &str,
    path: &str,
) -> CommandResult<()> {
    let (item, _) = find_local(app, state, game_id, path).await?;
    if item.source != ScreenshotSource::Patina {
        return Err(CommandError::new(
            ErrorCode::InvalidInput,
            "Steam keeps this picture",
        ));
    }
    tokio::fs::remove_file(&item.path).await?;
    let text = item.path.to_string_lossy().into_owned();
    sqlx::query!("DELETE FROM screenshot_hashes WHERE path = ?", text)
        .execute(&state.pool)
        .await?;
    Ok(())
}

async fn upload_found(
    state: &AppState,
    game_key: &str,
    item: &Found,
    checksum: &str,
) -> CommandResult<DepotScreenshot> {
    let bytes = tokio::fs::read(&item.path).await?;
    let details = UploadScreenshotQuery {
        game_key: game_key.to_owned(),
        // A file dated before 2000 has a wrong clock; the upload date is closer.
        taken_at: if item.taken_at > 946_684_800 {
            item.taken_at
        } else {
            now_seconds()
        },
    };
    crate::depot::client(state)
        .await?
        .upload_screenshot(bytes, &details, checksum)
        .await
}

pub async fn upload(
    app: &AppHandle,
    state: &AppState,
    game_id: &str,
    path: &str,
) -> CommandResult<()> {
    let (item, checksum) = find_local(app, state, game_id, path).await?;
    let game = game_ref(state, game_id).await?;
    upload_found(state, &game.game_key, &item, &checksum)
        .await
        .map(|_| ())
}

/// Fetches a picture from the Depot into Patina's folder, checked against
/// its SHA-256 and its image type.
pub async fn download(state: &AppState, game_id: &str, screenshot_id: &str) -> CommandResult<()> {
    let game = game_ref(state, game_id).await?;
    let client = crate::depot::client(state).await?;
    let shot = client
        .screenshots(&game.game_key)
        .await?
        .into_iter()
        .find(|shot| shot.id == screenshot_id)
        .ok_or_else(|| CommandError::not_found("screenshot"))?;
    let bytes = client.screenshot_file(&shot.id).await?;
    let actual: String = Sha256::digest(&bytes)
        .iter()
        .map(|byte| format!("{byte:02x}"))
        .collect();
    let format = ImageFormat::sniff(&bytes[..bytes.len().min(SNIFF_BYTES)]);
    if actual != shot.checksum || format != Some(shot.format) {
        return Err(CommandError::new(
            ErrorCode::ChecksumMismatch,
            "the screenshot arrived damaged",
        ));
    }
    let folder = patina_folder(state, game_id)?;
    tokio::fs::create_dir_all(&folder).await?;
    let target = folder.join(format!("{}.{}", shot.id, shot.format.extension()));
    let partial = target.with_extension("part");
    tokio::fs::write(&partial, &bytes).await?;
    tokio::fs::rename(&partial, &target).await?;
    // Dated as taken, so it sorts where it belongs.
    let taken =
        std::time::UNIX_EPOCH + Duration::from_secs(u64::try_from(shot.taken_at).unwrap_or(0));
    let file = target.clone();
    tokio::task::spawn_blocking(move || {
        std::fs::File::options()
            .write(true)
            .open(file)?
            .set_modified(taken)
    })
    .await??;
    Ok(())
}

pub async fn delete_from_depot(state: &AppState, screenshot_id: &str) -> CommandResult<()> {
    crate::depot::client(state)
        .await?
        .delete_screenshot(screenshot_id)
        .await
}

/// Keeps every game's screenshots on the Depot, when the setting is on.
pub async fn run(app: AppHandle) {
    tokio::time::sleep(FIRST_SYNC_DELAY).await;
    loop {
        if let Err(error) = sync_all(&app).await {
            tracing::info!(?error, "screenshot sync stopped");
        }
        tokio::time::sleep(SYNC_INTERVAL).await;
    }
}

async fn sync_all(app: &AppHandle) -> CommandResult<()> {
    let state = app.state::<AppState>();
    if !crate::db::load_settings(&state.pool)
        .await?
        .sync_screenshots
        || !is_linked(&state).await
    {
        return Ok(());
    }
    let game_ids = sqlx::query_scalar!(r#"SELECT id AS "id!" FROM games"#)
        .fetch_all(&state.pool)
        .await?;
    for game_id in game_ids {
        let files = local_files(app, &state, &game_id).await?;
        if files.is_empty() {
            continue;
        }
        let game = game_ref(&state, &game_id).await?;
        let on_depot: std::collections::HashSet<String> = crate::depot::client(&state)
            .await?
            .screenshots(&game.game_key)
            .await?
            .into_iter()
            .map(|shot| shot.checksum)
            .collect();
        for (item, checksum) in files
            .iter()
            .filter(|(_, checksum)| !on_depot.contains(checksum))
        {
            upload_found(&state, &game.game_key, item, checksum).await?;
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn lists_only_pictures_newest_first() {
        let folder = tempfile::tempdir().unwrap();
        let png = folder.path().join("a.png");
        std::fs::write(&png, b"\x89PNG\r\n\x1a\nimage").unwrap();
        let jpg = folder.path().join("b.jpg");
        std::fs::write(&jpg, [0xff, 0xd8, 0xff, 0xe0, 1, 2]).unwrap();
        std::fs::write(folder.path().join("notes.txt"), "not a picture").unwrap();
        std::fs::write(folder.path().join("fake.png"), "<svg/>").unwrap();
        std::fs::create_dir(folder.path().join("thumbnails")).unwrap();
        let old = std::time::UNIX_EPOCH + Duration::from_secs(1_700_000_000);
        std::fs::File::options()
            .write(true)
            .open(&png)
            .unwrap()
            .set_modified(old)
            .unwrap();

        let found = scan_folder(folder.path(), ScreenshotSource::Steam);
        let names: Vec<_> = found
            .iter()
            .map(|item| {
                item.path
                    .file_name()
                    .unwrap()
                    .to_string_lossy()
                    .into_owned()
            })
            .collect();
        assert_eq!(names, vec!["b.jpg", "a.png"]);
        assert_eq!(found[1].taken_at, 1_700_000_000);
    }

    #[test]
    fn hashes_files() {
        let folder = tempfile::tempdir().unwrap();
        let file = folder.path().join("a.png");
        std::fs::write(&file, b"abc").unwrap();
        assert_eq!(
            sha256_file(&file).unwrap(),
            "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad"
        );
    }
}
