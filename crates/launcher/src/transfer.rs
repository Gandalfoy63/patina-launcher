//! Install from a drive (section 8.16): copies a game Patina laid out to a
//! USB drive or network share with a BLAKE3 checksum for every file, and
//! installs such a copy on another PC, checked file by file, registered as
//! if it had been downloaded.

use std::collections::BTreeMap;
use std::fs::File;
use std::io::{Read, Write};
use std::path::{Path, PathBuf};

use patina_core::manifest::{
    GameManifest, MANIFEST_DIR, MANIFEST_FILE, is_contained_relative_path,
};
use patina_core::platform::Platform;
use serde::Serialize;
use tauri::{AppHandle, Manager};
use ts_rs::TS;

use crate::error::{CommandError, CommandResult, ErrorCode};
use crate::state::AppState;

const PARTIAL_SUFFIX: &str = ".patina-partial";
const COPY_BUFFER_BYTES: usize = 1024 * 1024;
/// Room left on the drive after a copy.
const FREE_SPACE_MARGIN: u64 = 512 * 1024 * 1024;

fn mismatch() -> CommandError {
    CommandError::new(
        ErrorCode::ChecksumMismatch,
        "a copied file does not match the original",
    )
}

fn invalid(detail: &str) -> CommandError {
    CommandError::new(ErrorCode::InvalidInput, detail)
}

/// Copies one file and returns the BLAKE3 hex of what it read, then reads
/// the copy back to check it. Blocking.
fn copy_hashed(from: &Path, to: &Path) -> CommandResult<String> {
    let mut source = File::open(from)?;
    let mut target = File::create(to)?;
    let mut hasher = blake3::Hasher::new();
    let mut buffer = vec![0_u8; COPY_BUFFER_BYTES];
    loop {
        let read = source.read(&mut buffer)?;
        if read == 0 {
            break;
        }
        hasher.update(&buffer[..read]);
        target.write_all(&buffer[..read])?;
    }
    target.sync_all()?;
    let expected = hasher.finalize().to_hex().to_string();
    if crate::downloads::blake3_file(to)? != expected {
        return Err(mismatch());
    }
    Ok(expected)
}

fn read_manifest(game_dir: &Path) -> CommandResult<GameManifest> {
    let text = std::fs::read_to_string(game_dir.join(MANIFEST_DIR).join(MANIFEST_FILE))
        .map_err(|_| invalid("this folder holds no Patina game"))?;
    GameManifest::parse(&text).map_err(|_| invalid("the game's manifest is not valid"))
}

fn is_metadata(relative: &Path) -> bool {
    relative
        .components()
        .next()
        .is_some_and(|first| first.as_os_str() == MANIFEST_DIR)
}

/// Copies `game_dir` to the new folder `to`, checking every file, and
/// writes the copy's manifest with the checksum of every file it holds, so
/// the other PC can check them all. Blocking.
pub fn export_folder(game_dir: &Path, to: &Path) -> CommandResult<()> {
    if to.exists() {
        return Err(invalid("a folder with that name is already there"));
    }
    let mut manifest = read_manifest(game_dir)?;
    let mut checksums = BTreeMap::new();
    for entry in walkdir::WalkDir::new(game_dir).follow_links(false) {
        let entry =
            entry.map_err(|error| CommandError::new(ErrorCode::Storage, error.to_string()))?;
        let relative = entry
            .path()
            .strip_prefix(game_dir)
            .expect("walkdir stays below its root");
        let target = to.join(relative);
        let kind = entry.file_type();
        if kind.is_dir() {
            std::fs::create_dir_all(&target)?;
        } else if kind.is_file() {
            let checksum = copy_hashed(entry.path(), &target)?;
            if !is_metadata(relative) {
                let name = relative.to_string_lossy().replace('\\', "/");
                checksums.insert(name, format!("blake3:{checksum}"));
            }
        } else if kind.is_symlink() {
            let (link, pointed) = crate::storage::inside_link(game_dir, entry.path())?
                .ok_or_else(|| invalid("the game has a link that points outside its folder"))?;
            crate::storage::make_link(to, &link, &pointed)?;
        }
    }
    manifest.checksums = checksums;
    std::fs::write(
        to.join(MANIFEST_DIR).join(MANIFEST_FILE),
        manifest.to_json(),
    )?;
    Ok(())
}

#[derive(Debug, Clone, Serialize, TS)]
#[ts(export)]
pub struct DriveGame {
    pub title: String,
    pub platform: Platform,
    pub version: Option<String>,
    #[ts(type = "number")]
    pub files: u64,
    #[ts(type = "number")]
    pub size_bytes: i64,
    /// This PC already has this copy installed.
    pub is_installed: bool,
}

