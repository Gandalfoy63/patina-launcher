//! Moves (or copies) ROMs found in random folders into the library layout,
//! `<library>/<platform>/<format>/<game>/` (section 8.11).
//!
//! The UI shows the plan first; applying recomputes it here rather than
//! trusting paths from the UI, moves each game's files together, rolls a game
//! back if one of its files fails, and writes an undo log.

use std::collections::HashSet;
use std::io::ErrorKind;
use std::path::{Path, PathBuf};

use patina_core::platform::Platform;
use patina_importers::rom_folder::{game_files, rom_external_id};
use serde::{Deserialize, Serialize};
use sqlx::SqlitePool;
use ts_rs::TS;

use crate::db::now_seconds;
use crate::error::{CommandError, CommandResult, ErrorCode};

const UNDO_FOLDER: &str = "reorganize";
const PARTIAL_SUFFIX: &str = ".patina-partial";
/// Characters Windows refuses in file names, replaced so a plan works on both systems.
const UNSAFE_NAME_CHARACTERS: &[char] = &['<', '>', ':', '"', '/', '\\', '|', '?', '*'];

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq, TS)]
#[ts(export)]
pub struct PlannedFile {
    pub from: String,
    pub to: String,
}

#[derive(Debug, Clone, Serialize, TS)]
#[ts(export)]
pub struct ReorganizeItem {
    #[ts(type = "number")]
    pub source_id: i64,
    pub title: String,
    pub platform: Platform,
    /// The library folder both paths are in.
    pub library_folder: String,
    pub from_folder: String,
    pub target_folder: String,
    pub files: Vec<PlannedFile>,
    #[ts(type = "number")]
    pub size_bytes: u64,
}

#[derive(Debug, Clone, Copy, Serialize, PartialEq, Eq, TS)]
#[serde(rename_all = "snake_case")]
#[ts(export)]
pub enum SkipReason {
    /// A playlist lists files outside the game's folder.
    OutsideReferences,
    /// A file already exists where one would go.
    TargetExists,
}

#[derive(Debug, Clone, Serialize, TS)]
#[ts(export)]
pub struct SkippedRom {
    pub title: String,
    pub path: String,
    pub reason: SkipReason,
}

#[derive(Debug, Clone, Default, Serialize, TS)]
#[ts(export)]
pub struct ReorganizePlan {
    pub items: Vec<ReorganizeItem>,
    pub skipped: Vec<SkippedRom>,
}

#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq, TS)]
#[serde(rename_all = "snake_case")]
#[ts(export)]
pub enum TransferMode {
    Move,
    Copy,
}

#[derive(Debug, Clone, Serialize, TS)]
#[ts(export)]
pub struct ReorganizeReport {
    pub done: u32,
    pub failed: u32,
}

#[derive(Debug, Clone, Serialize, TS)]
#[ts(export)]
pub struct UndoSummary {
    pub mode: TransferMode,
    pub game_count: u32,
    #[ts(type = "number")]
    pub created_at: i64,
}

