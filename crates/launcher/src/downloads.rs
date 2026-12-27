//! Games downloaded from the linked Depot: a queue, one game at a time and
//! several of its files at once, resumable and checked against their BLAKE3,
//! then installed into a library folder in the
//! `<platform>/<format>/<game>/` layout.

use std::collections::HashSet;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, AtomicI32, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use futures_util::StreamExt;
use futures_util::stream::FuturesUnordered;
use patina_core::api::{DepotGameDetail, DepotGameFile};
use patina_core::game::Store;
use patina_core::manifest::{
    CURRENT_SCHEMA_VERSION, GameManifest, MANIFEST_DIR, MANIFEST_FILE, is_contained_relative_path,
};
use serde::Serialize;
use sqlx::SqlitePool;
use tauri::{AppHandle, Emitter, Manager};
use tokio::io::{AsyncSeekExt, AsyncWriteExt};
use tokio::sync::Notify;
use ts_rs::TS;

use crate::db::now_seconds;
use crate::delta;
use crate::depot::{self, DepotClient};
use crate::download_lanes::{ADJUST_INTERVAL, FileQueue, Lanes, RequestPace};
use crate::error::{CommandError, CommandResult, ErrorCode};
use crate::lan_share::LanSource;
use crate::settings::MINUTES_PER_DAY;
use crate::state::AppState;

pub const PROGRESS_EVENT: &str = "download-progress";
pub const CHANGED_EVENT: &str = "downloads-changed";
/// Staging folder inside each library folder; same disk, so finishing is a rename.
const STAGING_DIR: &str = ".patina-downloads";
const PROGRESS_INTERVAL: Duration = Duration::from_millis(500);
/// The speed shown is measured over this long.
const SPEED_WINDOW: Duration = Duration::from_secs(5);
/// Checking a smaller file is over before anyone could read it.
const SHOWN_CHECK_BYTES: u64 = 32 * 1024 * 1024;
/// Waits before a file whose connection broke is asked for again.
const RECONNECT_WAITS: [Duration; 2] = [Duration::from_secs(1), Duration::from_secs(4)];
/// The worker looks at the queue at least this often, for the schedule.
const IDLE_CHECK: Duration = Duration::from_secs(30);
/// A file whose checksum is wrong is downloaded once more before failing.
const CHECKSUM_RETRIES: u32 = 1;
/// Free space kept on top of the download, so the disk never fills up.
const FREE_SPACE_MARGIN: u64 = 512 * 1024 * 1024;
const SECONDS_PER_MINUTE: i64 = 60;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, TS)]
#[serde(rename_all = "snake_case")]
#[ts(export)]
pub enum DownloadStatus {
    Queued,
    Downloading,
    Paused,
    Verifying,
    Installing,
    Completed,
    Failed,
    Cancelled,
}

impl DownloadStatus {
    fn as_str(self) -> &'static str {
        match self {
            Self::Queued => "queued",
            Self::Downloading => "downloading",
            Self::Paused => "paused",
            Self::Verifying => "verifying",
            Self::Installing => "installing",
            Self::Completed => "completed",
            Self::Failed => "failed",
            Self::Cancelled => "cancelled",
        }
    }

    pub(crate) fn parse(text: &str) -> Self {
        match text {
            "downloading" => Self::Downloading,
            "paused" => Self::Paused,
            "verifying" => Self::Verifying,
            "installing" => Self::Installing,
            "completed" => Self::Completed,
            "failed" => Self::Failed,
            "cancelled" => Self::Cancelled,
            _ => Self::Queued,
        }
    }
}

#[derive(Debug, Clone, Serialize, TS)]
#[ts(export)]
pub struct DownloadItem {
    #[ts(type = "number")]
    pub id: i64,
    pub depot_game_id: String,
    pub title: String,
    pub platform: String,
    pub status: DownloadStatus,
    pub is_background: bool,
    /// Replaces an installed game with a newer build.
    pub is_update: bool,
    pub target_folder: String,
    #[ts(type = "number")]
    pub total_bytes: i64,
    #[ts(type = "number")]
    pub downloaded_bytes: i64,
    pub error: Option<String>,
    #[ts(type = "number")]
    pub created_at: i64,
    #[ts(type = "number | null")]
    pub finished_at: Option<i64>,
}

#[derive(Debug, Clone, Serialize, TS)]
#[ts(export)]
pub struct DownloadProgress {
    #[ts(type = "number")]
    pub id: i64,
    #[ts(type = "number")]
    pub downloaded_bytes: i64,
    #[ts(type = "number")]
    pub total_bytes: i64,
    #[ts(type = "number")]
    pub bytes_per_second: i64,
    pub status: DownloadStatus,
}

/// Shared with commands: wakes the worker and stops the running download.
#[derive(Debug, Default)]
pub struct DownloadControl {
    pub wake: Notify,
    active: Mutex<Option<(i64, Arc<AtomicBool>)>>,
    /// Patina is about to restart: nothing new begins.
    is_paused: AtomicBool,
    went_idle: Notify,
    /// Held while a download joins or leaves the list. SQLite gives the id of
    /// a cleared row to a later download, and the id names the folder its
    /// files are kept in: that folder must be empty before the id is free.
    list_lock: tokio::sync::Mutex<()>,
    /// Minutes east of UTC, reported by the UI, for the download window.
    pub utc_offset_minutes: AtomicI32,
}

impl DownloadControl {
    /// Asks the running download to stop, each file after its current chunk.
    fn interrupt(&self, download_id: i64) -> bool {
        let active = self.active.lock().expect("download lock is never poisoned");
        match active.as_ref() {
            Some((id, stop)) if *id == download_id => {
                stop.store(true, Ordering::SeqCst);
                true
            }
            _ => false,
        }
    }

    fn active_id(&self) -> Option<i64> {
        let active = self.active.lock().expect("download lock is never poisoned");
        active.as_ref().map(|(id, _)| *id)
    }

    /// Stops the running download where it is and starts no other. Returns
    /// once nothing is written any more. The next start of Patina continues
    /// it, or [`Self::resume_all`].
    pub async fn pause_all(&self) {
        self.is_paused.store(true, Ordering::SeqCst);
        loop {
            {
                let active = self.active.lock().expect("download lock is never poisoned");
                match active.as_ref() {
                    Some((_, stop)) => stop.store(true, Ordering::SeqCst),
                    None => return,
                }
            }
            self.went_idle.notified().await;
        }
    }

    /// After [`Self::pause_all`], when Patina did not restart after all.
    pub fn resume_all(&self) {
        if self.is_paused.swap(false, Ordering::SeqCst) {
            self.wake.notify_one();
        }
    }
}

/// Depot file paths come from a server: they must stay inside the game
/// folder and never touch the `.patina` folder Patina writes itself.
pub fn is_safe_file_path(path: &str) -> bool {
    let normalized = path.replace('\\', "/");
    let first = normalized
        .split('/')
        .find(|part| !part.is_empty() && *part != ".");
    is_contained_relative_path(path)
        && !normalized.split('/').any(|part| part == "..")
        && first.is_some_and(|first| !first.eq_ignore_ascii_case(MANIFEST_DIR))
}

/// Blocking: BLAKE3 of a whole file.
pub fn blake3_file(path: &Path) -> std::io::Result<String> {
    let mut hasher = blake3::Hasher::new();
    hasher.update_reader(std::fs::File::open(path)?)?;
    Ok(hasher.finalize().to_hex().to_string())
}

/// What to do with a file already in the staging folder.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Resume {
    /// Complete: only its checksum is left to check.
    Verify,
    /// Continue from this byte.
    From(u64),
}

pub fn resume_point(existing: Option<u64>, expected: u64) -> Resume {
    match existing {
        Some(size) if size == expected => Resume::Verify,
        Some(size) if size < expected => Resume::From(size),
        // Larger than expected, or absent: start over.
        _ => Resume::From(0),
    }
}

fn row_to_item(row: DownloadRow) -> DownloadItem {
    DownloadItem {
        id: row.id,
        depot_game_id: row.depot_game_id,
        title: row.title,
        platform: row.platform,
        status: DownloadStatus::parse(&row.status),
        is_background: row.is_background,
        is_update: row.is_update,
        target_folder: row.target_folder,
        total_bytes: row.total_bytes,
        downloaded_bytes: row.downloaded_bytes,
        error: row.error,
        created_at: row.created_at,
        finished_at: row.finished_at,
    }
}

struct DownloadRow {
    id: i64,
    depot_game_id: String,
    title: String,
    platform: String,
    status: String,
    is_background: bool,
    is_update: bool,
    target_folder: String,
    total_bytes: i64,
    downloaded_bytes: i64,
    error: Option<String>,
    created_at: i64,
    finished_at: Option<i64>,
}

pub async fn list(pool: &SqlitePool, profile_id: &str) -> CommandResult<Vec<DownloadItem>> {
    let rows = sqlx::query_as!(
        DownloadRow,
        r#"SELECT id AS "id!", depot_game_id, title, platform, status, is_background AS "is_background: bool",
                  is_update AS "is_update: bool", target_folder, total_bytes, downloaded_bytes, error, created_at, finished_at
           FROM downloads WHERE profile_id = ?
           ORDER BY status IN ('completed', 'failed', 'cancelled'), position, finished_at DESC"#,
        profile_id
    )
    .fetch_all(pool)
    .await?;
    Ok(rows.into_iter().map(row_to_item).collect())
}

fn set_status_sql(status: DownloadStatus) -> &'static str {
    status.as_str()
}

async fn set_status(
    pool: &SqlitePool,
    download_id: i64,
    status: DownloadStatus,
    error: Option<&str>,
) -> CommandResult<()> {
    let text = set_status_sql(status);
    let is_finished = matches!(
        status,
        DownloadStatus::Completed | DownloadStatus::Failed | DownloadStatus::Cancelled
    );
    let finished_at = is_finished.then(now_seconds);
    sqlx::query!(
        "UPDATE downloads SET status = ?, error = ?, finished_at = ? WHERE id = ?",
        text,
        error,
        finished_at,
        download_id
    )
    .execute(pool)
    .await?;
    Ok(())
}

/// Free bytes on the disk holding `path`, when known.
pub(crate) fn free_bytes(path: &Path) -> Option<u64> {
    let disks = sysinfo::Disks::new_with_refreshed_list().ok()?;
    disks
        .iter()
        .filter(|disk| path.starts_with(disk.mount_point()))
        .max_by_key(|disk| disk.mount_point().as_os_str().len())
        .map(sysinfo::Disk::available_space)
}

/// Adds a Depot game to the queue. Downloads the user starts begin at once;
/// background ones wait for the download window.
pub async fn enqueue(
    state: &AppState,
    depot_game_id: &str,
    library_folder_id: Option<i64>,
    is_background: bool,
) -> CommandResult<DownloadItem> {
    queue(
        state,
        depot_game_id,
        Placement::New(library_folder_id),
        is_background,
    )
    .await
}

/// Queues the newest build of an installed Depot game, to replace the
/// copy in `installed`.
pub async fn enqueue_update(
    state: &AppState,
    depot_game_id: &str,
    installed: PathBuf,
    is_background: bool,
) -> CommandResult<DownloadItem> {
    queue(
        state,
        depot_game_id,
        Placement::Update(installed),
        is_background,
    )
    .await
}

/// Where a download goes.
enum Placement {
    /// A new install, in this library folder or the one with the most room.
    New(Option<i64>),
    /// Over the installed copy in this folder.
    Update(PathBuf),
    /// This build beside the main copy, in its own folder.
    Version {
        library_folder_id: Option<i64>,
        build_id: String,
    },
}

/// Installs one build of a Depot game beside its main copy, to keep and
/// play an older version.
pub async fn enqueue_version(
    state: &AppState,
    depot_game_id: &str,
    build_id: &str,
    library_folder_id: Option<i64>,
) -> CommandResult<DownloadItem> {
    queue(
        state,
        depot_game_id,
        Placement::Version {
            library_folder_id,
            build_id: build_id.to_owned(),
        },
        false,
    )
    .await
}

