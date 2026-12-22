//! Soundtrack player (section 8.16): finds a game's soundtrack on this PC,
//! in a soundtrack folder inside its install, or among Steam's soundtrack
//! downloads (`steamapps/music`) next to it, and lets the webview play
//! those files and nothing else.

use std::path::{Path, PathBuf};

use patina_core::ports::normalized_title;
use serde::Serialize;
use tauri::{AppHandle, Manager};
use ts_rs::TS;

use crate::error::CommandResult;
use crate::state::AppState;

const AUDIO_EXTENSIONS: &[&str] = &["mp3", "flac", "ogg", "opus", "m4a", "wav"];
/// Folder names, lowercase, that hold a soundtrack inside a game.
const SOUNDTRACK_FOLDERS: &[&str] = &["soundtrack", "ost", "original soundtrack", "music"];
/// How deep inside an install to look for a soundtrack folder.
const MAX_FOLDER_DEPTH: usize = 3;
const MAX_TRACKS: usize = 500;

#[derive(Debug, Clone, Serialize, TS)]
#[ts(export)]
pub struct Track {
    pub path: String,
    pub title: String,
}

/// A track's name from its file name: `03 - Resurrections.flac` is
/// `Resurrections`.
pub fn track_title(path: &Path) -> String {
    let stem = path
        .file_stem()
        .map(|stem| stem.to_string_lossy().into_owned())
        .unwrap_or_default();
    let trimmed = stem
        .trim_start_matches(|character: char| character.is_ascii_digit())
        .trim_start_matches([' ', '-', '.', '_']);
    if trimmed.is_empty() {
        stem
    } else {
        trimmed.to_owned()
    }
}

fn is_audio(path: &Path) -> bool {
    path.extension()
        .and_then(|extension| extension.to_str())
        .is_some_and(|extension| {
            AUDIO_EXTENSIONS.contains(&extension.to_ascii_lowercase().as_str())
        })
}

fn is_soundtrack_name(name: &str) -> bool {
    let name = name.to_lowercase();
    SOUNDTRACK_FOLDERS.contains(&name.as_str())
        || name.ends_with(" soundtrack")
        || name.ends_with(" ost")
}

/// Soundtrack folders inside an install, shallow ones first. Blocking.
pub fn folders_in_install(install: &Path) -> Vec<PathBuf> {
    walkdir::WalkDir::new(install)
        .min_depth(1)
        .max_depth(MAX_FOLDER_DEPTH)
        .follow_links(false)
        .into_iter()
        .filter_map(Result::ok)
        .filter(|entry| entry.file_type().is_dir())
        .filter(|entry| is_soundtrack_name(&entry.file_name().to_string_lossy()))
        .map(walkdir::DirEntry::into_path)
        .collect()
}

/// Steam soundtracks live in `steamapps/music/<name>`, named after the
/// game: `<library>/steamapps/common/<game>` looks there. Blocking.
pub fn steam_music_folders(install: &Path, title: &str) -> Vec<PathBuf> {
    let Some(steamapps) = install
        .parent()
        .filter(|common| common.file_name().is_some_and(|name| name == "common"))
        .and_then(Path::parent)
    else {
        return Vec::new();
    };
    let wanted = normalized_title(title);
    if wanted.is_empty() {
        return Vec::new();
    }
    let Ok(entries) = std::fs::read_dir(steamapps.join("music")) else {
        return Vec::new();
    };
    entries
        .filter_map(Result::ok)
        .filter(|entry| entry.file_type().is_ok_and(|kind| kind.is_dir()))
        .filter(|entry| normalized_title(&entry.file_name().to_string_lossy()).starts_with(&wanted))
        .map(|entry| entry.path())
        .collect()
}

/// Audio files below `folder`, sorted by path so track numbers keep order. Blocking.
pub fn tracks_in(folder: &Path) -> Vec<PathBuf> {
    let mut tracks: Vec<PathBuf> = walkdir::WalkDir::new(folder)
        .follow_links(false)
        .into_iter()
        .filter_map(Result::ok)
        .filter(|entry| entry.file_type().is_file() && is_audio(entry.path()))
        .map(walkdir::DirEntry::into_path)
        .take(MAX_TRACKS)
        .collect();
    tracks.sort();
    tracks
}

/// The first soundtrack found for `game_id`; empty when there is none.
pub async fn for_game(app: &AppHandle, game_id: &str) -> CommandResult<Vec<Track>> {
    let state = app.state::<AppState>();
    let title = sqlx::query_scalar!("SELECT title FROM games WHERE id = ?", game_id)
        .fetch_optional(&state.pool)
        .await?
        .unwrap_or_default();
    let installs: Vec<PathBuf> = sqlx::query_scalar!(
        r#"SELECT install_path AS "install_path!" FROM game_sources
           WHERE game_id = ? AND is_installed = 1 AND install_path IS NOT NULL"#,
        game_id
    )
    .fetch_all(&state.pool)
    .await?
    .into_iter()
    .map(PathBuf::from)
    .collect();
    let found = tokio::task::spawn_blocking(move || {
        installs
            .iter()
            .filter(|install| install.is_dir())
            .flat_map(|install| {
                let mut folders = steam_music_folders(install, &title);
                folders.extend(folders_in_install(install));
                folders
            })
            .find_map(|folder| {
                let tracks = tracks_in(&folder);
                (!tracks.is_empty()).then_some((folder, tracks))
            })
    })
    .await?;
    let Some((folder, tracks)) = found else {
        return Ok(Vec::new());
    };
    // The webview may read this folder's files, and only these.
    if let Err(error) = app.asset_protocol_scope().allow_directory(&folder, true) {
        tracing::warn!(%error, "could not let the player read a soundtrack folder");
        return Ok(Vec::new());
    }
    Ok(tracks
        .into_iter()
        .map(|path| Track {
            title: track_title(&path),
            path: path.display().to_string(),
        })
        .collect())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn titles_lose_their_track_numbers() {
        assert_eq!(
            track_title(Path::new("03 - Resurrections.flac")),
            "Resurrections"
        );
        assert_eq!(track_title(Path::new("12.First Steps.mp3")), "First Steps");
        assert_eq!(track_title(Path::new("1999.ogg")), "1999");
    }

    #[test]
    fn finds_soundtracks_in_the_install_and_in_steam_music() {
        let root = tempfile::tempdir().unwrap();
        let install = root.path().join("steamapps/common/Celeste");
        std::fs::create_dir_all(install.join("Content/Music")).unwrap();
        std::fs::write(install.join("Content/Music/02 - b.ogg"), b"").unwrap();
        std::fs::write(install.join("Content/Music/01 - a.ogg"), b"").unwrap();
        std::fs::write(install.join("Content/Music/readme.txt"), b"").unwrap();
        let steam = root
            .path()
            .join("steamapps/music/Celeste Original Soundtrack");
        std::fs::create_dir_all(&steam).unwrap();
        std::fs::write(steam.join("01 Prologue.flac"), b"").unwrap();
        std::fs::create_dir_all(root.path().join("steamapps/music/Hades OST")).unwrap();

        assert_eq!(steam_music_folders(&install, "Celeste"), [steam]);
        let inside = folders_in_install(&install);
        assert_eq!(inside, [install.join("Content/Music")]);
        let names: Vec<String> = tracks_in(&inside[0])
            .iter()
            .map(|path| track_title(path))
            .collect();
        assert_eq!(names, ["a", "b"]);
        assert!(steam_music_folders(root.path(), "Celeste").is_empty());
    }
}
