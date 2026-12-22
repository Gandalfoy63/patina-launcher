//! Soundtrack player (section 8.16): finds a game's soundtrack on this PC,
//! in a soundtrack folder inside its install, or among Steam's soundtrack
//! downloads (`steamapps/music`) next to it, and lets the webview play
//! those files and nothing else. A Depot game with no soundtrack here
//! streams the one in its Depot folder through `patina-track`, which serves
//! only the tracks Patina listed.

use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::{LazyLock, Mutex};

use patina_core::ports::normalized_title;
use patina_core::soundtrack::{self, MAX_TRACKS, is_soundtrack_name};
use serde::Serialize;
use tauri::http::{Request, Response, StatusCode, header};
use tauri::{AppHandle, Manager};
use ts_rs::TS;

use crate::error::{CommandError, CommandResult, ErrorCode};
use crate::state::AppState;

/// How deep inside an install to look for a soundtrack folder.
const MAX_FOLDER_DEPTH: usize = 3;

#[derive(Debug, Clone, Serialize, TS)]
#[ts(export)]
pub struct Track {
    pub title: String,
    /// A file on this PC, played through the asset protocol.
    pub path: Option<String>,
    /// A Depot track, played as `patina-track://localhost/<stream_id>`.
    pub stream_id: Option<String>,
}

/// The URI scheme of Depot tracks.
pub const TRACK_SCHEME: &str = "patina-track";
/// The most a single answer to the player carries; it asks again for more.
const STREAM_CHUNK_BYTES: u64 = 4 * 1024 * 1024;
/// Listed streams kept; older ones go when the list grows past it.
const MAX_STREAMS: usize = 2 * soundtrack::MAX_TRACKS;
const DEPOT_STORE: &str = "depot";

/// A Depot track the player may ask for.
#[derive(Debug, Clone)]
struct Stream {
    profile_id: String,
    depot_game_id: String,
    build_id: String,
    path: String,
    size_bytes: u64,
}

static STREAMS: LazyLock<Mutex<HashMap<String, Stream>>> =
    LazyLock::new(|| Mutex::new(HashMap::new()));

/// The bytes of a `Range` header the player asked for, at most one chunk,
/// or `None` when it starts past the end. `bytes=a-`, `bytes=a-b`.
fn range_to_send(range: Option<&str>, size: u64) -> Option<(u64, u64)> {
    let (start, asked_end) = range
        .and_then(|range| range.strip_prefix("bytes="))
        .and_then(|range| range.split_once('-'))
        .map_or((Some(0), None), |(start, end)| {
            (
                start.trim().parse::<u64>().ok(),
                end.trim().parse::<u64>().ok(),
            )
        });
    let start = start?;
    if start >= size {
        return None;
    }
    let chunk_end = start.saturating_add(STREAM_CHUNK_BYTES - 1);
    let end = asked_end.unwrap_or(u64::MAX).min(chunk_end).min(size - 1);
    (end >= start).then_some((start, end))
}

fn plain(status: StatusCode) -> Response<Vec<u8>> {
    let mut response = Response::new(Vec::new());
    *response.status_mut() = status;
    response
}

/// Answers the player's request for a listed Depot track.
pub async fn stream(app: &AppHandle, request: Request<Vec<u8>>) -> Response<Vec<u8>> {
    let stream_id = request.uri().path().trim_start_matches('/');
    let Some(stream) = STREAMS
        .lock()
        .expect("streams lock is never poisoned")
        .get(stream_id)
        .cloned()
    else {
        return plain(StatusCode::NOT_FOUND);
    };
    let range = request
        .headers()
        .get(header::RANGE)
        .and_then(|value| value.to_str().ok());
    let Some((start, end)) = range_to_send(range, stream.size_bytes) else {
        let mut response = plain(StatusCode::RANGE_NOT_SATISFIABLE);
        if let Ok(value) = format!("bytes */{}", stream.size_bytes).parse() {
            response.headers_mut().insert(header::CONTENT_RANGE, value);
        }
        return response;
    };
    let state = app.state::<AppState>();
    let bytes = async {
        let client = crate::depot::client_for(&state.pool, &stream.profile_id).await?;
        let response = client
            .file_range(
                &stream.depot_game_id,
                Some(&stream.build_id),
                &stream.path,
                start,
                end - start + 1,
            )
            .await?;
        Ok::<_, CommandError>(response.bytes().await?)
    }
    .await;
    let bytes = match bytes {
        Ok(bytes) => bytes,
        Err(error) => {
            tracing::warn!(?error, "could not stream a Depot track");
            return plain(StatusCode::BAD_GATEWAY);
        }
    };
    let end = start + bytes.len().saturating_sub(1) as u64;
    let content_type = stream
        .path
        .rsplit_once('.')
        .and_then(|(_, extension)| soundtrack::content_type(extension))
        .unwrap_or("application/octet-stream");
    Response::builder()
        .status(StatusCode::PARTIAL_CONTENT)
        .header(header::CONTENT_TYPE, content_type)
        .header(header::ACCEPT_RANGES, "bytes")
        .header(
            header::CONTENT_RANGE,
            format!("bytes {start}-{end}/{}", stream.size_bytes),
        )
        .header(header::CACHE_CONTROL, "no-store")
        .body(bytes.to_vec())
        .unwrap_or_else(|_| plain(StatusCode::INTERNAL_SERVER_ERROR))
}