async fn queue(
    state: &AppState,
    depot_game_id: &str,
    placement: Placement,
    is_background: bool,
) -> CommandResult<DownloadItem> {
    let profile_id = state.profile_id();
    let active = sqlx::query_scalar!(
        r#"SELECT id AS "id!" FROM downloads
           WHERE profile_id = ? AND depot_game_id = ?
             AND status IN ('queued', 'downloading', 'paused', 'verifying', 'installing')"#,
        profile_id,
        depot_game_id
    )
    .fetch_optional(&state.pool)
    .await?;
    if let Some(existing) = active {
        // A double click on Install never queues twice.
        return item(&state.pool, existing).await;
    }

    let client = depot::reachable_client_for(&state.pool, &state.profile_id()).await?;
    let detail = match &placement {
        Placement::Version { build_id, .. } => client.game_build(depot_game_id, build_id).await?,
        Placement::New(_) | Placement::Update(_) => client.game(depot_game_id).await?,
    };
    if let Some(unsafe_file) = detail
        .files
        .iter()
        .find(|file| !is_safe_file_path(&file.path))
    {
        tracing::warn!(path = %unsafe_file.path, "the Depot listed an unsafe file path");
        return Err(CommandError::new(
            ErrorCode::InvalidInput,
            "the Depot listed an unsafe file",
        ));
    }
    let library_folder = match &placement {
        Placement::New(folder_id)
        | Placement::Version {
            library_folder_id: folder_id,
            ..
        } => pick_library_folder(&state.pool, *folder_id).await?,
        Placement::Update(installed) => library_folder_holding(&state.pool, installed).await?,
    };
    // An update shows and checks the space for the files that changed only.
    let total: u64 = match &placement {
        Placement::Update(installed) => {
            let installed = installed.clone();
            let checksums =
                tokio::task::spawn_blocking(move || delta::installed_checksums(&installed)).await?;
            delta::changed_bytes(&detail, &checksums)
        }
        Placement::New(_) | Placement::Version { .. } => detail
            .files
            .iter()
            .map(|file| u64::try_from(file.size_bytes).unwrap_or(0))
            .sum(),
    };
    // The rest of the queue on the same drive counts too.
    let free = crate::storage::free_after_queue(state, &library_folder).await?;
    let needed = i64::try_from(total.saturating_add(FREE_SPACE_MARGIN)).unwrap_or(i64::MAX);
    if free.is_some_and(|free| free < needed) {
        return Err(CommandError::new(
            ErrorCode::DiskFull,
            "not enough free space",
        ));
    }
    let is_update = matches!(placement, Placement::Update(_));
    let is_extra_version = matches!(placement, Placement::Version { .. });
    let target = match placement {
        Placement::Update(installed) => installed,
        Placement::New(_) | Placement::Version { .. } => {
            // An extra version gets its own folder, named after it.
            let name = if is_extra_version {
                let version = detail
                    .game
                    .version
                    .clone()
                    .unwrap_or_else(|| detail.game.build_id.chars().take(8).collect());
                format!("{} {version}", detail.game.title)
            } else {
                detail.game.title.clone()
            };
            let target = patina_importers::library_folder::game_folder(
                &library_folder,
                detail.game.platform,
                &detail.game.format,
                &patina_importers::library_folder::folder_name(&name),
            );
            if target.join(MANIFEST_DIR).join(MANIFEST_FILE).exists() {
                return Err(CommandError::new(
                    ErrorCode::InvalidInput,
                    "this game is already installed there",
                ));
            }
            target
        }
    };

    let detail_json = serde_json::to_string(&detail).expect("details serialize");
    let platform = detail.game.platform.info().folder;
    let library_text = library_folder.display().to_string();
    let target_text = target.display().to_string();
    let total = i64::try_from(total).unwrap_or(i64::MAX);
    let now = now_seconds();
    let _list = state.downloads.list_lock.lock().await;
    let inserted = sqlx::query!(
        "INSERT INTO downloads (profile_id, depot_game_id, title, platform, status, is_background, is_update,
             is_extra_version, position, library_folder, target_folder, total_bytes, detail, created_at)
         VALUES (?, ?, ?, ?, 'paused', ?, ?, ?, (SELECT COALESCE(MAX(position), 0) + 1 FROM downloads), ?, ?, ?, ?, ?)",
        profile_id,
        depot_game_id,
        detail.game.title,
        platform,
        is_background,
        is_update,
        is_extra_version,
        library_text,
        target_text,
        total,
        detail_json,
        now
    )
    .execute(&state.pool)
    .await?;
    let download_id = inserted.last_insert_rowid();
    queue_in_empty_folder(&state.pool, &library_folder, download_id).await?;
    state.downloads.wake.notify_one();
    item(&state.pool, download_id).await
}

/// Lets a new, still paused download start, in a folder without files from
/// another one: everything in there ends up in the installed game.
async fn queue_in_empty_folder(
    pool: &SqlitePool,
    library_folder: &Path,
    download_id: i64,
) -> CommandResult<()> {
    if let Err(error) = delete_staging(library_folder, download_id).await {
        tracing::warn!(%error, "could not empty a new download's staging folder");
        sqlx::query!("DELETE FROM downloads WHERE id = ?", download_id)
            .execute(pool)
            .await?;
        return Err(error.into());
    }
    sqlx::query!(
        "UPDATE downloads SET status = 'queued' WHERE id = ? AND status = 'paused'",
        download_id
    )
    .execute(pool)
    .await?;
    Ok(())
}

async fn item(pool: &SqlitePool, download_id: i64) -> CommandResult<DownloadItem> {
    let row = sqlx::query_as!(
        DownloadRow,
        r#"SELECT id AS "id!", depot_game_id, title, platform, status, is_background AS "is_background: bool",
                  is_update AS "is_update: bool", target_folder, total_bytes, downloaded_bytes, error, created_at, finished_at
           FROM downloads WHERE id = ?"#,
        download_id
    )
    .fetch_optional(pool)
    .await?
    .ok_or_else(|| CommandError::not_found("download"))?;
    Ok(row_to_item(row))
}

/// The library folder an installed game lives in: its staging folder must
/// be on the same disk, so the swap is a rename.
async fn library_folder_holding(pool: &SqlitePool, installed: &Path) -> CommandResult<PathBuf> {
    let folders = sqlx::query_scalar!("SELECT path FROM library_folders")
        .fetch_all(pool)
        .await?;
    folders
        .into_iter()
        .map(PathBuf::from)
        .filter(|folder| installed.starts_with(folder))
        .max_by_key(|folder| folder.as_os_str().len())
        .ok_or_else(|| {
            CommandError::new(
                ErrorCode::NotFound,
                "the game's library folder is no longer in your library",
            )
        })
}