/// Every regular file outside `.patina` has a checksum in the manifest, and
/// the manifest names no file outside the folder. Returns the file count
/// and bytes. Blocking.
pub fn check_coverage(game_dir: &Path, manifest: &GameManifest) -> CommandResult<(u64, u64)> {
    if manifest
        .checksums
        .keys()
        .any(|path| !is_contained_relative_path(path))
    {
        return Err(invalid(
            "the game's manifest lists a file outside its folder",
        ));
    }
    let (mut files, mut bytes) = (0, 0);
    for entry in walkdir::WalkDir::new(game_dir).follow_links(false) {
        let entry =
            entry.map_err(|error| CommandError::new(ErrorCode::Storage, error.to_string()))?;
        if !entry.file_type().is_file() {
            continue;
        }
        let relative = entry
            .path()
            .strip_prefix(game_dir)
            .expect("walkdir stays below its root");
        if is_metadata(relative) {
            continue;
        }
        let name = relative.to_string_lossy().replace('\\', "/");
        let is_listed = manifest
            .checksums
            .get(&name)
            .is_some_and(|checksum| checksum.starts_with("blake3:"));
        if !is_listed {
            return Err(invalid(
                "some files have no checksum: copy the game with Patina's Copy to a drive",
            ));
        }
        files += 1;
        bytes += entry.metadata().map_err(std::io::Error::from)?.len();
    }
    Ok((files, bytes))
}

async fn is_installed_here(state: &AppState, manifest: &GameManifest) -> CommandResult<bool> {
    let store = manifest
        .store
        .unwrap_or(patina_core::game::Store::Manual)
        .id();
    Ok(sqlx::query_scalar!(
        r#"SELECT 1 AS "found!: i64" FROM game_sources WHERE store = ? AND external_id = ? AND is_installed = 1"#,
        store,
        manifest.id
    )
    .fetch_optional(&state.pool)
    .await?
    .is_some())
}

/// What a folder on a drive holds, before installing it.
pub async fn inspect(state: &AppState, folder: PathBuf) -> CommandResult<DriveGame> {
    let (manifest, files, bytes) = tokio::task::spawn_blocking(move || -> CommandResult<_> {
        let manifest = read_manifest(&folder)?;
        let (files, bytes) = check_coverage(&folder, &manifest)?;
        Ok((manifest, files, bytes))
    })
    .await??;
    Ok(DriveGame {
        is_installed: is_installed_here(state, &manifest).await?,
        title: manifest.title,
        platform: manifest.platform,
        version: manifest.version,
        files,
        size_bytes: i64::try_from(bytes).unwrap_or(i64::MAX),
    })
}

/// Copies a game Patina laid out into `destination`, a folder on a drive.
pub async fn export_game(
    state: &AppState,
    game_id: &str,
    destination: PathBuf,
) -> CommandResult<String> {
    let game = crate::relocate::movable_game(state, game_id)
        .await?
        .ok_or_else(|| invalid("Patina cannot copy this game"))?;
    if !destination.is_dir() {
        return Err(invalid("choose a folder that exists"));
    }
    if destination.starts_with(&game.game_dir) {
        return Err(invalid("choose a folder outside the game"));
    }
    let name = game
        .game_dir
        .file_name()
        .ok_or_else(|| invalid("the game folder has no name"))?;
    let target = destination.join(name);
    let size = tokio::task::spawn_blocking({
        let game_dir = game.game_dir.clone();
        move || crate::storage::folder_size(&game_dir)
    })
    .await?;
    ensure_room(&destination, size).await?;
    let partial = partial_of(&target);
    tokio::task::spawn_blocking({
        let (game_dir, target, partial) = (game.game_dir.clone(), target.clone(), partial.clone());
        move || -> CommandResult<()> {
            if target.exists() {
                return Err(invalid("a folder with that name is already there"));
            }
            if partial.exists() {
                std::fs::remove_dir_all(&partial)?;
            }
            if let Err(error) = export_folder(&game_dir, &partial) {
                let _ = std::fs::remove_dir_all(&partial);
                return Err(error);
            }
            std::fs::rename(&partial, &target)?;
            Ok(())
        }
    })
    .await??;
    tracing::info!(game_id, "copied a game to a drive");
    Ok(target.display().to_string())
}

fn partial_of(path: &Path) -> PathBuf {
    let mut partial = path.as_os_str().to_owned();
    partial.push(PARTIAL_SUFFIX);
    PathBuf::from(partial)
}