/// What undoing one game needs: its files and the source row as it was.
#[derive(Debug, Clone, Serialize, Deserialize)]
struct UndoItem {
    source_id: i64,
    external_id: String,
    launch_target: String,
    install_path: Option<String>,
    files: Vec<PlannedFile>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
struct UndoLog {
    mode: TransferMode,
    created_at: i64,
    items: Vec<UndoItem>,
}

/// One ROM source as the plan sees it.
#[derive(Debug, Clone)]
pub struct RomSource {
    pub source_id: i64,
    pub title: String,
    pub platform: Platform,
    pub file_format: String,
    pub path: PathBuf,
}

async fn rom_sources(pool: &SqlitePool) -> CommandResult<Vec<RomSource>> {
    let rows = sqlx::query!(
        r#"SELECT s.id AS "id!", g.title, g.platform, s.file_format, s.launch_target AS "launch_target!"
           FROM game_sources s JOIN games g ON g.id = s.game_id
           WHERE s.store = 'manual' AND s.launch_kind = 'rom' AND s.is_installed = 1
             AND s.launch_target IS NOT NULL
           ORDER BY g.sort_title"#
    )
    .fetch_all(pool)
    .await?;
    Ok(rows
        .into_iter()
        .filter_map(|row| {
            let path = PathBuf::from(row.launch_target);
            let file_format = row
                .file_format
                .or_else(|| Some(path.extension()?.to_string_lossy().to_ascii_lowercase()))?;
            Some(RomSource {
                source_id: row.id,
                title: row.title,
                platform: Platform::from_folder(&row.platform)?,
                file_format,
                path,
            })
        })
        .collect())
}

async fn library_roots(pool: &SqlitePool) -> CommandResult<Vec<PathBuf>> {
    Ok(sqlx::query_scalar!("SELECT path FROM library_folders")
        .fetch_all(pool)
        .await?
        .into_iter()
        .map(PathBuf::from)
        .collect())
}

pub async fn plan(pool: &SqlitePool) -> CommandResult<ReorganizePlan> {
    let sources = rom_sources(pool).await?;
    let roots = library_roots(pool).await?;
    Ok(tokio::task::spawn_blocking(move || compute_plan(&sources, &roots)).await?)
}

/// A folder name for a game title, safe on Windows and Linux.
pub fn folder_name(title: &str) -> String {
    let replaced: String = title
        .chars()
        .map(|character| {
            if UNSAFE_NAME_CHARACTERS.contains(&character) || character.is_control() {
                ' '
            } else {
                character
            }
        })
        .collect();
    let trimmed = replaced.split_whitespace().collect::<Vec<_>>().join(" ");
    let trimmed = trimmed.trim_end_matches('.').trim();
    if trimmed.is_empty() {
        "Game".to_owned()
    } else {
        trimmed.to_owned()
    }
}

/// The library folder holding `path`: the deepest one, when folders nest.
fn root_of<'a>(path: &Path, roots: &'a [PathBuf]) -> Option<&'a PathBuf> {
    roots
        .iter()
        .filter(|root| path.starts_with(root))
        .max_by_key(|root| root.components().count())
}

/// Blocking: reads folders to find each game's files.
pub fn compute_plan(sources: &[RomSource], roots: &[PathBuf]) -> ReorganizePlan {
    let mut plan = ReorganizePlan::default();
    let mut claimed: HashSet<PathBuf> = HashSet::new();
    for source in sources {
        let Some(root) = root_of(&source.path, roots) else {
            continue;
        };
        let Some(folder) = source.path.parent() else {
            continue;
        };
        let target = root
            .join(source.platform.info().folder)
            .join(&source.file_format)
            .join(folder_name(&source.title));
        if folder == target {
            continue;
        }
        let skip = |reason| SkippedRom {
            title: source.title.clone(),
            path: source.path.display().to_string(),
            reason,
        };
        let found = game_files(&source.path);
        if found.has_outside_references {
            plan.skipped.push(skip(SkipReason::OutsideReferences));
            continue;
        }
        let moves: Vec<(PathBuf, PathBuf)> = found
            .files
            .iter()
            .filter_map(|file| Some((file.clone(), target.join(file.strip_prefix(folder).ok()?))))
            .collect();
        let is_blocked = moves
            .iter()
            .any(|(from, to)| to.exists() || claimed.contains(from) || claimed.contains(to));
        if is_blocked {
            plan.skipped.push(skip(SkipReason::TargetExists));
            continue;
        }
        for (from, to) in &moves {
            claimed.insert(from.clone());
            claimed.insert(to.clone());
        }
        let size_bytes = moves
            .iter()
            .filter_map(|(from, _)| from.metadata().ok())
            .map(|metadata| metadata.len())
            .sum();
        plan.items.push(ReorganizeItem {
            source_id: source.source_id,
            title: source.title.clone(),
            platform: source.platform,
            library_folder: root.display().to_string(),
            from_folder: folder.display().to_string(),
            target_folder: target.display().to_string(),
            files: moves
                .into_iter()
                .map(|(from, to)| PlannedFile {
                    from: from.display().to_string(),
                    to: to.display().to_string(),
                })
                .collect(),
            size_bytes,
        });
    }
    plan
}

/// Copies through a temporary name, then checks the size, so a crash never
/// leaves a half-written file under the real name.
fn copy_verified(from: &Path, to: &Path) -> std::io::Result<()> {
    let mut partial = to.as_os_str().to_owned();
    partial.push(PARTIAL_SUFFIX);
    let partial = PathBuf::from(partial);
    let result = (|| {
        let written = std::fs::copy(from, &partial)?;
        std::fs::File::open(&partial)?.sync_all()?;
        if written != std::fs::metadata(from)?.len() {
            return Err(std::io::Error::other("the copy is incomplete"));
        }
        std::fs::rename(&partial, to)
    })();
    if result.is_err() {
        let _ = std::fs::remove_file(&partial);
    }
    result
}

