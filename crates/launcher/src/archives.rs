//! Archive and restore (section 8.16): uninstalls a game Patina laid out
//! into a compressed archive in a library folder's `.patina-archives`, and
//! puts it back where it was without downloading anything.
//!
//! The archive is checked against the folder before the folder is removed,
//! and a restore is checked against the game's manifest checksums before it
//! becomes the game.

use std::fs::File;
use std::io::{BufWriter, Write};
use std::path::{Path, PathBuf};

use serde::Serialize;
use tauri::{AppHandle, Emitter, Manager};
use ts_rs::TS;

use crate::db::now_seconds;
use crate::error::{CommandError, CommandResult, ErrorCode};
use crate::state::AppState;

const ARCHIVE_FOLDER: &str = ".patina-archives";
const ARCHIVE_EXTENSION: &str = "tar.gz";
const PARTIAL_SUFFIX: &str = ".patina-partial";
/// Room left on the drive after archiving or restoring.
const FREE_SPACE_MARGIN: u64 = 512 * 1024 * 1024;
/// The tar root every file sits under.
const ARCHIVE_ROOT: &str = "game";

#[derive(Debug, Clone, Serialize, TS)]
#[ts(export)]
pub struct GameArchive {
    pub archive_path: String,
    pub original_path: String,
    #[ts(type = "number")]
    pub size_bytes: i64,
    #[ts(type = "number")]
    pub archived_bytes: i64,
    #[ts(type = "number")]
    pub created_at: i64,
}

/// What an archive holds, to compare with the folder it came from.
#[derive(Debug, PartialEq, Eq)]
pub struct Contents {
    pub files: u64,
    pub bytes: u64,
}

/// Writes `game_dir` to a gzip tar at `archive_path`, files under
/// [`ARCHIVE_ROOT`], and returns what went in and the game's links, which
/// tar restores refuse. Blocking.
pub fn write_archive(
    game_dir: &Path,
    archive_path: &Path,
) -> CommandResult<(Contents, Vec<(String, String)>)> {
    let file = File::create(archive_path)?;
    let encoder = flate2::write::GzEncoder::new(BufWriter::new(file), flate2::Compression::fast());
    let mut builder = tar::Builder::new(encoder);
    builder.follow_symlinks(false);
    let mut contents = Contents { files: 0, bytes: 0 };
    let mut links = Vec::new();
    for entry in walkdir::WalkDir::new(game_dir)
        .follow_links(false)
        .min_depth(1)
    {
        let entry =
            entry.map_err(|error| CommandError::new(ErrorCode::Storage, error.to_string()))?;
        let relative = entry
            .path()
            .strip_prefix(game_dir)
            .expect("walkdir stays below its root");
        let name = Path::new(ARCHIVE_ROOT).join(relative);
        let kind = entry.file_type();
        if kind.is_dir() {
            builder.append_dir(&name, entry.path())?;
        } else if kind.is_file() {
            builder.append_path_with_name(entry.path(), &name)?;
            contents.files += 1;
            contents.bytes += entry.metadata().map_err(std::io::Error::from)?.len();
        } else if kind.is_symlink() {
            let link = crate::storage::inside_link(game_dir, entry.path())?.ok_or_else(|| {
                CommandError::new(
                    ErrorCode::InvalidInput,
                    "the game has a link that points outside its folder",
                )
            })?;
            links.push(link);
        }
    }
    let mut writer = builder.into_inner()?.finish()?;
    writer.flush()?;
    writer
        .into_inner()
        .map_err(|error| std::io::Error::other(error.to_string()))?
        .sync_all()?;
    Ok((contents, links))
}

/// Reads the whole archive back and counts its files. Blocking.
pub fn read_contents(archive_path: &Path) -> CommandResult<Contents> {
    let file = File::open(archive_path)?;
    let mut archive = tar::Archive::new(flate2::read::GzDecoder::new(file));
    let mut contents = Contents { files: 0, bytes: 0 };
    for entry in archive.entries()? {
        let mut entry = entry?;
        if !entry.header().entry_type().is_file() {
            continue;
        }
        let read = std::io::copy(&mut entry, &mut std::io::sink())?;
        contents.files += 1;
        contents.bytes += read;
    }
    Ok(contents)
}