/// The chosen library folder, or the one with the most free space.
async fn pick_library_folder(pool: &SqlitePool, folder_id: Option<i64>) -> CommandResult<PathBuf> {
    let folders = sqlx::query!(r#"SELECT id AS "id!", path FROM library_folders ORDER BY id"#)
        .fetch_all(pool)
        .await?;
    if let Some(folder_id) = folder_id {
        return folders
            .into_iter()
            .find(|folder| folder.id == folder_id)
            .map(|folder| PathBuf::from(folder.path))
            .filter(|path| path.is_dir())
            .ok_or_else(|| CommandError::not_found("library folder"));
    }
    let paths: Vec<PathBuf> = folders
        .into_iter()
        .map(|folder| PathBuf::from(folder.path))
        .filter(|path| path.is_dir())
        .collect();
    tokio::task::spawn_blocking(move || {
        paths
            .into_iter()
            .max_by_key(|path| free_bytes(path).unwrap_or(0))
    })
    .await?
    .ok_or_else(|| CommandError::new(ErrorCode::NotFound, "add a library folder first"))
}

pub async fn pause(state: &AppState, download_id: i64) -> CommandResult<()> {
    let profile_id = state.profile_id();
    sqlx::query!(
        "UPDATE downloads SET status = 'paused' WHERE id = ? AND profile_id = ? AND status IN ('queued', 'downloading')",
        download_id,
        profile_id
    )
    .execute(&state.pool)
    .await?;
    state.downloads.interrupt(download_id);
    Ok(())
}

pub async fn resume(state: &AppState, download_id: i64) -> CommandResult<()> {
    let profile_id = state.profile_id();
    sqlx::query!(
        "UPDATE downloads SET status = 'queued', error = NULL, finished_at = NULL
         WHERE id = ? AND profile_id = ? AND status IN ('paused', 'failed')",
        download_id,
        profile_id
    )
    .execute(&state.pool)
    .await?;
    state.downloads.wake.notify_one();
    Ok(())
}

pub async fn cancel(state: &AppState, download_id: i64) -> CommandResult<()> {
    cancel_in(
        &state.pool,
        &state.downloads,
        &state.profile_id(),
        download_id,
    )
    .await
}

async fn cancel_in(
    pool: &SqlitePool,
    control: &DownloadControl,
    profile_id: &str,
    download_id: i64,
) -> CommandResult<()> {
    let _list = control.list_lock.lock().await;
    let row = sqlx::query!(
        "SELECT library_folder FROM downloads WHERE id = ? AND profile_id = ?
           AND status IN ('queued', 'downloading', 'paused', 'failed')",
        download_id,
        profile_id
    )
    .fetch_optional(pool)
    .await?
    .ok_or_else(|| CommandError::not_found("download"))?;
    set_status(pool, download_id, DownloadStatus::Cancelled, None).await?;
    // The worker removes the files of a running download once it stopped.
    if !control.interrupt(download_id) {
        remove_staging(&PathBuf::from(row.library_folder), download_id).await;
    }
    Ok(())
}

/// Moves a queued download one place earlier or later.
pub async fn move_in_queue(
    state: &AppState,
    download_id: i64,
    is_earlier: bool,
) -> CommandResult<()> {
    let profile_id = state.profile_id();
    let mut transaction = state.pool.begin().await?;
    let current = sqlx::query_scalar!(
        "SELECT position FROM downloads WHERE id = ? AND profile_id = ? AND status IN ('queued', 'paused')",
        download_id,
        profile_id
    )
    .fetch_optional(&mut *transaction)
    .await?
    .ok_or_else(|| CommandError::not_found("download"))?;
    let neighbour = if is_earlier {
        sqlx::query!(
            r#"SELECT id AS "id!", position FROM downloads
               WHERE profile_id = ? AND status IN ('queued', 'paused') AND position < ?
               ORDER BY position DESC LIMIT 1"#,
            profile_id,
            current
        )
        .fetch_optional(&mut *transaction)
        .await?
        .map(|row| (row.id, row.position))
    } else {
        sqlx::query!(
            r#"SELECT id AS "id!", position FROM downloads
               WHERE profile_id = ? AND status IN ('queued', 'paused') AND position > ?
               ORDER BY position LIMIT 1"#,
            profile_id,
            current
        )
        .fetch_optional(&mut *transaction)
        .await?
        .map(|row| (row.id, row.position))
    };
    if let Some((neighbour_id, neighbour_position)) = neighbour {
        sqlx::query!(
            "UPDATE downloads SET position = ? WHERE id = ?",
            neighbour_position,
            download_id
        )
        .execute(&mut *transaction)
        .await?;
        sqlx::query!(
            "UPDATE downloads SET position = ? WHERE id = ?",
            current,
            neighbour_id
        )
        .execute(&mut *transaction)
        .await?;
    }
    transaction.commit().await?;
    Ok(())
}

/// Removes completed and cancelled downloads from the list.
pub async fn clear_finished(state: &AppState) -> CommandResult<()> {
    clear_finished_in(&state.pool, &state.downloads, &state.profile_id()).await
}

/// A cancelled download that is still stopping stays in the list: its files
/// are being written.
async fn clear_finished_in(
    pool: &SqlitePool,
    control: &DownloadControl,
    profile_id: &str,
) -> CommandResult<()> {
    let _list = control.list_lock.lock().await;
    let active = control.active_id();
    let cancelled = sqlx::query!(
        r#"SELECT id AS "id!", library_folder FROM downloads
           WHERE profile_id = ? AND status = 'cancelled'"#,
        profile_id
    )
    .fetch_all(pool)
    .await?;
    for row in cancelled {
        if active == Some(row.id) {
            continue;
        }
        // Left behind when Patina closed before the download had stopped.
        remove_staging(Path::new(&row.library_folder), row.id).await;
        sqlx::query!("DELETE FROM downloads WHERE id = ?", row.id)
            .execute(pool)
            .await?;
    }
    sqlx::query!(
        "DELETE FROM downloads WHERE profile_id = ? AND status = 'completed'",
        profile_id
    )
    .execute(pool)
    .await?;
    Ok(())
}

fn staging_dir(library_folder: &Path, download_id: i64) -> PathBuf {
    library_folder
        .join(STAGING_DIR)
        .join(download_id.to_string())
}

async fn delete_staging(library_folder: &Path, download_id: i64) -> std::io::Result<()> {
    match tokio::fs::remove_dir_all(staging_dir(library_folder, download_id)).await {
        Err(error) if error.kind() != std::io::ErrorKind::NotFound => return Err(error),
        _ => {}
    }
    // Only goes when no other download uses it.
    let _ = tokio::fs::remove_dir(library_folder.join(STAGING_DIR)).await;
    Ok(())
}

async fn remove_staging(library_folder: &Path, download_id: i64) {
    if let Err(error) = delete_staging(library_folder, download_id).await {
        tracing::warn!(%error, "could not remove a download's staging folder");
    }
}

/// Marks a queued download as running. False when it was paused or
/// cancelled in the meantime.
async fn begin(pool: &SqlitePool, download_id: i64) -> CommandResult<bool> {
    let begun = sqlx::query!(
        "UPDATE downloads SET status = 'downloading', error = NULL, finished_at = NULL
         WHERE id = ? AND status = 'queued'",
        download_id
    )
    .execute(pool)
    .await?;
    Ok(begun.rows_affected() > 0)
}

/// After a download stopped: removes its files if it was cancelled, or if
/// its row is gone. Returns whether it did.
async fn discard_if_cancelled(
    pool: &SqlitePool,
    library_folder: &Path,
    download_id: i64,
) -> CommandResult<bool> {
    let status = sqlx::query_scalar!("SELECT status FROM downloads WHERE id = ?", download_id)
        .fetch_optional(pool)
        .await?;
    let is_cancelled = status.is_none_or(|status| status == DownloadStatus::Cancelled.as_str());
    if is_cancelled {
        remove_staging(library_folder, download_id).await;
    }
    Ok(is_cancelled)
}

/// Local minute of the day, from the offset the UI reported.
fn local_minute(control: &DownloadControl) -> u32 {
    let offset = i64::from(control.utc_offset_minutes.load(Ordering::Relaxed)) * SECONDS_PER_MINUTE;
    let minute = (now_seconds() + offset)
        .rem_euclid(i64::from(MINUTES_PER_DAY) * SECONDS_PER_MINUTE)
        / SECONDS_PER_MINUTE;
    u32::try_from(minute).unwrap_or(0)
}

/// Downloads in progress when Patina closed continue from where they were.
pub async fn recover(pool: &SqlitePool) -> CommandResult<()> {
    sqlx::query!(
        "UPDATE downloads SET status = 'queued' WHERE status IN ('downloading', 'verifying', 'installing')"
    )
    .execute(pool)
    .await?;
    Ok(())
}

struct Job {
    id: i64,
    profile_id: String,
    library_folder: PathBuf,
    target_folder: PathBuf,
    detail: DepotGameDetail,
    total_bytes: i64,
    is_update: bool,
    is_extra_version: bool,
}

/// The next download allowed to run now, if any.
async fn next_job(state: &AppState) -> CommandResult<Option<Job>> {
    let settings = crate::db::load_settings(&state.pool).await?;
    let is_playing = !state
        .running
        .lock()
        .expect("running lock is never poisoned")
        .is_empty();
    let is_background_allowed = settings.is_in_download_window(local_minute(&state.downloads))
        && !(settings.pause_downloads_while_playing && is_playing);
    let rows = sqlx::query!(
        r#"SELECT id AS "id!", profile_id, is_background AS "is_background: bool", library_folder,
                  target_folder, detail, total_bytes, is_update AS "is_update: bool",
                  is_extra_version AS "is_extra_version: bool"
           FROM downloads WHERE status = 'queued' ORDER BY is_background, position"#
    )
    .fetch_all(&state.pool)
    .await?;
    for row in rows {
        if row.is_background && !is_background_allowed {
            continue;
        }
        let Ok(detail) = serde_json::from_str::<DepotGameDetail>(&row.detail) else {
            set_status(
                &state.pool,
                row.id,
                DownloadStatus::Failed,
                Some("damaged download record"),
            )
            .await?;
            continue;
        };
        return Ok(Some(Job {
            id: row.id,
            profile_id: row.profile_id,
            library_folder: PathBuf::from(row.library_folder),
            target_folder: PathBuf::from(row.target_folder),
            detail,
            total_bytes: row.total_bytes,
            is_update: row.is_update,
            is_extra_version: row.is_extra_version,
        }));
    }
    Ok(None)
}

/// Runs for the life of the app: one download at a time.
pub async fn run_worker(app: AppHandle) {
    let state = app.state::<AppState>();
    if let Err(error) = recover(&state.pool).await {
        tracing::error!(?error, "could not recover downloads");
    }
    loop {
        if state.downloads.is_paused.load(Ordering::SeqCst) {
            let _ = tokio::time::timeout(IDLE_CHECK, state.downloads.wake.notified()).await;
            continue;
        }
        let job = match next_job(&state).await {
            Ok(job) => job,
            Err(error) => {
                tracing::error!(?error, "could not read the download queue");
                None
            }
        };
        let Some(job) = job else {
            let _ = tokio::time::timeout(IDLE_CHECK, state.downloads.wake.notified()).await;
            continue;
        };
        let stop = Arc::new(AtomicBool::new(false));
        *state
            .downloads
            .active
            .lock()
            .expect("download lock is never poisoned") = Some((job.id, stop.clone()));
        let job_id = job.id;
        let library_folder = job.library_folder.clone();
        let result = run_job(&app, &state, job, &stop).await;
        // Before the download stops being the active one, so its id is not
        // given to another while its files are still there.
        let is_cancelled = discard_if_cancelled(&state.pool, &library_folder, job_id)
            .await
            .unwrap_or_else(|error| {
                tracing::warn!(?error, "could not read a stopped download's status");
                false
            });
        *state
            .downloads
            .active
            .lock()
            .expect("download lock is never poisoned") = None;
        state.downloads.went_idle.notify_one();
        if let Err(error) = result
            && !is_cancelled
        {
            tracing::warn!(?error, "download failed");
            let message = error.detail.clone();
            let _ = set_status(&state.pool, job_id, DownloadStatus::Failed, Some(&message)).await;
        }
        let _ = app.emit(CHANGED_EVENT, ());
    }
}

/// Receives progress; the app sends it to the UI as an event.
type ProgressSink<'a> = &'a (dyn Fn(DownloadProgress) + Send + Sync);

/// What the files being fetched at once share: the progress shown, the speed
/// limit, and the flag that stops them all.
struct Transfer<'a> {
    on_progress: ProgressSink<'a>,
    pool: &'a SqlitePool,
    stop: &'a AtomicBool,
    download_id: i64,
    total_bytes: i64,
    speed_limit: u32,
    pace: RequestPace,
    meter: Mutex<Meter>,
}

struct Meter {
    /// Finished files, and what is there of the ones being fetched.
    downloaded: u64,
    window_start: Instant,
    window_bytes: u64,
    last_report: Instant,
    /// Received over the network, and files finished, since the start.
    received: u64,
    finished: u64,
    running: usize,
}

impl<'a> Transfer<'a> {
    fn new(
        on_progress: ProgressSink<'a>,
        pool: &'a SqlitePool,
        stop: &'a AtomicBool,
        download_id: i64,
        total_bytes: i64,
        speed_limit: u32,
    ) -> Self {
        Self {
            on_progress,
            pool,
            stop,
            download_id,
            total_bytes,
            speed_limit,
            pace: RequestPace::default(),
            meter: Mutex::new(Meter {
                downloaded: 0,
                window_start: Instant::now(),
                window_bytes: 0,
                last_report: Instant::now(),
                received: 0,
                finished: 0,
                running: 0,
            }),
        }
    }

    fn meter(&self) -> std::sync::MutexGuard<'_, Meter> {
        self.meter.lock().expect("meter lock is never poisoned")
    }

    fn is_stopping(&self) -> bool {
        self.stop.load(Ordering::SeqCst)
    }

    async fn report(&self, status: DownloadStatus, force: bool) {
        let progress = {
            let mut meter = self.meter();
            if !force && meter.last_report.elapsed() < PROGRESS_INTERVAL {
                return;
            }
            // Before anything is awaited: the other files must not report too.
            meter.last_report = Instant::now();
            let since = meter.window_start.elapsed().as_secs_f64().max(0.001);
            // The precision lost converting a byte count to f64 is irrelevant for a speed.
            #[allow(clippy::cast_precision_loss, clippy::cast_possible_truncation)]
            let bytes_per_second = (meter.window_bytes as f64 / since) as i64;
            if meter.window_start.elapsed() > SPEED_WINDOW {
                meter.window_start = Instant::now();
                meter.window_bytes = 0;
            }
            DownloadProgress {
                id: self.download_id,
                downloaded_bytes: i64::try_from(meter.downloaded).unwrap_or(i64::MAX),
                total_bytes: self.total_bytes,
                bytes_per_second,
                status,
            }
        };
        let downloaded = progress.downloaded_bytes;
        (self.on_progress)(progress);
        // Only progress shown after a restart: a failed write is not fatal.
        if let Err(error) = sqlx::query!(
            "UPDATE downloads SET downloaded_bytes = ? WHERE id = ?",
            downloaded,
            self.download_id
        )
        .execute(self.pool)
        .await
        {
            tracing::warn!(%error, "could not save download progress");
        }
    }

    /// Sleeps as needed to keep all files together under the speed limit.
    async fn throttle(&self) {
        if self.speed_limit == 0 {
            return;
        }
        let allowed_per_second = f64::from(self.speed_limit) * 1024.0;
        let ahead = {
            let meter = self.meter();
            #[allow(clippy::cast_precision_loss)]
            let should_take = meter.window_bytes as f64 / allowed_per_second;
            should_take - meter.window_start.elapsed().as_secs_f64()
        };
        if ahead > 0.0 {
            tokio::time::sleep(Duration::from_secs_f64(ahead)).await;
        }
    }
}

/// One file's part of the progress.
struct FileProgress<'t, 'a> {
    transfer: &'t Transfer<'a>,
    counted: u64,
}

impl<'t, 'a> FileProgress<'t, 'a> {
    fn new(transfer: &'t Transfer<'a>) -> Self {
        Self {
            transfer,
            counted: 0,
        }
    }

    /// `bytes` of the file are there; a file that starts over goes back.
    fn set(&mut self, bytes: u64) {
        let mut meter = self.transfer.meter();
        meter.downloaded = (meter.downloaded + bytes).saturating_sub(self.counted);
        self.counted = bytes;
    }

    /// `new` more bytes came in, which makes `bytes` of the file.
    async fn receive(&mut self, bytes: u64, new: u64) {
        self.set(bytes);
        {
            let mut meter = self.transfer.meter();
            meter.window_bytes += new;
            meter.received += new;
        }
        self.transfer
            .report(DownloadStatus::Downloading, false)
            .await;
        self.transfer.throttle().await;
    }

    /// The whole file is there and gets checked. Only shown when nothing else
    /// runs: beside other files the download goes on.
    async fn verify(&mut self, size: u64) {
        self.set(size);
        let is_alone = self.transfer.meter().running <= 1;
        if is_alone && size >= SHOWN_CHECK_BYTES {
            self.transfer.report(DownloadStatus::Verifying, true).await;
        } else {
            self.transfer
                .report(DownloadStatus::Downloading, false)
                .await;
        }
    }
}

/// The launchers on the local network that have the build, until one fails.
struct Lan(Mutex<Option<Arc<LanSource>>>);

