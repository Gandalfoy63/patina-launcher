//! Hot and cold drives (section 8.16): moves an installed game between
//! library folders, keeping its place in the layout, and suggests moving
//! games played lately to a solid-state drive and games left alone for
//! months to a hard drive.
//!
//! Only games Patina laid out itself move: a folder with a `.patina`
//! manifest inside a library folder. Store apps move their own games.

use std::io::ErrorKind;
use std::path::{Path, PathBuf};

use serde::Serialize;
use tauri::{AppHandle, Emitter, Manager};
use ts_rs::TS;

use crate::db::now_seconds;
use crate::error::{CommandError, CommandResult, ErrorCode};
use crate::state::AppState;
use crate::storage::{DiskInfo, disk_of};

/// Played within this long: worth a fast drive.
const HOT_SECONDS: i64 = 14 * 24 * 60 * 60;
/// Not played for this long: fine on a slow drive.
const COLD_SECONDS: i64 = 90 * 24 * 60 * 60;
/// Room left on the target drive after a move.
const FREE_SPACE_MARGIN: u64 = 512 * 1024 * 1024;
const MAX_SUGGESTIONS: usize = 20;
const PARTIAL_SUFFIX: &str = ".patina-moving";

/// A game Patina can move: its source row, folder and library folder.
#[derive(Debug, Clone)]
pub struct MovableGame {
    pub source_id: i64,
    pub game_dir: PathBuf,
    pub library_root: PathBuf,
}

/// The library folder holding `path`, the deepest one if they nest.
pub fn library_root_of<'a>(roots: &'a [PathBuf], path: &Path) -> Option<&'a PathBuf> {
    roots
        .iter()
        .filter(|root| path.starts_with(root) && path != root.as_path())
        .max_by_key(|root| root.as_os_str().len())
}

async fn library_roots(state: &AppState) -> CommandResult<Vec<(i64, PathBuf)>> {
    Ok(
        sqlx::query!("SELECT id, path FROM library_folders ORDER BY id")
            .fetch_all(&state.pool)
            .await?
            .into_iter()
            .map(|row| (row.id, PathBuf::from(row.path)))
            .collect(),
    )
}

/// The installed copy of `game_id` that Patina laid out, when there is one.
pub async fn movable_game(state: &AppState, game_id: &str) -> CommandResult<Option<MovableGame>> {
    let roots: Vec<PathBuf> = library_roots(state)
        .await?
        .into_iter()
        .map(|(_, path)| path)
        .collect();
    let sources = sqlx::query!(
        r#"SELECT id, install_path AS "install_path!" FROM game_sources
           WHERE game_id = ? AND store IN ('manual', 'depot') AND is_installed = 1
             AND install_path IS NOT NULL"#,
        game_id
    )
    .fetch_all(&state.pool)
    .await?;
    for source in sources {
        let game_dir = PathBuf::from(source.install_path);
        let Some(root) = library_root_of(&roots, &game_dir) else {
            continue;
        };
        let has_manifest = game_dir
            .join(patina_core::manifest::MANIFEST_DIR)
            .join(patina_core::manifest::MANIFEST_FILE)
            .is_file();
        if has_manifest {
            return Ok(Some(MovableGame {
                source_id: source.id,
                game_dir,
                library_root: root.clone(),
            }));
        }
    }
    Ok(None)
}

/// `path` with its `from` prefix swapped for `to`; other paths unchanged.
pub fn moved_path(path: &str, from: &Path, to: &Path) -> String {
    match Path::new(path).strip_prefix(from) {
        Ok(rest) if rest.as_os_str().is_empty() => to.display().to_string(),
        Ok(rest) => to.join(rest).display().to_string(),
        Err(_) => path.to_owned(),
    }
}