fn transfer(from: &Path, to: &Path, mode: TransferMode) -> std::io::Result<()> {
    if to.exists() {
        return Err(std::io::Error::from(ErrorKind::AlreadyExists));
    }
    if let Some(parent) = to.parent() {
        std::fs::create_dir_all(parent)?;
    }
    match mode {
        TransferMode::Copy => copy_verified(from, to),
        TransferMode::Move => match std::fs::rename(from, to) {
            Err(error) if error.kind() == ErrorKind::CrossesDevices => {
                copy_verified(from, to)?;
                std::fs::remove_file(from)
            }
            result => result,
        },
    }
}

/// Puts one file back: a moved file returns, a copy is deleted.
fn reverse(file: &PlannedFile, mode: TransferMode) -> std::io::Result<()> {
    let from = Path::new(&file.from);
    let to = Path::new(&file.to);
    match mode {
        TransferMode::Copy => match std::fs::remove_file(to) {
            Err(error) if error.kind() == ErrorKind::NotFound => Ok(()),
            result => result,
        },
        TransferMode::Move => transfer(to, from, TransferMode::Move),
    }
}

/// Removes now-empty folders left by a move, up to (not including) `stop`.
fn remove_empty_folders(start: &Path, stop: &Path) {
    let mut current = Some(start);
    while let Some(folder) = current {
        if folder == stop || !folder.starts_with(stop) || std::fs::remove_dir(folder).is_err() {
            return;
        }
        current = folder.parent();
    }
}

/// Blocking. Transfers every file of one game, or none of them.
fn transfer_game(item: &ReorganizeItem, mode: TransferMode) -> std::io::Result<()> {
    for (index, file) in item.files.iter().enumerate() {
        if let Err(error) = transfer(Path::new(&file.from), Path::new(&file.to), mode) {
            for done in item.files[..index].iter().rev() {
                if let Err(rollback) = reverse(done, mode) {
                    tracing::error!(%rollback, "could not roll back a ROM move");
                }
            }
            return Err(error);
        }
    }
    Ok(())
}

fn undo_folder(data_dir: &Path) -> PathBuf {
    data_dir.join(UNDO_FOLDER)
}

pub async fn apply(
    pool: &SqlitePool,
    data_dir: &Path,
    source_ids: Vec<i64>,
    mode: TransferMode,
) -> CommandResult<ReorganizeReport> {
    let selected: HashSet<i64> = source_ids.into_iter().collect();
    let items: Vec<ReorganizeItem> = plan(pool)
        .await?
        .items
        .into_iter()
        .filter(|item| selected.contains(&item.source_id))
        .collect();

    // Source folders are left in place, even when empty: they are the user's.
    let results = tokio::task::spawn_blocking(move || {
        items
            .into_iter()
            .map(|item| {
                let result = transfer_game(&item, mode);
                (item, result)
            })
            .collect::<Vec<_>>()
    })
    .await?;

    let roots = library_roots(pool).await?;
    let mut report = ReorganizeReport { done: 0, failed: 0 };
    let mut undo_items = Vec::new();
    for (item, result) in results {
        if let Err(error) = result {
            tracing::warn!(%error, "could not move a game's files");
            report.failed += 1;
            continue;
        }
        match update_source(pool, &item, &roots).await {
            Ok(previous) => {
                undo_items.push(previous);
                report.done += 1;
            }
            Err(error) => {
                tracing::error!(?error, "moved a game but could not update the library");
                report.failed += 1;
            }
        }
    }
    if !undo_items.is_empty() {
        write_undo_log(data_dir, mode, undo_items)?;
    }
    Ok(report)
}