async fn ensure_room(folder: &Path, bytes: u64) -> CommandResult<()> {
    let folder = folder.to_path_buf();
    let free = tokio::task::spawn_blocking(move || {
        let disks = crate::storage::disks();
        crate::storage::disk_of(&disks, &folder).map(|disk| disk.free_bytes)
    })
    .await?;
    if free.is_some_and(|free| free < bytes.saturating_add(FREE_SPACE_MARGIN)) {
        return Err(CommandError::new(
            ErrorCode::DiskFull,
            "not enough free space",
        ));
    }
    Ok(())
}

/// Installs the game in `source` into library folder `library_folder_id`,
/// every file checked against its checksum, then adds it to the library.
pub async fn import_game(
    app: &AppHandle,
    source: PathBuf,
    library_folder_id: i64,
) -> CommandResult<()> {
    let state = app.state::<AppState>();
    let root = sqlx::query_scalar!(
        "SELECT path FROM library_folders WHERE id = ?",
        library_folder_id
    )
    .fetch_optional(&state.pool)
    .await?
    .map(PathBuf::from)
    .ok_or_else(|| CommandError::not_found("library folder"))?;
    let preview = inspect(&state, source.clone()).await?;
    if preview.is_installed {
        return Err(invalid("this game is already installed here"));
    }
    let manifest = {
        let source = source.clone();
        tokio::task::spawn_blocking(move || read_manifest(&source)).await??
    };
    let target = patina_importers::library_folder::game_folder(
        &root,
        manifest.platform,
        &manifest.format,
        &patina_importers::library_folder::folder_name(&manifest.title),
    );
    if source.starts_with(&root) || target.starts_with(&source) {
        return Err(invalid("choose a folder outside your library"));
    }
    let size = u64::try_from(preview.size_bytes).unwrap_or(0);
    let free = crate::storage::free_after_queue(&state, &root).await?;
    let needed = i64::try_from(size.saturating_add(FREE_SPACE_MARGIN)).unwrap_or(i64::MAX);
    if free.is_some_and(|free| free < needed) {
        return Err(CommandError::new(
            ErrorCode::DiskFull,
            "not enough free space",
        ));
    }
    tokio::task::spawn_blocking({
        let target = target.clone();
        move || -> CommandResult<()> {
            if target.exists() {
                return Err(invalid("a game folder with that name is already there"));
            }
            let partial = partial_of(&target);
            if partial.exists() {
                std::fs::remove_dir_all(&partial)?;
            }
            if let Some(parent) = partial.parent() {
                std::fs::create_dir_all(parent)?;
            }
            if let Err(error) = crate::storage::copy_verified(&source, &partial) {
                let _ = std::fs::remove_dir_all(&partial);
                return Err(error);
            }
            std::fs::rename(&partial, &target)?;
            Ok(())
        }
    })
    .await??;
    tracing::info!("installed a game from a drive");
    crate::import::import_all(app).await?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn game(root: &Path) -> PathBuf {
        let game = root.join("Library/pc/native/Game");
        std::fs::create_dir_all(game.join(".patina")).unwrap();
        std::fs::create_dir_all(game.join("bin")).unwrap();
        std::fs::write(game.join("bin/game"), b"run me").unwrap();
        std::fs::write(game.join("saves.dat"), b"level 3").unwrap();
        let manifest = serde_json::json!({
            "schema_version": patina_core::manifest::CURRENT_SCHEMA_VERSION,
            "id": "game", "title": "Game", "platform": "pc", "format": "native",
            "launch": { "executable": "bin/game" }
        });
        std::fs::write(game.join(".patina/game.json"), manifest.to_string()).unwrap();
        game
    }

    #[test]
    fn an_exported_copy_lists_every_file_and_checks_out() {
        let root = tempfile::tempdir().unwrap();
        let game = game(root.path());
        let manifest = read_manifest(&game).unwrap();
        assert!(
            check_coverage(&game, &manifest).is_err(),
            "a folder without checksums is not installed from a drive"
        );

        let copy = root.path().join("usb/Game");
        export_folder(&game, &copy).unwrap();
        let exported = read_manifest(&copy).unwrap();
        assert_eq!(
            exported.checksums.keys().collect::<Vec<_>>(),
            ["bin/game", "saves.dat"]
        );
        assert_eq!(check_coverage(&copy, &exported).unwrap(), (2, 13));
        crate::storage::verify_checksums(&copy).unwrap();

        std::fs::write(copy.join("extra.dll"), b"MZ").unwrap();
        assert!(
            check_coverage(&copy, &exported).is_err(),
            "unlisted files are refused"
        );
        std::fs::remove_file(copy.join("extra.dll")).unwrap();

        std::fs::write(copy.join("saves.dat"), b"level 4").unwrap();
        let installed = root.path().join("Other/pc/native/Game");
        assert!(crate::storage::copy_verified(&copy, &installed).is_err());
    }
}