/// Moves the folder: a rename on the same drive, otherwise a verified copy
/// to a partial folder that becomes the game only once it checks out, then
/// the original is removed. Blocking.
fn move_folder(from: &Path, to: &Path) -> CommandResult<()> {
    if let Some(parent) = to.parent() {
        std::fs::create_dir_all(parent)?;
    }
    match std::fs::rename(from, to) {
        Ok(()) => return Ok(()),
        Err(error) if error.kind() == ErrorKind::CrossesDevices => {}
        Err(error) => return Err(error.into()),
    }
    let mut partial = to.as_os_str().to_owned();
    partial.push(PARTIAL_SUFFIX);
    let partial = PathBuf::from(partial);
    if partial.exists() {
        std::fs::remove_dir_all(&partial)?;
    }
    if let Err(error) = crate::storage::copy_verified(from, &partial) {
        let _ = std::fs::remove_dir_all(&partial);
        return Err(error);
    }
    std::fs::rename(&partial, to)?;
    std::fs::remove_dir_all(from)?;
    Ok(())
}

async fn rewrite_paths(
    state: &AppState,
    game_id: &str,
    from: &Path,
    to: &Path,
) -> CommandResult<()> {
    let mut transaction = state.pool.begin().await?;
    let sources = sqlx::query!(
        "SELECT id, install_path, launch_target, launch_working_directory FROM game_sources WHERE game_id = ?",
        game_id
    )
    .fetch_all(&mut *transaction)
    .await?;
    let swap = |path: Option<String>| path.map(|path| moved_path(&path, from, to));
    for source in sources {
        let (install, target, working) = (
            swap(source.install_path),
            swap(source.launch_target),
            swap(source.launch_working_directory),
        );
        sqlx::query!(
            "UPDATE game_sources SET install_path = ?, launch_target = ?, launch_working_directory = ? WHERE id = ?",
            install,
            target,
            working,
            source.id
        )
        .execute(&mut *transaction)
        .await?;
    }
    let art = sqlx::query!(
        "SELECT cover_path, hero_path, logo_path, header_path, icon_path FROM games WHERE id = ?",
        game_id
    )
    .fetch_one(&mut *transaction)
    .await?;
    let (cover, hero, logo, header, icon) = (
        swap(art.cover_path),
        swap(art.hero_path),
        swap(art.logo_path),
        swap(art.header_path),
        swap(art.icon_path),
    );
    sqlx::query!(
        "UPDATE games SET cover_path = ?, hero_path = ?, logo_path = ?, header_path = ?, icon_path = ? WHERE id = ?",
        cover,
        hero,
        logo,
        header,
        icon,
        game_id
    )
    .execute(&mut *transaction)
    .await?;
    // The larger pictures lie beside the first ones (sharp_art.rs).
    let sharp = sqlx::query!(
        "SELECT sharp_cover_path, sharp_hero_path, sharp_logo_path, sharp_icon_path FROM games WHERE id = ?",
        game_id
    )
    .fetch_one(&mut *transaction)
    .await?;
    let (cover, hero, logo, icon) = (
        swap(sharp.sharp_cover_path),
        swap(sharp.sharp_hero_path),
        swap(sharp.sharp_logo_path),
        swap(sharp.sharp_icon_path),
    );
    sqlx::query!(
        "UPDATE games SET sharp_cover_path = ?, sharp_hero_path = ?, sharp_logo_path = ?, sharp_icon_path = ? WHERE id = ?",
        cover,
        hero,
        logo,
        icon,
        game_id
    )
    .execute(&mut *transaction)
    .await?;
    transaction.commit().await?;
    Ok(())
}