/// Points the source at the game's new main file and returns its old values.
async fn update_source(
    pool: &SqlitePool,
    item: &ReorganizeItem,
    roots: &[PathBuf],
) -> CommandResult<UndoItem> {
    let previous = sqlx::query!(
        r#"SELECT external_id, launch_target AS "launch_target!", install_path FROM game_sources WHERE id = ?"#,
        item.source_id
    )
    .fetch_one(pool)
    .await?;
    let new_main = item
        .files
        .iter()
        .find(|file| file.from == previous.launch_target)
        .map(|file| PathBuf::from(&file.to))
        .ok_or_else(|| CommandError::new(ErrorCode::Internal, "main file missing from the plan"))?;
    let root = root_of(&new_main, roots)
        .ok_or_else(|| CommandError::new(ErrorCode::Internal, "target outside the library"))?;
    let external_id = rom_external_id(root, &new_main);
    let launch_target = new_main.display().to_string();
    sqlx::query!(
        "UPDATE game_sources SET external_id = ?, launch_target = ?, install_path = ? WHERE id = ?",
        external_id,
        launch_target,
        item.target_folder,
        item.source_id
    )
    .execute(pool)
    .await?;
    Ok(UndoItem {
        source_id: item.source_id,
        external_id: previous.external_id,
        launch_target: previous.launch_target,
        install_path: previous.install_path,
        files: item.files.clone(),
    })
}

fn write_undo_log(data_dir: &Path, mode: TransferMode, items: Vec<UndoItem>) -> CommandResult<()> {
    let folder = undo_folder(data_dir);
    std::fs::create_dir_all(&folder)?;
    let log = UndoLog {
        mode,
        created_at: now_seconds(),
        items,
    };
    let body = serde_json::to_vec_pretty(&log)
        .map_err(|error| CommandError::new(ErrorCode::Internal, error.to_string()))?;
    std::fs::write(folder.join(format!("{}.json", log.created_at)), body)?;
    Ok(())
}

/// The newest undo log, by its timestamp name.
fn latest_log_path(data_dir: &Path) -> Option<PathBuf> {
    std::fs::read_dir(undo_folder(data_dir))
        .ok()?
        .filter_map(Result::ok)
        .map(|entry| entry.path())
        .filter(|path| {
            path.extension()
                .is_some_and(|extension| extension == "json")
        })
        .max_by_key(|path| {
            path.file_stem()
                .and_then(|stem| stem.to_str()?.parse::<i64>().ok())
                .unwrap_or(0)
        })
}

fn read_log(path: &Path) -> CommandResult<UndoLog> {
    let body = std::fs::read(path)?;
    serde_json::from_slice(&body)
        .map_err(|error| CommandError::new(ErrorCode::Internal, error.to_string()))
}

pub fn latest_undo(data_dir: &Path) -> Option<UndoSummary> {
    let log = read_log(&latest_log_path(data_dir)?).ok()?;
    Some(UndoSummary {
        mode: log.mode,
        game_count: u32::try_from(log.items.len()).unwrap_or(u32::MAX),
        created_at: log.created_at,
    })
}

/// Reverses the newest reorganization: files go back, sources point back.
/// Games that cannot be put back stay in the log, so undo can be tried again.
pub async fn undo_latest(pool: &SqlitePool, data_dir: &Path) -> CommandResult<ReorganizeReport> {
    let path =
        latest_log_path(data_dir).ok_or_else(|| CommandError::not_found("reorganization"))?;
    let log = read_log(&path)?;
    let roots = library_roots(pool).await?;
    let mode = log.mode;
    let items = log.items.clone();
    let results = tokio::task::spawn_blocking(move || {
        items
            .into_iter()
            .map(|item| {
                let result = undo_game(&item, mode, &roots);
                (item, result)
            })
            .collect::<Vec<_>>()
    })
    .await?;

    let mut report = ReorganizeReport { done: 0, failed: 0 };
    let mut remaining = Vec::new();
    for (item, result) in results {
        if let Err(error) = result {
            tracing::warn!(%error, "could not undo a game's move");
            report.failed += 1;
            remaining.push(item);
            continue;
        }
        sqlx::query!(
            "UPDATE game_sources SET external_id = ?, launch_target = ?, install_path = ? WHERE id = ?",
            item.external_id,
            item.launch_target,
            item.install_path,
            item.source_id
        )
        .execute(pool)
        .await?;
        report.done += 1;
    }
    std::fs::remove_file(&path)?;
    if !remaining.is_empty() {
        write_undo_log(data_dir, mode, remaining)?;
    }
    Ok(report)
}