fn archive_unreadable(error: impl std::fmt::Display) -> CommandError {
    tracing::warn!(%error, "an archive could not be restored");
    CommandError::new(ErrorCode::InvalidInput, "the archive is damaged")
}

/// Unpacks into a partial folder, recreates the links, checks the manifest
/// checksums, then makes it the game folder. Blocking.
pub fn restore_archive(
    archive_path: &Path,
    original: &Path,
    links: &[(String, String)],
    size_bytes: u64,
) -> CommandResult<()> {
    let mut partial = original.as_os_str().to_owned();
    partial.push(PARTIAL_SUFFIX);
    let partial = PathBuf::from(partial);
    if partial.exists() {
        std::fs::remove_dir_all(&partial)?;
    }
    std::fs::create_dir_all(&partial)?;
    let result = (|| {
        patina_importers::archive::unpack_tar_gz(archive_path, &partial, size_bytes)
            .map_err(archive_unreadable)?;
        let game = partial.join(ARCHIVE_ROOT);
        for (link, target) in links {
            crate::storage::make_link(&game, link, target)?;
        }
        crate::storage::verify_checksums(&game)?;
        std::fs::rename(&game, original)?;
        Ok(())
    })();
    let _ = std::fs::remove_dir_all(&partial);
    result
}

async fn library_folder(state: &AppState, library_folder_id: i64) -> CommandResult<PathBuf> {
    sqlx::query_scalar!(
        "SELECT path FROM library_folders WHERE id = ?",
        library_folder_id
    )
    .fetch_optional(&state.pool)
    .await?
    .map(PathBuf::from)
    .ok_or_else(|| CommandError::not_found("library folder"))
}

pub async fn archive_of(state: &AppState, game_id: &str) -> CommandResult<Option<GameArchive>> {
    Ok(sqlx::query_as!(
        GameArchive,
        "SELECT archive_path, original_path, size_bytes, archived_bytes, created_at
         FROM game_archives WHERE game_id = ?",
        game_id
    )
    .fetch_optional(&state.pool)
    .await?)
}

fn ensure_not_running(state: &AppState, game_id: &str) -> CommandResult<()> {
    let is_running = state
        .running
        .lock()
        .expect("running lock is never poisoned")
        .contains_key(game_id);
    if is_running {
        return Err(CommandError::new(
            ErrorCode::InvalidInput,
            "quit the game first",
        ));
    }
    Ok(())
}

async fn ensure_room(state: &AppState, folder: &Path, bytes: u64) -> CommandResult<()> {
    let free = crate::storage::free_after_queue(state, folder).await?;
    let needed = i64::try_from(bytes.saturating_add(FREE_SPACE_MARGIN)).unwrap_or(i64::MAX);
    if free.is_some_and(|free| free < needed) {
        return Err(CommandError::new(
            ErrorCode::DiskFull,
            "not enough free space",
        ));
    }
    Ok(())
}