/// Moves `game_id` to library folder `library_folder_id`, same layout below.
pub async fn move_game(
    app: &AppHandle,
    game_id: &str,
    library_folder_id: i64,
) -> CommandResult<()> {
    let state = app.state::<AppState>();
    let is_running = state
        .running
        .lock()
        .expect("running lock is never poisoned")
        .contains_key(game_id);
    if is_running {
        return Err(CommandError::new(
            ErrorCode::InvalidInput,
            "quit the game before moving it",
        ));
    }
    let game = movable_game(&state, game_id).await?.ok_or_else(|| {
        CommandError::new(ErrorCode::InvalidInput, "Patina cannot move this game")
    })?;
    let target_root = library_roots(&state)
        .await?
        .into_iter()
        .find(|(id, _)| *id == library_folder_id)
        .map(|(_, path)| path)
        .ok_or_else(|| CommandError::not_found("library folder"))?;
    if target_root == game.library_root {
        return Err(CommandError::new(
            ErrorCode::InvalidInput,
            "the game is already in that folder",
        ));
    }
    let relative = game
        .game_dir
        .strip_prefix(&game.library_root)
        .expect("the game is inside its library folder")
        .to_path_buf();
    let destination = target_root.join(relative);
    if destination.exists() {
        return Err(CommandError::new(
            ErrorCode::InvalidInput,
            "a game folder with that name is already there",
        ));
    }

    let (from, to) = (game.game_dir.clone(), destination.clone());
    let free_after_queue = crate::storage::free_after_queue(&state, &target_root).await?;
    let size = tokio::task::spawn_blocking({
        let from = from.clone();
        move || crate::storage::folder_size(&from)
    })
    .await?;
    let needed = i64::try_from(size.saturating_add(FREE_SPACE_MARGIN)).unwrap_or(i64::MAX);
    let same_disk = tokio::task::spawn_blocking({
        let (from, root) = (from.clone(), target_root.clone());
        move || {
            let disks = crate::storage::disks();
            disk_of(&disks, &from).is_some() && disk_of(&disks, &from) == disk_of(&disks, &root)
        }
    })
    .await?;
    if !same_disk && free_after_queue.is_some_and(|free| free < needed) {
        return Err(CommandError::new(
            ErrorCode::DiskFull,
            "not enough free space",
        ));
    }

    tokio::task::spawn_blocking(move || move_folder(&from, &to)).await??;
    rewrite_paths(&state, game_id, &game.game_dir, &destination).await?;
    tracing::info!(game_id, "moved a game to another library folder");
    let _ = app.emit(crate::import::LIBRARY_CHANGED_EVENT, ());
    Ok(())
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, TS)]
#[serde(rename_all = "snake_case")]
#[ts(export)]
pub enum MoveReason {
    /// Played lately, on a hard drive.
    PlayedLately,
    /// Not played for months, on a solid-state drive.
    NotPlayedLately,
}

#[derive(Debug, Clone, Serialize, TS)]
#[ts(export)]
pub struct MoveSuggestion {
    pub game_id: String,
    pub title: String,
    pub reason: MoveReason,
    #[ts(type = "number")]
    pub library_folder_id: i64,
    pub library_folder: String,
    #[ts(type = "number")]
    pub size_bytes: i64,
    #[ts(type = "number | null")]
    pub last_played_at: Option<i64>,
}

/// One movable game, as the suggestion rules see it.
#[derive(Debug, Clone)]
pub struct Candidate {
    pub game_id: String,
    pub title: String,
    pub game_dir: PathBuf,
    pub size_bytes: u64,
    /// The last session, or when it was added when never played.
    pub last_active_at: i64,
    pub last_played_at: Option<i64>,
}

/// Which games would be better on another drive, and which library folder
/// to send each to: the one on the other kind of drive with the most room
/// once the earlier suggestions are counted.
pub fn suggest(
    candidates: &[Candidate],
    folders: &[(i64, PathBuf)],
    disks: &[DiskInfo],
    now: i64,
) -> Vec<MoveSuggestion> {
    let mut room: Vec<(i64, &PathBuf, Option<bool>, i64)> = folders
        .iter()
        .filter_map(|(id, path)| {
            let disk = disk_of(disks, path)?;
            let free = i64::try_from(disk.free_bytes).unwrap_or(i64::MAX);
            Some((*id, path, disk.is_solid_state, free))
        })
        .collect();
    let mut suggestions = Vec::new();
    for candidate in candidates {
        let Some(current) = disk_of(disks, &candidate.game_dir) else {
            continue;
        };
        let idle = now - candidate.last_active_at;
        let (reason, wants_solid_state) = match current.is_solid_state {
            Some(false) if idle <= HOT_SECONDS => (MoveReason::PlayedLately, true),
            Some(true) if idle >= COLD_SECONDS => (MoveReason::NotPlayedLately, false),
            _ => continue,
        };
        let size = i64::try_from(candidate.size_bytes).unwrap_or(i64::MAX);
        let margin = i64::try_from(FREE_SPACE_MARGIN).unwrap_or(i64::MAX);
        let best = room
            .iter_mut()
            .filter(|(_, _, is_solid_state, free)| {
                *is_solid_state == Some(wants_solid_state) && *free >= size + margin
            })
            .max_by_key(|(_, _, _, free)| *free);
        let Some((folder_id, folder, _, free)) = best else {
            continue;
        };
        *free -= size;
        suggestions.push(MoveSuggestion {
            game_id: candidate.game_id.clone(),
            title: candidate.title.clone(),
            reason,
            library_folder_id: *folder_id,
            library_folder: folder.display().to_string(),
            size_bytes: size,
            last_played_at: candidate.last_played_at,
        });
        if suggestions.len() == MAX_SUGGESTIONS {
            break;
        }
    }
    suggestions
}