impl Lan {
    fn new(source: Option<LanSource>) -> Self {
        Self(Mutex::new(source.map(Arc::new)))
    }

    fn source(&self) -> Option<Arc<LanSource>> {
        self.0.lock().expect("LAN lock is never poisoned").clone()
    }

    /// Drops the peers after a failure: the Depot serves the rest.
    fn stop_using(&self, reason: &str) {
        let dropped = self.0.lock().expect("LAN lock is never poisoned").take();
        if dropped.is_some() {
            tracing::warn!(
                reason,
                "downloading from the Depot instead of the local network"
            );
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum FileOutcome {
    Done,
    Stopped,
}

async fn download_file(
    client: &DepotClient,
    lan: &Lan,
    progress: &mut FileProgress<'_, '_>,
    game: &patina_core::api::DepotGame,
    file: &DepotGameFile,
    destination: &Path,
) -> CommandResult<FileOutcome> {
    let transfer = progress.transfer;
    let expected = u64::try_from(file.size_bytes).unwrap_or(0);
    // A peer gets one try per file; a failure costs no Depot attempt.
    let mut attempt = 0;
    'attempts: while attempt <= CHECKSUM_RETRIES {
        let mut is_from_lan = false;
        let existing = tokio::fs::metadata(destination)
            .await
            .ok()
            .map(|meta| meta.len());
        if let Resume::From(start) = resume_point(existing, expected) {
            if let Some(parent) = destination.parent() {
                tokio::fs::create_dir_all(parent).await?;
            }
            let build = Some(game.build_id.as_str()).filter(|build| !build.is_empty());
            let from_lan = match (lan.source(), build) {
                (Some(source), Some(build)) => match source.file(build, &file.path, start).await {
                    Ok(response) => Some(response),
                    Err(error) => {
                        lan.stop_using(&error.detail);
                        None
                    }
                },
                _ => None,
            };
            is_from_lan = from_lan.is_some();
            let response = match from_lan {
                Some(response) => response,
                None => {
                    let answer = client
                        .file(
                            &game.id,
                            build,
                            &file.path,
                            start,
                            transfer.stop,
                            &transfer.pace,
                        )
                        .await;
                    if answer.is_err() && transfer.is_stopping() {
                        progress.set(start);
                        return Ok(FileOutcome::Stopped);
                    }
                    answer?
                }
            };
            // A server that ignores the range sends the whole file again.
            let is_partial = response.status() == reqwest::StatusCode::PARTIAL_CONTENT;
            let start = if is_partial { start } else { 0 };
            let mut output = tokio::fs::OpenOptions::new()
                .create(true)
                .write(true)
                .truncate(false)
                .open(destination)
                .await?;
            output.set_len(start).await?;
            output.seek(std::io::SeekFrom::Start(start)).await?;
            let mut received = start;
            let mut stream = response.bytes_stream();
            while let Some(chunk) = stream.next().await {
                let chunk = match chunk {
                    Ok(chunk) => chunk,
                    Err(_) if is_from_lan => {
                        lan.stop_using("a peer stopped sending");
                        continue 'attempts;
                    }
                    Err(error) => return Err(error.into()),
                };
                received += chunk.len() as u64;
                if received > expected && is_from_lan {
                    lan.stop_using("a peer sent more than the file size");
                    tokio::fs::remove_file(destination).await?;
                    continue 'attempts;
                }
                if received > expected {
                    return Err(CommandError::new(
                        ErrorCode::ChecksumMismatch,
                        "the Depot sent more than the file size",
                    ));
                }
                output.write_all(&chunk).await?;
                progress.receive(received, chunk.len() as u64).await;
                if transfer.is_stopping() {
                    output.flush().await?;
                    return Ok(FileOutcome::Stopped);
                }
            }
            output.flush().await?;
            drop(output);
            if received != expected && is_from_lan {
                lan.stop_using("a peer ended the file early");
                continue 'attempts;
            }
            if received != expected {
                return Err(CommandError::new(
                    ErrorCode::Network,
                    "the download ended early",
                ));
            }
        }
        progress.verify(expected).await;
        let path = destination.to_path_buf();
        let actual = tokio::task::spawn_blocking(move || blake3_file(&path)).await??;
        if actual == file.blake3.to_ascii_lowercase() {
            return Ok(FileOutcome::Done);
        }
        tokio::fs::remove_file(destination).await?;
        if is_from_lan {
            lan.stop_using("a peer sent a damaged file");
            continue;
        }
        tracing::warn!(path = %file.path, attempt, "checksum mismatch, downloading again");
        attempt += 1;
    }
    Err(CommandError::new(
        ErrorCode::ChecksumMismatch,
        format!("{} is damaged", file.path),
    ))
}

/// Rebuilds one changed file from the installed copy and the ranges it
/// lacks. `None` when a delta is not possible or not worth it.
async fn delta_file(
    client: &DepotClient,
    progress: &mut FileProgress<'_, '_>,
    game: &patina_core::api::DepotGame,
    file: &DepotGameFile,
    old: &Path,
    destination: &Path,
    patch: &Path,
) -> CommandResult<Option<FileOutcome>> {
    let build = Some(game.build_id.as_str()).filter(|build| !build.is_empty());
    let Some(remote) = client.file_chunks(&game.id, build, &file.path).await? else {
        return Ok(None);
    };
    let size = u64::try_from(file.size_bytes).unwrap_or(0);
    let new_chunks: Option<Vec<patina_core::chunks::Chunk>> = remote
        .chunks
        .iter()
        .map(patina_core::chunks::FileChunk::to_chunk)
        .collect();
    let Some(new_chunks) = new_chunks else {
        return Ok(None);
    };
    let listed: u64 = new_chunks.iter().map(|chunk| u64::from(chunk.length)).sum();
    if !remote.blake3.eq_ignore_ascii_case(&file.blake3) || listed != size {
        return Ok(None);
    }
    let old_path = old.to_path_buf();
    let old_index = tokio::task::spawn_blocking(move || delta::old_chunks(&old_path)).await??;
    let segments = delta::plan(&new_chunks, &old_index);
    let remote_total = delta::remote_bytes(&segments);
    if remote_total >= size {
        return Ok(None);
    }
    tracing::info!(
        path = %file.path,
        fetch = remote_total,
        reused = size - remote_total,
        "updating a file from its changed chunks"
    );
    let mut output = tokio::fs::File::create(patch).await?;
    let mut received = size - remote_total;
    for segment in &segments {
        let delta::Segment::Remote { start, length } = *segment else {
            continue;
        };
        let response = client
            .file_range(&game.id, build, &file.path, start, length)
            .await?;
        let mut stream = response.bytes_stream();
        let mut range_received = 0_u64;
        while let Some(bytes) = stream.next().await {
            let bytes = bytes?;
            range_received += bytes.len() as u64;
            if range_received > length {
                return Ok(None);
            }
            output.write_all(&bytes).await?;
            received += bytes.len() as u64;
            progress.receive(received, bytes.len() as u64).await;
            if progress.transfer.is_stopping() {
                // The ranges are fetched again on resume.
                return Ok(Some(FileOutcome::Stopped));
            }
        }
        if range_received != length {
            return Ok(None);
        }
    }
    output.flush().await?;
    drop(output);
    progress.verify(size).await;
    let (old, patch, destination, hash) = (
        old.to_path_buf(),
        patch.to_path_buf(),
        destination.to_path_buf(),
        file.blake3.clone(),
    );
    let is_built = tokio::task::spawn_blocking(move || {
        delta::assemble(&old, &patch, &segments, &destination, &hash)
    })
    .await??;
    Ok(is_built.then_some(FileOutcome::Done))
}

/// Where the files of one download come from and go to.
struct GameSource<'a> {
    client: &'a DepotClient,
    lan: Lan,
    detail: &'a DepotGameDetail,
    staging: &'a Path,
    /// The installed game an update starts from.
    target: &'a Path,
    installed: std::collections::HashMap<String, String>,
    is_update: bool,
}

/// Fetches every file into the staging folder, as many at once as makes it
/// faster. When one fails or the download is stopped, the others end after
/// their current chunk: nothing is written any more once this returns.
async fn fetch_files(
    source: &GameSource<'_>,
    transfer: &Transfer<'_>,
) -> CommandResult<FileOutcome> {
    let files = &source.detail.files;
    let mut seen = HashSet::new();
    for file in files {
        if !is_safe_file_path(&file.path) || !seen.insert(file.path.to_ascii_lowercase()) {
            return Err(CommandError::new(
                ErrorCode::InvalidInput,
                "the Depot listed an unsafe file",
            ));
        }
    }
    drop(seen);
    let mut queue = FileQueue::new(
        files
            .iter()
            .map(|file| u64::try_from(file.size_bytes).unwrap_or(0)),
    );
    let mut lanes = Lanes::default();
    let mut running = FuturesUnordered::new();
    let mut failure = None;
    let mut measured = (Instant::now(), 0, 0);
    let mut ticks = tokio::time::interval(ADJUST_INTERVAL);
    ticks.set_missed_tick_behavior(tokio::time::MissedTickBehavior::Delay);
    loop {
        while !transfer.is_stopping()
            && let Some(next) = queue.start(&lanes)
        {
            let file = &files[next.index];
            running
                .push(async move { (next, fetch_file(source, transfer, next.index, file).await) });
        }
        transfer.meter().running = queue.running();
        if running.is_empty() {
            break;
        }
        tokio::select! {
            Some((next, result)) = running.next() => {
                queue.finish(next);
                match result {
                    Ok(FileOutcome::Done) => transfer.meter().finished += 1,
                    Ok(FileOutcome::Stopped) => {}
                    Err(error) => {
                        // The first failure is the reason; the others follow from it.
                        failure.get_or_insert(error);
                        transfer.stop.store(true, Ordering::SeqCst);
                    }
                }
            }
            _ = ticks.tick() => {
                let (received, finished) = {
                    let meter = transfer.meter();
                    (meter.received, meter.finished)
                };
                let elapsed = measured.0.elapsed();
                if queue.is_empty() {
                    lanes.forget_speed();
                } else if elapsed >= ADJUST_INTERVAL / 2 {
                    lanes.adjust(received - measured.1, finished - measured.2, elapsed);
                    tracing::debug!(files_at_once = lanes.count(), "download speed compared");
                }
                measured = (Instant::now(), received, finished);
            }
        }
    }
    if let Some(error) = failure {
        return Err(error);
    }
    if transfer.is_stopping() {
        // Saved, so a paused download shows how far it got.
        transfer.report(DownloadStatus::Paused, true).await;
        return Ok(FileOutcome::Stopped);
    }
    Ok(FileOutcome::Done)
}

/// One file: kept from the installed game, rebuilt from its changed parts, or
/// downloaded, again when the connection breaks.
async fn fetch_file(
    source: &GameSource<'_>,
    transfer: &Transfer<'_>,
    index: usize,
    file: &DepotGameFile,
) -> CommandResult<FileOutcome> {
    let destination = source.staging.join(&file.path);
    let old = source.target.join(&file.path);
    if delta::is_unchanged(file, &source.installed) {
        let (old, linked, hash) = (old.clone(), destination.clone(), file.blake3.clone());
        let is_reused =
            tokio::task::spawn_blocking(move || delta::reuse_unchanged(&old, &linked, &hash))
                .await??;
        if is_reused {
            return Ok(FileOutcome::Done);
        }
    }
    let mut progress = FileProgress::new(transfer);
    let size = u64::try_from(file.size_bytes).unwrap_or(0);
    if source.is_update
        && size >= patina_core::chunks::MIN_DELTA_FILE_BYTES
        && !destination.exists()
        && tokio::fs::metadata(&old)
            .await
            .is_ok_and(|meta| meta.is_file())
    {
        // Several files are rebuilt at once, each from its own patch.
        let patch = source.staging.with_extension(format!("{index}.delta-part"));
        let rebuilt = delta_file(
            source.client,
            &mut progress,
            &source.detail.game,
            file,
            &old,
            &destination,
            &patch,
        )
        .await;
        let _ = tokio::fs::remove_file(&patch).await;
        match rebuilt {
            Ok(Some(outcome)) => return Ok(outcome),
            Ok(None) => {}
            Err(error) => {
                tracing::info!(?error, path = %file.path, "delta update failed, downloading the whole file");
            }
        }
    }
    let mut waits = RECONNECT_WAITS.into_iter();
    loop {
        let result = download_file(
            source.client,
            &source.lan,
            &mut progress,
            &source.detail.game,
            file,
            &destination,
        )
        .await;
        match result {
            Err(error) if error.code == ErrorCode::Network => {
                if transfer.is_stopping() {
                    return Ok(FileOutcome::Stopped);
                }
                let Some(wait) = waits.next() else {
                    return Err(error);
                };
                tracing::info!(?error, path = %file.path, "asking for a file again");
                tokio::time::sleep(wait).await;
            }
            result => return result,
        }
    }
}

async fn run_job(
    app: &AppHandle,
    state: &AppState,
    job: Job,
    stop: &AtomicBool,
) -> CommandResult<()> {
    if !begin(&state.pool, job.id).await? {
        return Ok(());
    }
    let _ = app.emit(CHANGED_EVENT, ());
    let client = depot::reachable_client_for(&state.pool, &job.profile_id).await?;
    let settings = crate::db::load_settings(&state.pool).await?;
    let staging = staging_dir(&job.library_folder, job.id);
    tokio::fs::create_dir_all(&staging).await?;

    let emit_progress = |progress: DownloadProgress| {
        let _ = app.emit(PROGRESS_EVENT, progress);
    };
    let transfer = Transfer::new(
        &emit_progress,
        &state.pool,
        stop,
        job.id,
        job.total_bytes,
        settings.download_speed_limit,
    );
    let peers = match Some(job.detail.game.build_id.as_str()).filter(|build| !build.is_empty()) {
        Some(build) => LanSource::find(&client, build).await,
        None => None,
    };
    if peers.is_some() {
        tracing::info!("downloading from launchers on the local network");
    }
    let installed = if job.is_update {
        let target = job.target_folder.clone();
        tokio::task::spawn_blocking(move || delta::installed_checksums(&target)).await?
    } else {
        std::collections::HashMap::new()
    };
    let source = GameSource {
        client: &client,
        lan: Lan::new(peers),
        detail: &job.detail,
        staging: &staging,
        target: &job.target_folder,
        installed,
        is_update: job.is_update,
    };
    if fetch_files(&source, &transfer).await? == FileOutcome::Stopped {
        // Paused or cancelled by a command, which already set the status.
        return Ok(());
    }

    set_status(&state.pool, job.id, DownloadStatus::Installing, None).await?;
    let _ = app.emit(CHANGED_EVENT, ());
    let target = job.target_folder.clone();
    let detail = job.detail.clone();
    let staging_for_install = staging.clone();
    let is_update = job.is_update;
    let is_extra_version = job.is_extra_version;
    tokio::task::spawn_blocking(move || {
        if is_update {
            install_update(&staging_for_install, &target, &detail)
        } else {
            install(&staging_for_install, &target, &detail)?;
            if is_extra_version {
                mark_extra_version(&target, &detail)?;
            }
            Ok(())
        }
    })
    .await??;
    if job.is_update {
        crate::updates::forget(&state.pool, &job.profile_id, &job.detail.game.id).await?;
    }
    remove_staging(&job.library_folder, job.id).await;
    set_status(&state.pool, job.id, DownloadStatus::Completed, None).await?;
    let final_bytes = job.total_bytes;
    sqlx::query!(
        "UPDATE downloads SET downloaded_bytes = ? WHERE id = ?",
        final_bytes,
        job.id
    )
    .execute(&state.pool)
    .await?;
    crate::import::import_all(app).await?;
    tracing::info!(game = %job.detail.game.title, "download installed");
    Ok(())
}

/// Blocking: writes `.patina/game.json` and moves the staged files into
/// the game folder. Never overwrites an existing game.
pub fn install(staging: &Path, target: &Path, detail: &DepotGameDetail) -> CommandResult<()> {
    if target.exists() {
        return Err(CommandError::new(
            ErrorCode::InvalidInput,
            "the game folder already exists",
        ));
    }
    prepare_staging(staging, detail)?;
    if let Some(parent) = target.parent() {
        std::fs::create_dir_all(parent)?;
    }
    std::fs::rename(staging, target)?;
    Ok(())
}

/// Blocking: gives an installed extra version its own manifest id, so the
/// library keeps it as a separate copy that updates leave alone.
fn mark_extra_version(target: &Path, detail: &DepotGameDetail) -> CommandResult<()> {
    let path = target.join(MANIFEST_DIR).join(MANIFEST_FILE);
    let text = std::fs::read_to_string(&path)?;
    let mut manifest: GameManifest = serde_json::from_str(&text)
        .map_err(|error| CommandError::new(ErrorCode::Internal, error.to_string()))?;
    manifest.id = extra_version_id(&detail.game.id, &detail.game.build_id);
    std::fs::write(&path, manifest.to_json())?;
    Ok(())
}

pub fn extra_version_id(game_id: &str, build_id: &str) -> String {
    format!(
        "{game_id}{}{build_id}",
        crate::updates::EXTRA_VERSION_SEPARATOR
    )
}

/// Blocking: puts a newer build in place of the installed one. The player's
/// own files (saves, settings, art in `.patina`), anything the old build did
/// not ship, move over to the new build first. The old folder goes last, so
/// a failed swap puts it back.
pub fn install_update(
    staging: &Path,
    target: &Path,
    detail: &DepotGameDetail,
) -> CommandResult<()> {
    let old_manifest = std::fs::read_to_string(target.join(MANIFEST_DIR).join(MANIFEST_FILE))
        .ok()
        .and_then(|text| serde_json::from_str::<GameManifest>(&text).ok())
        .ok_or_else(|| CommandError::not_found("installed game"))?;
    let old_build_files: HashSet<String> = old_manifest
        .checksums
        .keys()
        .map(|path| path.replace('\\', "/"))
        .collect();
    prepare_staging(staging, detail)?;
    keep_player_files(target, staging, &old_build_files)?;

    let name = target
        .file_name()
        .ok_or_else(|| CommandError::not_found("installed game"))?
        .to_string_lossy()
        .into_owned();
    let previous = target.with_file_name(format!(".{name}.patina-previous"));
    if previous.exists() {
        std::fs::remove_dir_all(&previous)?;
    }
    std::fs::rename(target, &previous)?;
    if let Err(error) = std::fs::rename(staging, target) {
        std::fs::rename(&previous, target)?;
        return Err(error.into());
    }
    if let Err(error) = std::fs::remove_dir_all(&previous) {
        tracing::warn!(%error, "could not remove the previous build's folder");
    }
    Ok(())
}

/// Moves every file of `installed` that the old build did not ship, and the
/// new build does not replace, into `staging`. Links move as links.
fn keep_player_files(
    installed: &Path,
    staging: &Path,
    old_build_files: &HashSet<String>,
) -> std::io::Result<()> {
    let manifest_path = format!("{MANIFEST_DIR}/{MANIFEST_FILE}");
    let entries: Vec<walkdir::DirEntry> = walkdir::WalkDir::new(installed)
        .min_depth(1)
        .into_iter()
        .collect::<Result<_, _>>()
        .map_err(std::io::Error::other)?;
    for entry in entries {
        if entry.file_type().is_dir() {
            continue;
        }
        let Ok(relative) = entry.path().strip_prefix(installed) else {
            continue;
        };
        let relative_text = relative
            .components()
            .map(|part| part.as_os_str().to_string_lossy())
            .collect::<Vec<_>>()
            .join("/");
        if relative_text == manifest_path || old_build_files.contains(&relative_text) {
            continue;
        }
        let destination = staging.join(relative);
        if std::fs::symlink_metadata(&destination).is_ok() {
            continue;
        }
        if let Some(parent) = destination.parent() {
            std::fs::create_dir_all(parent)?;
        }
        std::fs::rename(entry.path(), &destination)?;
    }
    Ok(())
}

/// Blocking: writes the build's `.patina/game.json` into the staged files and
/// gives Linux programs back their executable bit.
fn prepare_staging(staging: &Path, detail: &DepotGameDetail) -> CommandResult<()> {
    let manifest = GameManifest {
        schema_version: CURRENT_SCHEMA_VERSION,
        // Older Depots send no build id.
        build: Some(detail.game.build_id.clone()).filter(|build| !build.is_empty()),
        id: detail.game.id.clone(),
        title: detail.game.title.clone(),
        platform: detail.game.platform,
        format: detail.game.format.clone(),
        store: Some(Store::Depot),
        version: detail.game.version.clone(),
        launch: detail.launch.clone(),
        checksums: detail
            .files
            .iter()
            .map(|file| (file.path.clone(), format!("blake3:{}", file.blake3)))
            .collect(),
        metadata: patina_core::game::GameMetadata::default(),
        setup: detail.setup.clone(),
    };
    manifest
        .validate()
        .map_err(|error| CommandError::new(ErrorCode::InvalidInput, error.to_string()))?;
    for file in &detail.files {
        restore_executable_bit(&staging.join(&file.path))?;
    }
    let metadata_dir = staging.join(MANIFEST_DIR);
    std::fs::create_dir_all(&metadata_dir)?;
    std::fs::write(metadata_dir.join(MANIFEST_FILE), manifest.to_json())?;
    Ok(())
}

/// File permissions do not travel over HTTP: Linux binaries and scripts get
/// their executable bit back from their first bytes. Nothing else changes.
#[cfg(unix)]
fn restore_executable_bit(path: &Path) -> std::io::Result<()> {
    use std::io::Read;
    use std::os::unix::fs::PermissionsExt;
    const ELF_MAGIC: &[u8] = b"\x7fELF";
    const SHEBANG: &[u8] = b"#!";
    const EXECUTABLE_BITS: u32 = 0o111;

    let mut start = [0_u8; 4];
    let read = std::fs::File::open(path)?.read(&mut start)?;
    let start = &start[..read];
    if !start.starts_with(ELF_MAGIC) && !start.starts_with(SHEBANG) {
        return Ok(());
    }
    let mut permissions = std::fs::metadata(path)?.permissions();
    permissions.set_mode(permissions.mode() | EXECUTABLE_BITS);
    std::fs::set_permissions(path, permissions)
}

#[cfg(not(unix))]
fn restore_executable_bit(_path: &Path) -> std::io::Result<()> {
    Ok(())
}

#[cfg(test)]
mod tests {
    use patina_core::api::DepotGame;
    use patina_core::manifest::LaunchManifest;
    use patina_core::platform::Platform;