/// Blocking. Puts one game's files back, then removes the folders the move
/// created if they are now empty, never going above the library folder.
fn undo_game(item: &UndoItem, mode: TransferMode, roots: &[PathBuf]) -> std::io::Result<()> {
    for file in item.files.iter().rev() {
        let is_already_back = mode == TransferMode::Move
            && Path::new(&file.from).exists()
            && !Path::new(&file.to).exists();
        if !is_already_back {
            reverse(file, mode)?;
        }
    }
    let target = item
        .files
        .first()
        .and_then(|file| Path::new(&file.to).parent());
    if let Some(target) = target
        && let Some(root) = root_of(target, roots)
    {
        remove_empty_folders(target, root);
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use patina_core::game::Store;
    use patina_importers::{Artwork, ImportedGame, LaunchTarget};

    use super::*;
    use crate::db::test_pool;
    use crate::library::merge_scan;

    fn source(id: i64, title: &str, path: &Path) -> RomSource {
        RomSource {
            source_id: id,
            title: title.to_owned(),
            platform: Platform::Ps2,
            file_format: "iso".to_owned(),
            path: path.to_path_buf(),
        }
    }

    fn write(path: &Path, bytes: &[u8]) {
        std::fs::create_dir_all(path.parent().expect("has a parent")).expect("create folder");
        std::fs::write(path, bytes).expect("write");
    }

    #[test]
    fn plans_a_loose_rom_into_the_library_layout() {
        let folder = tempfile::tempdir().expect("temporary folder");
        let root = folder.path().to_path_buf();
        let rom = root.join("downloads/Game.iso");
        write(&rom, b"disc");
        write(&root.join("downloads/Game.sav"), b"save");
        let plan = compute_plan(&[source(1, "Game", &rom)], std::slice::from_ref(&root));
        let item = plan.items.first().expect("one item");
        assert_eq!(Path::new(&item.target_folder), root.join("ps2/iso/Game"));
        assert_eq!(item.files.len(), 2);
        assert_eq!(item.size_bytes, 8);
    }

    #[test]
    fn leaves_organized_and_outside_roms_alone() {
        let folder = tempfile::tempdir().expect("temporary folder");
        let root = folder.path().join("library");
        let organized = root.join("ps2/iso/Game/Game.iso");
        let outside = folder.path().join("elsewhere/Other.iso");
        write(&organized, b"disc");
        write(&outside, b"disc");
        let plan = compute_plan(
            &[source(1, "Game", &organized), source(2, "Other", &outside)],
            std::slice::from_ref(&root),
        );
        assert!(plan.items.is_empty());
        assert!(plan.skipped.is_empty());
    }

    #[test]
    fn never_plans_over_an_existing_file() {
        let folder = tempfile::tempdir().expect("temporary folder");
        let root = folder.path().to_path_buf();
        let rom = root.join("loose/Game.iso");
        write(&rom, b"disc");
        write(&root.join("ps2/iso/Game/Game.iso"), b"another copy");
        let plan = compute_plan(&[source(1, "Game", &rom)], std::slice::from_ref(&root));
        assert!(plan.items.is_empty());
        assert_eq!(
            plan.skipped.first().map(|skipped| skipped.reason),
            Some(SkipReason::TargetExists)
        );
    }

    #[test]
    fn folder_names_are_safe_on_windows() {
        assert_eq!(folder_name("Halo: Combat Evolved?"), "Halo Combat Evolved");
        assert_eq!(folder_name("Dots..."), "Dots");
        assert_eq!(folder_name("///"), "Game");
    }

    async fn library_with_rom(root: &Path) -> SqlitePool {
        let pool = test_pool().await;
        let rom = root.join("loose/Patina Disc.iso");
        write(&rom, b"disc");
        let root_text = root.display().to_string();
        sqlx::query!(
            "INSERT INTO library_folders (path, added_at) VALUES (?, 0)",
            root_text
        )
        .execute(&pool)
        .await
        .expect("add folder");
        let game = ImportedGame {
            store: Store::Manual,
            external_id: rom_external_id(root, &rom),
            title: "Patina Disc".to_owned(),
            platform: Platform::Ps2,
            is_installed: true,
            install_path: rom.parent().map(Path::to_path_buf),
            size_bytes: Some(4),
            playtime_minutes: 0,
            last_played: None,
            launch: Some(LaunchTarget::Rom { path: rom.clone() }),
            artwork: Artwork::default(),
            metadata: Default::default(),
            version: None,
            file_format: Some("iso".to_owned()),
            serial: None,
        };
        merge_scan(&pool, Store::Manual, Some(root), &[game])
            .await
            .expect("merge");
        pool
    }

    async fn source_row(pool: &SqlitePool) -> (i64, String, String) {
        let row = sqlx::query!(r#"SELECT id AS "id!", external_id, launch_target AS "launch_target!" FROM game_sources"#)
            .fetch_one(pool)
            .await
            .expect("one source");
        (row.id, row.external_id, row.launch_target)
    }

    #[tokio::test]
    async fn moves_a_game_and_undoes_the_move() {
        let library = tempfile::tempdir().expect("library");
        let data = tempfile::tempdir().expect("data");
        let root = library.path();
        let pool = library_with_rom(root).await;
        let (id, _, _) = source_row(&pool).await;

        let report = apply(&pool, data.path(), vec![id], TransferMode::Move)
            .await
            .expect("apply");
        assert_eq!((report.done, report.failed), (1, 0));
        let moved = root.join("ps2/iso/Patina Disc/Patina Disc.iso");
        assert!(moved.is_file());
        assert!(!root.join("loose/Patina Disc.iso").exists());
        let (_, external_id, launch_target) = source_row(&pool).await;
        assert_eq!(external_id, "rom:ps2/iso/Patina Disc/Patina Disc.iso");
        assert_eq!(Path::new(&launch_target), moved);
        assert_eq!(
            latest_undo(data.path()).map(|undo| undo.game_count),
            Some(1)
        );

        let undone = undo_latest(&pool, data.path()).await.expect("undo");
        assert_eq!(undone.done, 1);
        assert!(root.join("loose/Patina Disc.iso").is_file());
        assert!(
            !root.join("ps2").exists(),
            "folders the move created are removed"
        );
        let (_, external_id, _) = source_row(&pool).await;
        assert_eq!(external_id, "rom:loose/Patina Disc.iso");
        assert!(latest_undo(data.path()).is_none());
    }

    #[tokio::test]
    async fn a_copy_keeps_the_original_and_undo_deletes_the_copy() {
        let library = tempfile::tempdir().expect("library");
        let data = tempfile::tempdir().expect("data");
        let root = library.path();
        let pool = library_with_rom(root).await;
        let (id, _, _) = source_row(&pool).await;

        apply(&pool, data.path(), vec![id], TransferMode::Copy)
            .await
            .expect("apply");
        let copy = root.join("ps2/iso/Patina Disc/Patina Disc.iso");
        assert!(copy.is_file());
        assert!(root.join("loose/Patina Disc.iso").is_file());

        undo_latest(&pool, data.path()).await.expect("undo");
        assert!(!copy.exists());
        assert!(root.join("loose/Patina Disc.iso").is_file());
    }

    #[tokio::test]
    async fn applying_ignores_games_not_selected() {
        let library = tempfile::tempdir().expect("library");
        let data = tempfile::tempdir().expect("data");
        let pool = library_with_rom(library.path()).await;
        let report = apply(&pool, data.path(), vec![], TransferMode::Move)
            .await
            .expect("apply");
        assert_eq!(report.done, 0);
        assert!(library.path().join("loose/Patina Disc.iso").is_file());
        assert!(latest_undo(data.path()).is_none());
    }

    #[test]
    fn a_failed_file_rolls_back_the_whole_game() {
        let folder = tempfile::tempdir().expect("temporary folder");
        let root = folder.path();
        let first = root.join("loose/a.bin");
        write(&first, b"a");
        let item = ReorganizeItem {
            source_id: 1,
            title: "Game".to_owned(),
            platform: Platform::Ps2,
            library_folder: root.display().to_string(),
            from_folder: root.join("loose").display().to_string(),
            target_folder: root.join("target").display().to_string(),
            files: vec![
                PlannedFile {
                    from: first.display().to_string(),
                    to: root.join("target/a.bin").display().to_string(),
                },
                PlannedFile {
                    from: root.join("loose/missing.bin").display().to_string(),
                    to: root.join("target/missing.bin").display().to_string(),
                },
            ],
            size_bytes: 1,
        };
        assert!(transfer_game(&item, TransferMode::Move).is_err());
        assert!(first.is_file(), "the first file went back");
        assert!(!root.join("target/a.bin").exists());
    }
}