/// Suggestions for the current profile's play history.
pub async fn suggestions(state: &AppState) -> CommandResult<Vec<MoveSuggestion>> {
    let folders = library_roots(state).await?;
    let roots: Vec<PathBuf> = folders.iter().map(|(_, path)| path.clone()).collect();
    let profile_id = state.profile_id();
    let rows = sqlx::query!(
        r#"SELECT g.id AS "game_id!", g.title, g.added_at, s.install_path AS "install_path!",
                  (SELECT max(p.ended_at) FROM play_sessions p WHERE p.game_id = g.id AND p.profile_id = ?) AS "last_played: i64"
           FROM game_sources s JOIN games g ON g.id = s.game_id
           WHERE s.store IN ('manual', 'depot') AND s.is_installed = 1 AND s.install_path IS NOT NULL
           ORDER BY g.sort_title"#,
        profile_id
    )
    .fetch_all(&state.pool)
    .await?;
    let now = now_seconds();
    tokio::task::spawn_blocking(move || {
        let disks = crate::storage::disks();
        let candidates: Vec<Candidate> = rows
            .into_iter()
            .filter_map(|row| {
                let game_dir = PathBuf::from(row.install_path);
                library_root_of(&roots, &game_dir)?;
                let has_manifest = game_dir
                    .join(patina_core::manifest::MANIFEST_DIR)
                    .join(patina_core::manifest::MANIFEST_FILE)
                    .is_file();
                if !has_manifest {
                    return None;
                }
                let last_active_at = row.last_played.unwrap_or(row.added_at);
                let idle = now - last_active_at;
                // Only games a rule could pick are measured.
                if idle > HOT_SECONDS && idle < COLD_SECONDS {
                    return None;
                }
                Some(Candidate {
                    size_bytes: crate::storage::folder_size(&game_dir),
                    game_id: row.game_id,
                    title: row.title,
                    game_dir,
                    last_active_at,
                    last_played_at: row.last_played,
                })
            })
            .collect();
        suggest(&candidates, &folders, &disks, now)
    })
    .await
    .map_err(CommandError::from)
}

#[cfg(test)]
mod tests {
    use super::*;

    const DAY: i64 = 24 * 60 * 60;
    const GIB: u64 = 1024 * 1024 * 1024;

    fn disk(mount: &str, free: u64, is_solid_state: Option<bool>) -> DiskInfo {
        DiskInfo {
            mount_point: PathBuf::from(mount),
            free_bytes: free,
            is_solid_state,
        }
    }

    fn candidate(id: &str, dir: &str, size: u64, idle_days: i64, now: i64) -> Candidate {
        Candidate {
            game_id: id.to_owned(),
            title: id.to_owned(),
            game_dir: PathBuf::from(dir),
            size_bytes: size,
            last_active_at: now - idle_days * DAY,
            last_played_at: Some(now - idle_days * DAY),
        }
    }