    use super::*;

    #[test]
    fn only_safe_file_paths_are_accepted() {
        for safe in [
            "game.exe",
            "data/level1.pak",
            "Engine/Binaries/Win64/x.exe",
            "./a.bin",
        ] {
            assert!(is_safe_file_path(safe), "{safe}");
        }
        for unsafe_path in [
            "../outside.exe",
            "data/../../outside",
            "/etc/passwd",
            "C:/Windows/system32",
            "..\\outside.exe",
            ".patina/game.json",
            ".PATINA/cover.jpg",
            "",
        ] {
            assert!(!is_safe_file_path(unsafe_path), "{unsafe_path}");
        }
    }

    #[test]
    fn resumes_partial_files_and_restarts_odd_ones() {
        assert_eq!(resume_point(None, 100), Resume::From(0));
        assert_eq!(resume_point(Some(40), 100), Resume::From(40));
        assert_eq!(resume_point(Some(100), 100), Resume::Verify);
        assert_eq!(resume_point(Some(140), 100), Resume::From(0));
        assert_eq!(resume_point(Some(0), 0), Resume::Verify);
    }

    fn detail() -> DepotGameDetail {
        DepotGameDetail {
            game: DepotGame {
                id: "6f0b6f8e-3f0c-4f53-9d0e-2a7c3b1d9e10".to_owned(),
                build_id: "0c3d5f2a-8b1e-4c7d-9a6f-3e2b1d0c9f8a".to_owned(),
                title: "Patina Quest".to_owned(),
                platform: Platform::Pc,
                format: "native".to_owned(),
                version: Some("1.0".to_owned()),
                size_bytes: 2,
                file_count: 1,
                has_setup: false,
                updated_at: 0,
            },
            files: vec![DepotGameFile {
                path: "quest.exe".to_owned(),
                size_bytes: 2,
                blake3: blake3::hash(b"MZ").to_hex().to_string(),
            }],
            launch: LaunchManifest {
                executable: Some("quest.exe".to_owned()),
                ..LaunchManifest::default()
            },
            setup: None,
            builds: Vec::new(),
        }
    }