/// Archives `game_id` into library folder `library_folder_id`, then removes
/// the installed folder.
pub async fn archive_game(
    app: &AppHandle,
    game_id: &str,
    library_folder_id: i64,
) -> CommandResult<GameArchive> {
    let state = app.state::<AppState>();
    ensure_not_running(&state, game_id)?;
    if archive_of(&state, game_id).await?.is_some() {
        return Err(CommandError::new(
            ErrorCode::InvalidInput,
            "this game already has an archive",
        ));
    }
    let game = crate::relocate::movable_game(&state, game_id)
        .await?
        .ok_or_else(|| {
            CommandError::new(ErrorCode::InvalidInput, "Patina cannot archive this game")
        })?;
    let root = library_folder(&state, library_folder_id).await?;
    let folder = root.join(ARCHIVE_FOLDER);
    let archive_path = folder.join(format!("{game_id}.{ARCHIVE_EXTENSION}"));
    let game_dir = game.game_dir.clone();
    let size = tokio::task::spawn_blocking({
        let game_dir = game_dir.clone();
        move || crate::storage::folder_size(&game_dir)
    })
    .await?;
    // Compression can save little on game files: plan for the full size.
    ensure_room(&state, &root, size).await?;

    let (contents, links, archived_bytes) = tokio::task::spawn_blocking({
        let (game_dir, archive_path) = (game_dir.clone(), archive_path.clone());
        move || -> CommandResult<_> {
            std::fs::create_dir_all(archive_path.parent().expect("archives sit in a folder"))?;
            let mut partial = archive_path.as_os_str().to_owned();
            partial.push(PARTIAL_SUFFIX);
            let partial = PathBuf::from(partial);
            let written = write_archive(&game_dir, &partial).and_then(|(contents, links)| {
                if read_contents(&partial)? != contents {
                    return Err(CommandError::new(
                        ErrorCode::ChecksumMismatch,
                        "the archive does not match the game folder",
                    ));
                }
                Ok((contents, links))
            });
            let (contents, links) = match written {
                Ok(written) => written,
                Err(error) => {
                    let _ = std::fs::remove_file(&partial);
                    return Err(error);
                }
            };
            std::fs::rename(&partial, &archive_path)?;
            let archived_bytes = std::fs::metadata(&archive_path)?.len();
            Ok((contents, links, archived_bytes))
        }
    })
    .await??;

    let archive_text = archive_path.display().to_string();
    let original_text = game_dir.display().to_string();
    let links_json = serde_json::to_string(&links).expect("links serialize");
    let size_bytes = i64::try_from(contents.bytes).unwrap_or(i64::MAX);
    let archived = i64::try_from(archived_bytes).unwrap_or(i64::MAX);
    let now = now_seconds();
    let mut transaction = state.pool.begin().await?;
    sqlx::query!(
        "INSERT INTO game_archives (game_id, archive_path, original_path, links, size_bytes, archived_bytes, created_at)
         VALUES (?, ?, ?, ?, ?, ?, ?)",
        game_id,
        archive_text,
        original_text,
        links_json,
        size_bytes,
        archived,
        now
    )
    .execute(&mut *transaction)
    .await?;
    sqlx::query!(
        "UPDATE game_sources SET is_installed = 0 WHERE id = ?",
        game.source_id
    )
    .execute(&mut *transaction)
    .await?;
    transaction.commit().await?;

    tokio::fs::remove_dir_all(&game_dir)
        .await
        .map_err(|error| {
            tracing::warn!(%error, "an archived game folder could not be removed");
            CommandError::new(
                ErrorCode::Storage,
                "archived, but some files of the game folder could not be removed",
            )
        })?;
    tracing::info!(game_id, "archived a game");
    let _ = app.emit(crate::import::LIBRARY_CHANGED_EVENT, ());
    archive_of(&state, game_id)
        .await?
        .ok_or_else(|| CommandError::new(ErrorCode::Internal, "the archive was not recorded"))
}

/// Puts an archived game back where it was installed.
pub async fn restore_game(app: &AppHandle, game_id: &str) -> CommandResult<()> {
    let state = app.state::<AppState>();
    let row = sqlx::query!(
        "SELECT archive_path, original_path, links, size_bytes FROM game_archives WHERE game_id = ?",
        game_id
    )
    .fetch_optional(&state.pool)
    .await?
    .ok_or_else(|| CommandError::not_found("archive"))?;
    let original = PathBuf::from(&row.original_path);
    if original.exists() {
        return Err(CommandError::new(
            ErrorCode::InvalidInput,
            "a folder is already where the game goes",
        ));
    }
    let links: Vec<(String, String)> =
        serde_json::from_str(&row.links).map_err(archive_unreadable)?;
    let size = u64::try_from(row.size_bytes).unwrap_or(0);
    let parent = original.parent().map(Path::to_path_buf).unwrap_or_default();
    ensure_room(&state, &parent, size).await?;
    let archive_path = PathBuf::from(&row.archive_path);
    tokio::task::spawn_blocking({
        let (archive_path, original) = (archive_path.clone(), original.clone());
        move || {
            std::fs::create_dir_all(original.parent().expect("a game folder has a parent"))?;
            restore_archive(&archive_path, &original, &links, size)
        }
    })
    .await??;

    let mut transaction = state.pool.begin().await?;
    sqlx::query!(
        "UPDATE game_sources SET is_installed = 1 WHERE game_id = ? AND install_path = ?",
        game_id,
        row.original_path
    )
    .execute(&mut *transaction)
    .await?;
    sqlx::query!("DELETE FROM game_archives WHERE game_id = ?", game_id)
        .execute(&mut *transaction)
        .await?;
    transaction.commit().await?;
    if let Err(error) = tokio::fs::remove_file(&archive_path).await {
        tracing::warn!(%error, "a restored archive could not be removed");
    }
    tracing::info!(game_id, "restored an archived game");
    let _ = app.emit(crate::import::LIBRARY_CHANGED_EVENT, ());
    Ok(())
}