    #[test]
    fn hot_games_go_to_the_fast_drive_and_cold_ones_to_the_slow_one() {
        let now = 1_000 * DAY;
        let disks = [
            disk("/", 60 * GIB, Some(true)),
            disk("/mnt/hdd", 2000 * GIB, Some(false)),
        ];
        let folders = [
            (1, PathBuf::from("/home/me/Games")),
            (2, PathBuf::from("/mnt/hdd/Games")),
        ];
        let candidates = [
            candidate("hot", "/mnt/hdd/Games/pc/native/Hot", 40 * GIB, 2, now),
            candidate("too-big", "/mnt/hdd/Games/pc/native/Big", 30 * GIB, 1, now),
            candidate("cold", "/home/me/Games/pc/native/Cold", 10 * GIB, 200, now),
            candidate(
                "recent",
                "/home/me/Games/pc/native/Recent",
                10 * GIB,
                3,
                now,
            ),
            candidate("middle", "/mnt/hdd/Games/pc/native/Middle", GIB, 40, now),
        ];
        let suggestions = suggest(&candidates, &folders, &disks, now);
        let picked: Vec<(&str, i64, MoveReason)> = suggestions
            .iter()
            .map(|item| (item.game_id.as_str(), item.library_folder_id, item.reason))
            .collect();
        assert_eq!(
            picked,
            [
                ("hot", 1, MoveReason::PlayedLately),
                ("cold", 2, MoveReason::NotPlayedLately),
            ],
            "the second hot game no longer fits once the first is counted"
        );
    }

    #[test]
    fn drives_of_unknown_kind_get_no_suggestions() {
        let now = 1_000 * DAY;
        let disks = [disk("/", 500 * GIB, None), disk("/mnt/b", 500 * GIB, None)];
        let folders = [(1, PathBuf::from("/g")), (2, PathBuf::from("/mnt/b/g"))];
        let candidates = [candidate("a", "/g/pc/native/A", GIB, 1, now)];
        assert!(suggest(&candidates, &folders, &disks, now).is_empty());
    }

    #[test]
    fn paths_move_only_when_inside_the_game_folder() {
        let from = Path::new("/a/Games/pc/native/Celeste");
        let to = Path::new("/b/Games/pc/native/Celeste");
        assert_eq!(
            moved_path("/a/Games/pc/native/Celeste/bin/celeste", from, to),
            Path::new("/b/Games/pc/native/Celeste/bin/celeste")
                .display()
                .to_string()
        );
        assert_eq!(
            moved_path("/a/Games/pc/native/Celeste", from, to),
            to.display().to_string()
        );
        assert_eq!(
            moved_path("/a/Games/pc/native/Celeste 2/x", from, to),
            "/a/Games/pc/native/Celeste 2/x"
        );
        assert_eq!(moved_path("/cache/cover.png", from, to), "/cache/cover.png");
    }

    #[test]
    fn a_move_across_folders_keeps_every_file() {
        let root = tempfile::tempdir().unwrap();
        let from = root.path().join("a/pc/native/Game");
        std::fs::create_dir_all(from.join(".patina")).unwrap();
        std::fs::create_dir_all(from.join("bin")).unwrap();
        std::fs::write(from.join("bin/game"), b"run me").unwrap();
        let checksum = blake3::hash(b"run me").to_hex().to_string();
        let manifest = serde_json::json!({
            "schema_version": patina_core::manifest::CURRENT_SCHEMA_VERSION,
            "id": "game", "title": "Game", "platform": "pc", "format": "native",
            "launch": { "executable": "bin/game" },
            "checksums": { "bin/game": format!("blake3:{checksum}") }
        });
        std::fs::write(from.join(".patina/game.json"), manifest.to_string()).unwrap();

        let copy = root.path().join("copy");
        crate::storage::copy_verified(&from, &copy).unwrap();
        assert_eq!(std::fs::read(copy.join("bin/game")).unwrap(), b"run me");

        std::fs::write(copy.join("bin/game"), b"changed").unwrap();
        assert!(crate::storage::verify_checksums(&copy).is_err());

        let to = root.path().join("b/pc/native/Game");
        move_folder(&from, &to).unwrap();
        assert!(!from.exists());
        assert!(crate::storage::verify_checksums(&to).is_ok());
    }
}