    mod list {
        use super::*;

        const PROFILE: &str = "p1";

        async fn pool() -> SqlitePool {
            let pool = crate::db::test_pool().await;
            sqlx::query("INSERT INTO profiles (id, name, created_at) VALUES ('p1', 'Max', 0)")
                .execute(&pool)
                .await
                .unwrap();
            pool
        }

        /// A download with one file on disk, as the worker leaves it.
        async fn add(pool: &SqlitePool, library: &Path, status: &str) -> i64 {
            let id = sqlx::query(
                "INSERT INTO downloads (profile_id, depot_game_id, title, platform, status, position,
                     library_folder, target_folder, total_bytes, detail, created_at)
                 VALUES (?, 'g1', 'Patina Quest', 'pc', ?, 1, ?, '', 2, '{}', 0)",
            )
            .bind(PROFILE)
            .bind(status)
            .bind(library.display().to_string())
            .execute(pool)
            .await
            .unwrap()
            .last_insert_rowid();
            write_part(library, id);
            id
        }

        fn write_part(library: &Path, id: i64) {
            let staging = staging_dir(library, id);
            std::fs::create_dir_all(&staging).unwrap();
            std::fs::write(staging.join("part.bin"), b"MZ").unwrap();
        }

        fn run(control: &DownloadControl, id: i64) -> Arc<AtomicBool> {
            let stop = Arc::new(AtomicBool::new(false));
            *control.active.lock().unwrap() = Some((id, stop.clone()));
            stop
        }

        async fn status(pool: &SqlitePool, id: i64) -> Option<String> {
            sqlx::query_scalar("SELECT status FROM downloads WHERE id = ?")
                .bind(id)
                .fetch_optional(pool)
                .await
                .unwrap()
        }

        #[tokio::test]
        async fn clearing_the_list_waits_for_a_cancelled_download_to_stop() {
            let (pool, library) = (pool().await, tempfile::tempdir().unwrap());
            let control = DownloadControl::default();
            let id = add(&pool, library.path(), "downloading").await;
            let stop = run(&control, id);

            cancel_in(&pool, &control, PROFILE, id).await.unwrap();
            assert!(stop.load(Ordering::SeqCst));
            clear_finished_in(&pool, &control, PROFILE).await.unwrap();
            // Still being written: the row keeps its id taken.
            assert_eq!(status(&pool, id).await.as_deref(), Some("cancelled"));

            assert!(
                discard_if_cancelled(&pool, library.path(), id)
                    .await
                    .unwrap()
            );
            *control.active.lock().unwrap() = None;
            assert!(!library.path().join(STAGING_DIR).exists());
            clear_finished_in(&pool, &control, PROFILE).await.unwrap();
            assert_eq!(status(&pool, id).await, None);
        }

        #[tokio::test]
        async fn a_stopped_download_without_a_row_leaves_no_files() {
            let (pool, library) = (pool().await, tempfile::tempdir().unwrap());
            write_part(library.path(), 7);
            assert!(
                discard_if_cancelled(&pool, library.path(), 7)
                    .await
                    .unwrap()
            );
            assert!(!library.path().join(STAGING_DIR).exists());
        }

        #[tokio::test]
        async fn a_paused_or_failed_download_keeps_its_files() {
            let (pool, library) = (pool().await, tempfile::tempdir().unwrap());
            let control = DownloadControl::default();
            for state in ["paused", "failed"] {
                let id = add(&pool, library.path(), state).await;
                assert!(
                    !discard_if_cancelled(&pool, library.path(), id)
                        .await
                        .unwrap()
                );
                clear_finished_in(&pool, &control, PROFILE).await.unwrap();
                assert_eq!(status(&pool, id).await.as_deref(), Some(state));
                assert!(staging_dir(library.path(), id).join("part.bin").is_file());
            }
        }

        #[tokio::test]
        async fn clearing_removes_files_left_when_patina_closed_early() {
            let (pool, library) = (pool().await, tempfile::tempdir().unwrap());
            let control = DownloadControl::default();
            let cancelled = add(&pool, library.path(), "cancelled").await;
            let paused = add(&pool, library.path(), "paused").await;
            clear_finished_in(&pool, &control, PROFILE).await.unwrap();
            assert_eq!(status(&pool, cancelled).await, None);
            assert!(!staging_dir(library.path(), cancelled).exists());
            assert!(staging_dir(library.path(), paused).exists());
        }

        #[tokio::test]
        async fn a_new_download_starts_in_an_empty_folder() {
            let (pool, library) = (pool().await, tempfile::tempdir().unwrap());
            // The files are another game's, left under the id this one got.
            let id = add(&pool, library.path(), "paused").await;
            write_part(library.path(), id + 1);
            queue_in_empty_folder(&pool, library.path(), id)
                .await
                .unwrap();
            assert_eq!(status(&pool, id).await.as_deref(), Some("queued"));
            assert!(!staging_dir(library.path(), id).exists());
            assert!(staging_dir(library.path(), id + 1).exists());
        }

        #[tokio::test]
        async fn a_download_cancelled_just_before_it_starts_does_not_run() {
            let (pool, library) = (pool().await, tempfile::tempdir().unwrap());
            let control = DownloadControl::default();
            let id = add(&pool, library.path(), "queued").await;
            cancel_in(&pool, &control, PROFILE, id).await.unwrap();
            assert!(!begin(&pool, id).await.unwrap());
            assert_eq!(status(&pool, id).await.as_deref(), Some("cancelled"));
            assert!(!staging_dir(library.path(), id).exists());

            let other = add(&pool, library.path(), "queued").await;
            assert!(begin(&pool, other).await.unwrap());
            assert_eq!(status(&pool, other).await.as_deref(), Some("downloading"));
        }
    }

    #[test]
    fn installs_with_a_manifest_the_library_reads() {
        let library = tempfile::tempdir().unwrap();
        let staging = library.path().join(STAGING_DIR).join("1");
        std::fs::create_dir_all(&staging).unwrap();
        std::fs::write(staging.join("quest.exe"), b"MZ").unwrap();
        let target = library.path().join("pc/native/Patina Quest");

        install(&staging, &target, &detail()).unwrap();
        assert!(!staging.exists());
        assert!(target.join("quest.exe").is_file());

        use patina_importers::LibrarySource;
        let games = patina_importers::library_folder::LibraryFolderSource::new(library.path())
            .scan()
            .unwrap();
        assert_eq!(games.len(), 1);
        assert_eq!(games[0].store, Store::Depot);
        assert_eq!(games[0].external_id, detail().game.id);
        assert!(games[0].is_installed);
    }

    #[test]
    fn an_extra_version_is_its_own_copy_in_the_library() {
        let library = tempfile::tempdir().unwrap();
        for (folder, staging_id, is_extra) in [
            ("pc/native/Patina Quest", "1", false),
            ("pc/native/Patina Quest 1.0", "2", true),
        ] {
            let staging = library.path().join(STAGING_DIR).join(staging_id);
            std::fs::create_dir_all(&staging).unwrap();
            std::fs::write(staging.join("quest.exe"), b"MZ").unwrap();
            let target = library.path().join(folder);
            install(&staging, &target, &detail()).unwrap();
            if is_extra {
                mark_extra_version(&target, &detail()).unwrap();
            }
        }
        use patina_importers::LibrarySource;
        let mut ids: Vec<String> =
            patina_importers::library_folder::LibraryFolderSource::new(library.path())
                .scan()
                .unwrap()
                .into_iter()
                .map(|game| game.external_id)
                .collect();
        ids.sort();
        let game = detail().game;
        assert_eq!(
            ids,
            vec![game.id.clone(), extra_version_id(&game.id, &game.build_id)]
        );
    }

    #[test]
    fn an_update_replaces_the_build_and_keeps_the_players_files() {
        let library = tempfile::tempdir().unwrap();
        let target = library.path().join("pc/native/Patina Quest");
        let first = library.path().join(STAGING_DIR).join("1");
        std::fs::create_dir_all(first.join("data")).unwrap();
        std::fs::write(first.join("quest.exe"), b"MZ").unwrap();
        install(&first, &target, &detail()).unwrap();
        // The player's own files, and art Patina saved for the game.
        std::fs::create_dir_all(target.join("saves")).unwrap();
        std::fs::write(target.join("saves/slot1.sav"), b"level 9").unwrap();
        std::fs::create_dir_all(target.join(".patina/art")).unwrap();
        std::fs::write(target.join(".patina/art/cover.jpg"), b"cover").unwrap();

        let mut newer = detail();
        newer.game.build_id = "9a1b2c3d-4e5f-4a6b-8c7d-0e1f2a3b4c5d".to_owned();
        newer.game.version = Some("1.1".to_owned());
        newer.files = vec![DepotGameFile {
            path: "quest.exe".to_owned(),
            size_bytes: 3,
            blake3: blake3::hash(b"MZ2").to_hex().to_string(),
        }];
        let second = library.path().join(STAGING_DIR).join("2");
        std::fs::create_dir_all(&second).unwrap();
        std::fs::write(second.join("quest.exe"), b"MZ2").unwrap();
        install_update(&second, &target, &newer).unwrap();

        assert_eq!(std::fs::read(target.join("quest.exe")).unwrap(), b"MZ2");
        assert_eq!(
            std::fs::read(target.join("saves/slot1.sav")).unwrap(),
            b"level 9"
        );
        assert_eq!(
            std::fs::read(target.join(".patina/art/cover.jpg")).unwrap(),
            b"cover"
        );
        let manifest: GameManifest = serde_json::from_str(
            &std::fs::read_to_string(target.join(MANIFEST_DIR).join(MANIFEST_FILE)).unwrap(),
        )
        .unwrap();
        assert_eq!(
            manifest.build.as_deref(),
            Some("9a1b2c3d-4e5f-4a6b-8c7d-0e1f2a3b4c5d")
        );
        assert_eq!(manifest.version.as_deref(), Some("1.1"));
        assert!(!second.exists());
        let leftovers: Vec<_> = std::fs::read_dir(target.parent().unwrap())
            .unwrap()
            .map(|entry| entry.unwrap().file_name())
            .collect();
        assert_eq!(leftovers, vec![std::ffi::OsString::from("Patina Quest")]);
    }

    #[test]
    fn an_update_needs_an_installed_game() {
        let library = tempfile::tempdir().unwrap();
        let staging = library.path().join("staging");
        std::fs::create_dir_all(&staging).unwrap();
        let target = library.path().join("pc/native/Patina Quest");
        std::fs::create_dir_all(&target).unwrap();
        std::fs::write(target.join("save.dat"), b"keep me").unwrap();
        assert!(install_update(&staging, &target, &detail()).is_err());
        assert_eq!(std::fs::read(target.join("save.dat")).unwrap(), b"keep me");
    }

    #[test]
    fn never_installs_over_an_existing_folder() {
        let library = tempfile::tempdir().unwrap();
        let staging = library.path().join("staging");
        std::fs::create_dir_all(&staging).unwrap();
        let target = library.path().join("pc/native/Patina Quest");
        std::fs::create_dir_all(&target).unwrap();
        std::fs::write(target.join("save.dat"), b"keep me").unwrap();
        assert!(install(&staging, &target, &detail()).is_err());
        assert_eq!(std::fs::read(target.join("save.dat")).unwrap(), b"keep me");
    }