/// The game's Depot soundtrack, each track registered for the player.
/// Empty when the game is not from the Depot or its folder has none.
async fn from_depot(state: &AppState, game_id: &str) -> CommandResult<Vec<Track>> {
    let depot_game_id = sqlx::query_scalar!(
        "SELECT external_id FROM game_sources WHERE game_id = ? AND store = ? LIMIT 1",
        game_id,
        DEPOT_STORE
    )
    .fetch_optional(&state.pool)
    .await?;
    let Some(depot_game_id) = depot_game_id else {
        return Ok(Vec::new());
    };
    let profile_id = state.profile_id();
    let soundtrack = crate::depot::client_for(&state.pool, &profile_id)
        .await?
        .soundtrack(&depot_game_id)
        .await?;
    let mut streams = STREAMS.lock().expect("streams lock is never poisoned");
    if streams.len() + soundtrack.tracks.len() > MAX_STREAMS {
        streams.clear();
    }
    Ok(soundtrack
        .tracks
        .into_iter()
        .take(soundtrack::MAX_TRACKS)
        .map(|track| {
            let stream_id = uuid::Uuid::new_v4().to_string();
            streams.insert(
                stream_id.clone(),
                Stream {
                    profile_id: profile_id.clone(),
                    depot_game_id: depot_game_id.clone(),
                    build_id: soundtrack.build_id.clone(),
                    path: track.path,
                    size_bytes: u64::try_from(track.size_bytes).unwrap_or(0),
                },
            );
            Track {
                title: track.title,
                path: None,
                stream_id: Some(stream_id),
            }
        })
        .collect())
}

/// A track's name from its file name: `03 - Resurrections.flac` is
/// `Resurrections`.
pub fn track_title(path: &Path) -> String {
    let stem = path
        .file_stem()
        .map(|stem| stem.to_string_lossy().into_owned())
        .unwrap_or_default();
    soundtrack::track_title(&stem)
}

fn is_audio(path: &Path) -> bool {
    path.extension()
        .and_then(|extension| extension.to_str())
        .is_some_and(soundtrack::is_audio_extension)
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
        return match from_depot(&state, game_id).await {
            Ok(tracks) => Ok(tracks),
            Err(error) if error.code == ErrorCode::NotFound => Ok(Vec::new()),
            Err(error) => Err(error),
        };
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
            path: Some(path.display().to_string()),
            stream_id: None,
        })
        .collect())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_player_gets_at_most_one_chunk_of_what_it_asked() {
        let chunk = STREAM_CHUNK_BYTES;
        assert_eq!(range_to_send(None, 100), Some((0, 99)));
        assert_eq!(
            range_to_send(Some("bytes=0-"), 10 * chunk),
            Some((0, chunk - 1))
        );
        assert_eq!(range_to_send(Some("bytes=10-19"), 100), Some((10, 19)));
        assert_eq!(range_to_send(Some("bytes=90-500"), 100), Some((90, 99)));
        assert_eq!(range_to_send(Some("bytes=100-"), 100), None);
        assert_eq!(
            range_to_send(Some("bytes=-20"), 100),
            None,
            "suffix ranges are not sent"
        );
        assert_eq!(range_to_send(Some("bytes=30-10"), 100), None);
        assert_eq!(range_to_send(None, 0), None);
    }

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