/// Deletes an archive for good.
pub async fn delete_archive(app: &AppHandle, game_id: &str) -> CommandResult<()> {
    let state = app.state::<AppState>();
    let archive = archive_of(&state, game_id)
        .await?
        .ok_or_else(|| CommandError::not_found("archive"))?;
    match tokio::fs::remove_file(&archive.archive_path).await {
        Ok(()) => {}
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => {}
        Err(error) => return Err(error.into()),
    }
    sqlx::query!("DELETE FROM game_archives WHERE game_id = ?", game_id)
        .execute(&state.pool)
        .await?;
    let _ = app.emit(crate::import::LIBRARY_CHANGED_EVENT, ());
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn game_folder(root: &Path) -> PathBuf {
        let game = root.join("Library/pc/native/Game");
        std::fs::create_dir_all(game.join(".patina")).unwrap();
        std::fs::create_dir_all(game.join("bin")).unwrap();
        std::fs::create_dir_all(game.join("empty")).unwrap();
        std::fs::write(game.join("bin/game"), b"run me").unwrap();
        std::fs::write(game.join("data.pak"), vec![7_u8; 100_000]).unwrap();
        let checksum = blake3::hash(b"run me").to_hex().to_string();
        let manifest = serde_json::json!({
            "schema_version": patina_core::manifest::CURRENT_SCHEMA_VERSION,
            "id": "game", "title": "Game", "platform": "pc", "format": "native",
            "launch": { "executable": "bin/game" },
            "checksums": { "bin/game": format!("blake3:{checksum}") }
        });
        std::fs::write(game.join(".patina/game.json"), manifest.to_string()).unwrap();
        game
    }

    #[test]
    fn an_archived_game_comes_back_the_same() {
        let root = tempfile::tempdir().unwrap();
        let game = game_folder(root.path());
        #[cfg(unix)]
        std::os::unix::fs::symlink("bin/game", game.join("start")).unwrap();
        let archive = root.path().join("game.tar.gz");

        let (contents, links) = write_archive(&game, &archive).unwrap();
        assert_eq!(contents.files, 3, "the binary, the data and the manifest");
        assert!(contents.bytes > 100_006);
        assert_eq!(read_contents(&archive).unwrap(), contents);
        #[cfg(unix)]
        assert_eq!(links, [("start".to_owned(), "bin/game".to_owned())]);

        std::fs::remove_dir_all(&game).unwrap();
        restore_archive(&archive, &game, &links, contents.bytes).unwrap();
        assert_eq!(std::fs::read(game.join("bin/game")).unwrap(), b"run me");
        assert!(game.join("empty").is_dir());
        #[cfg(unix)]
        assert_eq!(std::fs::read(game.join("start")).unwrap(), b"run me");
        assert!(
            !root
                .path()
                .join("Library/pc/native/Game.patina-partial")
                .exists()
        );
    }

    #[test]
    fn a_restore_that_fails_its_checksums_leaves_nothing() {
        let root = tempfile::tempdir().unwrap();
        let game = game_folder(root.path());
        std::fs::write(game.join("bin/game"), b"changed after install").unwrap();
        let archive = root.path().join("game.tar.gz");
        let (contents, links) = write_archive(&game, &archive).unwrap();
        std::fs::remove_dir_all(&game).unwrap();

        assert!(restore_archive(&archive, &game, &links, contents.bytes).is_err());
        assert!(!game.exists());
        assert!(
            !root
                .path()
                .join("Library/pc/native/Game.patina-partial")
                .exists()
        );
    }

    #[test]
    fn links_out_of_the_game_are_never_made() {
        let root = tempfile::tempdir().unwrap();
        assert!(crate::storage::make_link(root.path(), "a/link", "../../outside").is_err());
        assert!(crate::storage::make_link(root.path(), "../link", "x").is_err());
        assert!(crate::storage::make_link(root.path(), "link", "/etc/passwd").is_err());
    }
}