    #[cfg(unix)]
    #[test]
    fn linux_binaries_and_scripts_become_executable() {
        use std::os::unix::fs::PermissionsExt;
        let folder = tempfile::tempdir().unwrap();
        let mode = |name: &str| {
            std::fs::metadata(folder.path().join(name))
                .unwrap()
                .permissions()
                .mode()
                & 0o111
        };
        std::fs::write(folder.path().join("game"), b"\x7fELF\x02\x01").unwrap();
        std::fs::write(folder.path().join("start.sh"), b"#!/bin/sh\n").unwrap();
        std::fs::write(folder.path().join("data.pak"), b"PAK").unwrap();
        std::fs::write(folder.path().join("empty"), b"").unwrap();
        for name in ["game", "start.sh", "data.pak", "empty"] {
            restore_executable_bit(&folder.path().join(name)).unwrap();
        }
        assert_eq!(mode("game"), 0o111);
        assert_eq!(mode("start.sh"), 0o111);
        assert_eq!(mode("data.pak"), 0);
        assert_eq!(mode("empty"), 0);
    }

    #[test]
    fn checks_files_with_blake3() {
        let folder = tempfile::tempdir().unwrap();
        let path = folder.path().join("file.bin");
        std::fs::write(&path, b"patina").unwrap();
        assert_eq!(
            blake3_file(&path).unwrap(),
            blake3::hash(b"patina").to_hex().to_string()
        );
    }

    /// A real HTTPS file server with a self-signed certificate, which can
    /// ignore ranges or corrupt its first answers.
    mod transfer {
        use std::net::SocketAddr;
        use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
        use std::sync::{Arc, Mutex};

        use axum::extract::State;
        use axum::http::{HeaderMap, StatusCode, header};
        use axum::response::{IntoResponse, Response};

        use super::super::*;
        use crate::depot::{DepotClient, sha256_hex};

        const GAME_ID: &str = "6f0b6f8e-3f0c-4f53-9d0e-2a7c3b1d9e10";
        const BUILD_ID: &str = "0c3d5f2a-8b1e-4c7d-9a6f-3e2b1d0c9f8a";
        const KEY: &str = "0b5f7b8e-9a4c-4b1e-8f3d-2c6a1e9d7f20";
        const FILE_SIZE: usize = 300_000;

        #[derive(Default)]
        struct Behaviour {
            corrupt_answers: AtomicUsize,
            /// Answers that ask to wait a second first.
            busy_answers: AtomicUsize,
            is_range_ignored: AtomicBool,
            ranges: Mutex<Vec<Option<String>>>,
            /// The `build` each request asked for.
            builds: Mutex<Vec<Option<String>>>,
            lan_requests: AtomicUsize,
            /// How long each answer takes.
            delay_ms: std::sync::atomic::AtomicU64,
            answering: AtomicUsize,
            most_at_once: AtomicUsize,
            /// Files that do not exist here.
            missing: Mutex<HashSet<String>>,
        }

        struct Server {
            content: Vec<u8>,
            behaviour: Behaviour,
        }

        async fn serve_file(
            State(server): State<Arc<Server>>,
            axum::extract::Query(query): axum::extract::Query<
                std::collections::HashMap<String, String>,
            >,
            headers: HeaderMap,
        ) -> Response {
            server
                .behaviour
                .builds
                .lock()
                .unwrap()
                .push(query.get("build").cloned());
            let is_authorized = headers
                .get(header::AUTHORIZATION)
                .is_some_and(|value| value.as_bytes() == format!("Bearer {KEY}").as_bytes());
            if !is_authorized {
                return StatusCode::UNAUTHORIZED.into_response();
            }
            if server.behaviour.busy_answers.load(Ordering::SeqCst) > 0 {
                server.behaviour.busy_answers.fetch_sub(1, Ordering::SeqCst);
                let wait = [(header::RETRY_AFTER, "1")];
                return (StatusCode::TOO_MANY_REQUESTS, wait).into_response();
            }
            let range = headers
                .get(header::RANGE)
                .and_then(|value| value.to_str().ok())
                .map(str::to_owned);
            server.behaviour.ranges.lock().unwrap().push(range.clone());
            let behaviour = &server.behaviour;
            let at_once = behaviour.answering.fetch_add(1, Ordering::SeqCst) + 1;
            behaviour.most_at_once.fetch_max(at_once, Ordering::SeqCst);
            let delay = behaviour.delay_ms.load(Ordering::SeqCst);
            if delay > 0 {
                tokio::time::sleep(Duration::from_millis(delay)).await;
            }
            behaviour.answering.fetch_sub(1, Ordering::SeqCst);
            let path = query.get("path").cloned().unwrap_or_default();
            if behaviour.missing.lock().unwrap().contains(&path) {
                let body = serde_json::json!({ "code": "not_found", "message": "Not found." });
                return (StatusCode::NOT_FOUND, axum::Json(body)).into_response();
            }
            let mut body = server.content.clone();
            if server.behaviour.corrupt_answers.load(Ordering::SeqCst) > 0 {
                server
                    .behaviour
                    .corrupt_answers
                    .fetch_sub(1, Ordering::SeqCst);
                body[FILE_SIZE / 2] ^= 0xff;
            }
            let bounds = range
                .filter(|_| !server.behaviour.is_range_ignored.load(Ordering::SeqCst))
                .and_then(|range| {
                    let (start, end) = range.strip_prefix("bytes=")?.split_once('-')?;
                    let start = start.parse::<usize>().ok()?;
                    let end = if end.is_empty() {
                        body.len()
                    } else {
                        end.parse::<usize>().ok()? + 1
                    };
                    Some((start, end))
                });
            match bounds {
                Some((start, end)) => {
                    (StatusCode::PARTIAL_CONTENT, body[start..end].to_vec()).into_response()
                }
                None => (StatusCode::OK, body).into_response(),
            }
        }

        async fn serve_chunks(State(server): State<Arc<Server>>) -> Response {
            let chunked = patina_core::chunks::chunk_reader(server.content.as_slice()).unwrap();
            axum::Json(patina_core::chunks::FileChunks {
                blake3: chunked.blake3,
                chunks: chunked
                    .chunks
                    .iter()
                    .map(patina_core::chunks::FileChunk::from)
                    .collect(),
            })
            .into_response()
        }

        const LAN_TICKET: &str = "lan-ticket";

        /// The peer route: a ticket instead of a Depot key.
        async fn serve_lan_file(
            state: State<Arc<Server>>,
            query: axum::extract::Query<std::collections::HashMap<String, String>>,
            mut headers: HeaderMap,
        ) -> Response {
            state.behaviour.lan_requests.fetch_add(1, Ordering::SeqCst);
            let is_ticket = headers
                .get(header::AUTHORIZATION)
                .is_some_and(|value| value.as_bytes() == format!("Bearer {LAN_TICKET}").as_bytes());
            if !is_ticket {
                return StatusCode::UNAUTHORIZED.into_response();
            }
            headers.insert(
                header::AUTHORIZATION,
                format!("Bearer {KEY}").parse().unwrap(),
            );
            serve_file(state, query, headers).await
        }

        struct Running {
            url: String,
            fingerprint: String,
            server: Arc<Server>,
        }

        async fn start() -> Running {
            start_with((0..FILE_SIZE).map(|index| (index % 251) as u8).collect()).await
        }

        async fn start_with(content: Vec<u8>) -> Running {
            let _ = rustls::crypto::aws_lc_rs::default_provider().install_default();
            let generated =
                rcgen::generate_simple_self_signed(vec!["localhost".to_owned()]).unwrap();
            let fingerprint = sha256_hex(generated.cert.der());
            let config = axum_server::tls_rustls::RustlsConfig::from_pem(
                generated.cert.pem().into_bytes(),
                generated.signing_key.serialize_pem().into_bytes(),
            )
            .await
            .unwrap();
            let server = Arc::new(Server {
                content,
                behaviour: Behaviour::default(),
            });
            let router = axum::Router::new()
                .route("/api/v1/games/{id}/file", axum::routing::get(serve_file))
                .route(
                    "/api/v1/games/{id}/chunks",
                    axum::routing::get(serve_chunks),
                )
                .route(
                    &format!("{}/{{build}}/file", patina_core::lan::LAN_FILE_PATH),
                    axum::routing::get(serve_lan_file),
                )
                .with_state(server.clone());
            let listener = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
            listener.set_nonblocking(true).unwrap();
            let address: SocketAddr = listener.local_addr().unwrap();
            let served = axum_server::from_tcp_rustls(listener, config).unwrap();
            tokio::spawn(async move {
                served.serve(router.into_make_service()).await.unwrap();
            });
            Running {
                url: format!("https://localhost:{}", address.port()),
                fingerprint,
                server,
            }
        }

        fn file(server: &Server) -> DepotGameFile {
            DepotGameFile {
                path: "data/game.bin".to_owned(),
                size_bytes: server.content.len() as i64,
                blake3: blake3::hash(&server.content).to_hex().to_string(),
            }
        }

        async fn download(
            running: &Running,
            fingerprint: &str,
            destination: &Path,
        ) -> CommandResult<FileOutcome> {
            download_with(running, fingerprint, destination, &Lan::new(None)).await
        }

        async fn download_with(
            running: &Running,
            fingerprint: &str,
            destination: &Path,
            lan: &Lan,
        ) -> CommandResult<FileOutcome> {
            let pool = crate::db::test_pool().await;
            let client = DepotClient::new(&running.url, KEY, Some(fingerprint)).unwrap();
            let stop = AtomicBool::new(false);
            let ignore = |_: DownloadProgress| {};
            let transfer = Transfer::new(&ignore, &pool, &stop, 1, FILE_SIZE as i64, 0);
            let mut game = super::detail().game;
            game.id = GAME_ID.to_owned();
            game.build_id = BUILD_ID.to_owned();
            download_file(
                &client,
                lan,
                &mut FileProgress::new(&transfer),
                &game,
                &file(&running.server),
                destination,
            )
            .await
        }

        /// Bytes random enough for chunk cut points.
        fn noise(length: usize) -> Vec<u8> {
            let mut state = 0x9e37_79b9_7f4a_7c15_u64;
            (0..length)
                .map(|_| {
                    state ^= state << 13;
                    state ^= state >> 7;
                    state ^= state << 17;
                    state.to_le_bytes()[0]
                })
                .collect()
        }

        #[tokio::test]
        async fn an_update_fetches_only_the_changed_chunks() {
            let new = noise(5 * 1024 * 1024);
            let running = start_with(new.clone()).await;
            let folder = tempfile::tempdir().unwrap();
            let mut old = new.clone();
            for byte in &mut old[2_600_000..2_600_100] {
                *byte ^= 0x5a;
            }
            let old_path = folder.path().join("installed/game.bin");
            std::fs::create_dir_all(old_path.parent().unwrap()).unwrap();
            std::fs::write(&old_path, &old).unwrap();
            let destination = folder.path().join("staging/game.bin");
            let patch = folder.path().join("staging.delta-part");

            let pool = crate::db::test_pool().await;
            let client = DepotClient::new(&running.url, KEY, Some(&running.fingerprint)).unwrap();
            let stop = AtomicBool::new(false);
            let ignore = |_: DownloadProgress| {};
            let transfer = Transfer::new(&ignore, &pool, &stop, 1, new.len() as i64, 0);
            let mut game = super::detail().game;
            game.id = GAME_ID.to_owned();
            game.build_id = BUILD_ID.to_owned();
            let file = file(&running.server);
            let outcome = delta_file(
                &client,
                &mut FileProgress::new(&transfer),
                &game,
                &file,
                &old_path,
                &destination,
                &patch,
            )
            .await
            .unwrap();
            assert!(matches!(outcome, Some(FileOutcome::Done)));
            assert_eq!(std::fs::read(&destination).unwrap(), new);
            let received = transfer.meter().received;
            assert!(received > 0);
            assert!(
                received < new.len() as u64 / 2,
                "fetched {received} of {}",
                new.len()
            );
            assert_eq!(transfer.meter().downloaded, new.len() as u64);
            let ranges = running.server.behaviour.ranges.lock().unwrap().clone();
            assert!(
                ranges
                    .iter()
                    .all(|range| range.as_deref().is_some_and(|range| !range.ends_with('-')))
            );
        }

        #[tokio::test]
        async fn a_download_waits_when_the_depot_is_busy() {
            let running = start().await;
            running
                .server
                .behaviour
                .busy_answers
                .store(2, Ordering::SeqCst);
            let folder = tempfile::tempdir().unwrap();
            let destination = folder.path().join("data/game.bin");
            let outcome = download(&running, &running.fingerprint, &destination)
                .await
                .unwrap();
            assert!(matches!(outcome, FileOutcome::Done));
            assert_eq!(std::fs::read(&destination).unwrap(), running.server.content);
        }

        #[tokio::test]
        async fn downloads_and_verifies_a_file() {
            let running = start().await;
            let folder = tempfile::tempdir().unwrap();
            let destination = folder.path().join("data/game.bin");
            let outcome = download(&running, &running.fingerprint, &destination)
                .await
                .unwrap();
            assert!(matches!(outcome, FileOutcome::Done));
            assert_eq!(std::fs::read(&destination).unwrap(), running.server.content);
            let builds = running.server.behaviour.builds.lock().unwrap().clone();
            assert_eq!(
                builds,
                vec![Some(BUILD_ID.to_owned())],
                "the download pins its build"
            );
        }

        fn peer(running: &Running) -> Lan {
            Lan::new(Some(LanSource::for_tests(
                &running.url,
                &running.fingerprint,
                LAN_TICKET,
            )))
        }

        #[tokio::test]
        async fn takes_files_from_a_lan_peer_first() {
            let depot = start().await;
            let neighbour = start().await;
            let folder = tempfile::tempdir().unwrap();
            let destination = folder.path().join("game.bin");
            let lan = peer(&neighbour);
            download_with(&depot, &depot.fingerprint, &destination, &lan)
                .await
                .unwrap();
            assert_eq!(std::fs::read(&destination).unwrap(), depot.server.content);
            assert_eq!(
                neighbour
                    .server
                    .behaviour
                    .lan_requests
                    .load(Ordering::SeqCst),
                1
            );
            assert!(
                depot.server.behaviour.ranges.lock().unwrap().is_empty(),
                "the Depot sent nothing"
            );
            assert!(lan.source().is_some(), "a good peer stays in use");
        }

        /// A game of `count` files with the server's content.
        fn game_of(running: &Running, count: usize) -> DepotGameDetail {
            let mut detail = super::detail();
            detail.game.id = GAME_ID.to_owned();
            detail.game.build_id = BUILD_ID.to_owned();
            detail.files = (0..count)
                .map(|index| DepotGameFile {
                    path: format!("data/{}/{index}.bin", index % 7),
                    ..file(&running.server)
                })
                .collect();
            detail
        }

        async fn fetch(
            running: &Running,
            detail: &DepotGameDetail,
            staging: &Path,
            stop: &AtomicBool,
            on_progress: ProgressSink<'_>,
        ) -> (CommandResult<FileOutcome>, u64) {
            let pool = crate::db::test_pool().await;
            let client = DepotClient::new(&running.url, KEY, Some(&running.fingerprint)).unwrap();
            let total = detail.files.iter().map(|file| file.size_bytes).sum();
            let transfer = Transfer::new(on_progress, &pool, stop, 1, total, 0);
            let source = GameSource {
                client: &client,
                lan: Lan::new(None),
                detail,
                staging,
                target: staging,
                installed: std::collections::HashMap::new(),
                is_update: false,
            };
            let result = fetch_files(&source, &transfer).await;
            let downloaded = transfer.meter().downloaded;
            (result, downloaded)
        }

        #[tokio::test]
        async fn fetches_several_files_at_once() {
            let running = start_with(noise(3000)).await;
            running
                .server
                .behaviour
                .delay_ms
                .store(20, Ordering::SeqCst);
            let detail = game_of(&running, 120);
            let folder = tempfile::tempdir().unwrap();
            let (result, downloaded) = fetch(
                &running,
                &detail,
                folder.path(),
                &AtomicBool::new(false),
                &|_| {},
            )
            .await;
            assert_eq!(result.unwrap(), FileOutcome::Done);
            assert_eq!(downloaded, 120 * 3000);
            for file in &detail.files {
                let written = std::fs::read(folder.path().join(&file.path)).unwrap();
                assert_eq!(written, running.server.content, "{}", file.path);
            }
            let behaviour = &running.server.behaviour;
            assert!(behaviour.most_at_once.load(Ordering::SeqCst) >= 4);
            assert_eq!(
                behaviour.ranges.lock().unwrap().len(),
                120,
                "each file once"
            );
        }

        #[tokio::test]
        async fn a_pause_stops_every_file_and_a_resume_finishes() {
            let running = start_with(noise(3000)).await;
            running
                .server
                .behaviour
                .delay_ms
                .store(60, Ordering::SeqCst);
            let detail = game_of(&running, 60);
            let folder = tempfile::tempdir().unwrap();
            let stop = AtomicBool::new(false);
            let last = Mutex::new(None);
            let keep = |progress: DownloadProgress| *last.lock().unwrap() = Some(progress);
            let pause = async {
                while running.server.behaviour.ranges.lock().unwrap().len() < 5 {
                    tokio::time::sleep(Duration::from_millis(5)).await;
                }
                stop.store(true, Ordering::SeqCst);
            };
            let ((result, downloaded), ()) =
                tokio::join!(fetch(&running, &detail, folder.path(), &stop, &keep), pause);
            assert_eq!(result.unwrap(), FileOutcome::Stopped);
            let asked = running.server.behaviour.ranges.lock().unwrap().len();
            assert!((1..60).contains(&asked), "{asked} files were asked for");
            assert_eq!(running.server.behaviour.answering.load(Ordering::SeqCst), 0);
            let shown = last.lock().unwrap().take().unwrap();
            assert_eq!(shown.status, DownloadStatus::Paused);
            assert_eq!(shown.downloaded_bytes, downloaded as i64);

            let go_on = AtomicBool::new(false);
            let (result, downloaded) =
                fetch(&running, &detail, folder.path(), &go_on, &|_| {}).await;
            assert_eq!(result.unwrap(), FileOutcome::Done);
            assert_eq!(downloaded, 60 * 3000);
            for file in &detail.files {
                let written = std::fs::read(folder.path().join(&file.path)).unwrap();
                assert_eq!(written, running.server.content, "{}", file.path);
            }
        }

        #[tokio::test]
        async fn one_missing_file_ends_the_download_with_its_reason() {
            let running = start_with(noise(3000)).await;
            running
                .server
                .behaviour
                .delay_ms
                .store(20, Ordering::SeqCst);
            let detail = game_of(&running, 200);
            let missing = detail.files[3].path.clone();
            running
                .server
                .behaviour
                .missing
                .lock()
                .unwrap()
                .insert(missing);
            let folder = tempfile::tempdir().unwrap();
            let (result, _) = fetch(
                &running,
                &detail,
                folder.path(),
                &AtomicBool::new(false),
                &|_| {},
            )
            .await;
            assert_eq!(result.unwrap_err().code, ErrorCode::NotFound);
            let asked = running.server.behaviour.ranges.lock().unwrap().len();
            assert!(asked < 100, "it goes on after a failure: {asked} files");
        }

        #[tokio::test]
        async fn a_busy_depot_slows_every_file_down_and_loses_none() {
            let running = start_with(noise(3000)).await;
            running
                .server
                .behaviour
                .busy_answers
                .store(6, Ordering::SeqCst);
            let detail = game_of(&running, 40);
            let folder = tempfile::tempdir().unwrap();
            let (result, downloaded) = fetch(
                &running,
                &detail,
                folder.path(),
                &AtomicBool::new(false),
                &|_| {},
            )
            .await;
            assert_eq!(result.unwrap(), FileOutcome::Done);
            assert_eq!(downloaded, 40 * 3000);
        }

        #[tokio::test]
        async fn an_unsafe_path_stops_before_anything_is_fetched() {
            let running = start_with(noise(3000)).await;
            let mut detail = game_of(&running, 5);
            detail.files[4].path = "../outside.bin".to_owned();
            let folder = tempfile::tempdir().unwrap();
            let (result, _) = fetch(
                &running,
                &detail,
                folder.path(),
                &AtomicBool::new(false),
                &|_| {},
            )
            .await;
            assert_eq!(result.unwrap_err().code, ErrorCode::InvalidInput);
            assert!(running.server.behaviour.ranges.lock().unwrap().is_empty());
        }

        #[tokio::test]
        async fn a_peer_that_sends_a_damaged_file_is_dropped() {
            let depot = start().await;
            let neighbour = start().await;
            neighbour
                .server
                .behaviour
                .corrupt_answers
                .store(usize::MAX, Ordering::SeqCst);
            let folder = tempfile::tempdir().unwrap();
            let destination = folder.path().join("game.bin");
            let lan = peer(&neighbour);
            download_with(&depot, &depot.fingerprint, &destination, &lan)
                .await
                .unwrap();
            assert_eq!(std::fs::read(&destination).unwrap(), depot.server.content);
            assert!(lan.source().is_none(), "the Depot serves the rest");
            assert_eq!(depot.server.behaviour.ranges.lock().unwrap().len(), 1);
        }

        #[tokio::test]
        async fn resumes_from_a_partial_file() {
            let running = start().await;
            let folder = tempfile::tempdir().unwrap();
            let destination = folder.path().join("game.bin");
            std::fs::write(&destination, &running.server.content[..1000]).unwrap();
            download(&running, &running.fingerprint, &destination)
                .await
                .unwrap();
            assert_eq!(std::fs::read(&destination).unwrap(), running.server.content);
            let ranges = running.server.behaviour.ranges.lock().unwrap().clone();
            assert_eq!(ranges, vec![Some("bytes=1000-".to_owned())]);
        }

        #[tokio::test]
        async fn a_complete_file_is_only_verified() {
            let running = start().await;
            let folder = tempfile::tempdir().unwrap();
            let destination = folder.path().join("game.bin");
            std::fs::write(&destination, &running.server.content).unwrap();
            download(&running, &running.fingerprint, &destination)
                .await
                .unwrap();
            assert!(running.server.behaviour.ranges.lock().unwrap().is_empty());
        }

        #[tokio::test]
        async fn restarts_when_the_server_ignores_the_range() {
            let running = start().await;
            running
                .server
                .behaviour
                .is_range_ignored
                .store(true, Ordering::SeqCst);
            let folder = tempfile::tempdir().unwrap();
            let destination = folder.path().join("game.bin");
            std::fs::write(&destination, &running.server.content[..1000]).unwrap();
            download(&running, &running.fingerprint, &destination)
                .await
                .unwrap();
            assert_eq!(std::fs::read(&destination).unwrap(), running.server.content);
        }

        #[tokio::test]
        async fn downloads_a_damaged_file_once_more() {
            let running = start().await;
            running
                .server
                .behaviour
                .corrupt_answers
                .store(1, Ordering::SeqCst);
            let folder = tempfile::tempdir().unwrap();
            let destination = folder.path().join("game.bin");
            download(&running, &running.fingerprint, &destination)
                .await
                .unwrap();
            assert_eq!(std::fs::read(&destination).unwrap(), running.server.content);
            assert_eq!(running.server.behaviour.ranges.lock().unwrap().len(), 2);
        }

        #[tokio::test]
        async fn fails_when_the_file_stays_damaged() {
            let running = start().await;
            running
                .server
                .behaviour
                .corrupt_answers
                .store(5, Ordering::SeqCst);
            let folder = tempfile::tempdir().unwrap();
            let destination = folder.path().join("game.bin");
            let error = download(&running, &running.fingerprint, &destination)
                .await
                .err()
                .unwrap();
            assert_eq!(error.code, ErrorCode::ChecksumMismatch);
            assert!(!destination.exists(), "a damaged file is never kept");
        }

        #[tokio::test]
        async fn refuses_a_server_with_another_certificate() {
            let running = start().await;
            let folder = tempfile::tempdir().unwrap();
            let destination = folder.path().join("game.bin");
            let other = "0".repeat(64);
            let error = download(&running, &other, &destination)
                .await
                .err()
                .unwrap();
            assert_eq!(error.code, ErrorCode::Network);
            assert!(running.server.behaviour.ranges.lock().unwrap().is_empty());
            assert!(!destination.exists());
        }
    }
}
