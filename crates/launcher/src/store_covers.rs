//! Portrait covers of store games that are not in the catalog, fetched when
//! a page shows them. They have a folder of their own with a size limit, so
//! making room never touches art of the library, the wishlist or the catalog.

use std::collections::{BTreeSet, HashMap};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU32, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, SystemTime};

use patina_metadata::steam_store;

use crate::error::{CommandError, CommandResult, ErrorCode};
use crate::state::AppState;
use crate::store_reader::StoreReader;

const FOLDER: &str = "store-covers";
const MAX_COVER_BYTES: u64 = 3 * 1024 * 1024;
const MAX_FOLDER_BYTES: u64 = 400 * 1024 * 1024;
/// Making room goes this far under the limit, so it does not run each time.
const FOLDER_BYTES_AFTER_CLEANING: u64 = 320 * 1024 * 1024;
const CLEAN_EVERY: u32 = 40;
const DOWNLOADS_AT_ONCE: usize = 6;
/// A cover shown this recently may still be on an open page.
const IN_USE_FOR: Duration = Duration::from_secs(60 * 60);
/// Its date is renewed this long before that, not each time it is shown.
const RENEWED_AFTER: Duration = Duration::from_secs(20 * 60);
/// Addresses are small; this is a few megabytes.
const MAX_KNOWN_ADDRESSES: usize = 20_000;

pub struct CoverControl {
    /// Cover addresses by app id. `None`: the store has none.
    addresses: Mutex<HashMap<u64, Option<String>>>,
    /// Apps whose address the next lookup asks for, all in one call.
    wanted: Mutex<BTreeSet<u64>>,
    lookup: tokio::sync::Mutex<()>,
    downloads: tokio::sync::Semaphore,
    in_flight: Mutex<HashMap<u64, Arc<tokio::sync::Mutex<()>>>>,
    downloaded: AtomicU32,
}

impl Default for CoverControl {
    fn default() -> Self {
        Self {
            addresses: Mutex::default(),
            wanted: Mutex::default(),
            lookup: tokio::sync::Mutex::default(),
            downloads: tokio::sync::Semaphore::new(DOWNLOADS_AT_ONCE),
            in_flight: Mutex::default(),
            downloaded: AtomicU32::new(0),
        }
    }
}

impl CoverControl {
    pub fn remember(&self, app_id: u64, address: Option<String>) {
        let mut addresses = self.addresses.lock().expect("cover lock is never poisoned");
        if addresses.len() >= MAX_KNOWN_ADDRESSES {
            addresses.clear();
        }
        addresses.insert(app_id, address);
    }

    fn known(&self, app_id: u64) -> Option<Option<String>> {
        let addresses = self.addresses.lock().expect("cover lock is never poisoned");
        addresses.get(&app_id).cloned()
    }
}

pub fn folder(data_dir: &Path) -> PathBuf {
    data_dir.join(FOLDER)
}

fn file(data_dir: &Path, app_id: u64) -> PathBuf {
    folder(data_dir).join(format!("{app_id}.jpg"))
}

/// The saved cover of a store game, if there is one.
pub async fn saved(data_dir: &Path, app_id: u64) -> Option<String> {
    let path = file(data_dir, app_id);
    let is_there = tokio::fs::try_exists(&path).await.unwrap_or(false);
    is_there.then(|| path.display().to_string())
}

/// The local path of a store game's cover, downloaded when it is missing.
/// `None` when the store has no cover for it.
pub async fn cover(state: &AppState, catalog_id: &str) -> CommandResult<Option<String>> {
    let row = sqlx::query!(
        "SELECT cover_path, sharp_cover_path FROM catalog_games WHERE id = ?",
        catalog_id
    )
    .fetch_optional(&state.pool)
    .await?;
    let is_sharp = crate::db::load_settings(&state.pool).await?.sharp_pictures;
    if let Some(row) = row
        && let Some(path) = row.sharp_cover_path.filter(|_| is_sharp).or(row.cover_path)
        && tokio::fs::try_exists(&path).await.unwrap_or(false)
    {
        return Ok(Some(path));
    }
    let Some(app_id) = crate::catalog::steam_app_id(catalog_id) else {
        // Only Steam's games have covers to fetch.
        return Ok(None);
    };
    let reader = state.store_reader();
    fetch(&reader, &state.paths.data_dir, app_id).await
}

pub async fn fetch(
    reader: &StoreReader<'_>,
    data_dir: &Path,
    app_id: u64,
) -> CommandResult<Option<String>> {
    let control = &reader.control.covers;
    let lock = {
        let mut locks = control
            .in_flight
            .lock()
            .expect("cover lock is never poisoned");
        locks.retain(|_, lock| Arc::strong_count(lock) > 1);
        locks.entry(app_id).or_default().clone()
    };
    let _guard = lock.lock().await;
    let path = file(data_dir, app_id);
    if tokio::fs::try_exists(&path).await? {
        mark_used(vec![path.clone()]).await;
        return Ok(Some(path.display().to_string()));
    }
    let Some(address) = address(reader, app_id).await? else {
        return Ok(None);
    };
    let _turn = control
        .downloads
        .acquire()
        .await
        .map_err(|_| CommandError::new(ErrorCode::Internal, "cover downloads are closed"))?;
    if !crate::http::download_to(reader.http, &address, &path, MAX_COVER_BYTES, |_, _| {}).await? {
        control.remember(app_id, None);
        return Ok(None);
    }
    if !is_picture(path.clone()).await? {
        tokio::fs::remove_file(&path).await?;
        control.remember(app_id, None);
        return Ok(None);
    }
    if control.downloaded.fetch_add(1, Ordering::Relaxed) % CLEAN_EVERY == CLEAN_EVERY - 1 {
        let folder = folder(data_dir);
        tokio::task::spawn_blocking(move || {
            make_room(&folder, MAX_FOLDER_BYTES, FOLDER_BYTES_AFTER_CLEANING)
        })
        .await??;
    }
    Ok(Some(path.display().to_string()))
}

/// Where a cover is, from what the lists said, else from the store. Games
/// asked for at the same time share one call.
async fn address(reader: &StoreReader<'_>, app_id: u64) -> CommandResult<Option<String>> {
    let control = &reader.control.covers;
    if let Some(known) = control.known(app_id) {
        return Ok(known);
    }
    if let Some(address) = reader
        .saved_game(app_id)
        .await?
        .and_then(|game| game.cover_url)
    {
        control.remember(app_id, Some(address.clone()));
        return Ok(Some(address));
    }
    let wanted = || control.wanted.lock().expect("cover lock is never poisoned");
    wanted().insert(app_id);
    let _guard = control.lookup.lock().await;
    if let Some(known) = control.known(app_id) {
        return Ok(known);
    }
    let mut batch: Vec<u64> = vec![app_id];
    {
        let mut wanted = wanted();
        wanted.remove(&app_id);
        while batch.len() < steam_store::ASSETS_BATCH
            && let Some(id) = wanted.pop_first()
        {
            batch.push(id);
        }
    }
    let names: Vec<String> = batch.iter().map(u64::to_string).collect();
    let names: Vec<&str> = names.iter().map(String::as_str).collect();
    let body = reader.assets(&names).await?;
    let mut assets = steam_store::parse_assets(&body)?;
    for id in &batch {
        let address = assets
            .remove(&id.to_string())
            .and_then(|assets| assets.cover_url);
        control.remember(*id, address);
    }
    Ok(control.known(app_id).flatten())
}

/// The least recently used covers go first, and the file's date says when.
pub async fn mark_used(paths: Vec<PathBuf>) {
    let marked = tokio::task::spawn_blocking(move || {
        paths
            .iter()
            .try_for_each(|path| renew_date(path, SystemTime::now()))
    })
    .await;
    if !matches!(marked, Ok(Ok(()))) {
        tracing::debug!(?marked, "could not note that a cover was used");
    }
}

fn renew_date(path: &Path, now: SystemTime) -> std::io::Result<()> {
    if !is_older_than(std::fs::metadata(path)?.modified()?, RENEWED_AFTER, now) {
        return Ok(());
    }
    std::fs::File::options()
        .write(true)
        .open(path)?
        .set_modified(now)
}

/// A date in the future, after the clock was set back, is not old.
fn is_older_than(date: SystemTime, age: Duration, now: SystemTime) -> bool {
    now.duration_since(date).is_ok_and(|passed| passed > age)
}

/// A picture taller than wide, by its header.
async fn is_picture(path: PathBuf) -> CommandResult<bool> {
    let size = tokio::task::spawn_blocking(move || imagesize::size(path)).await?;
    Ok(size.is_ok_and(|size| size.height > size.width))
}

/// Removes the least recently used covers once the folder is over `limit`,
/// but none that may be on screen.
fn make_room(folder: &Path, limit: u64, goal: u64) -> std::io::Result<()> {
    let mut files = Vec::new();
    for entry in std::fs::read_dir(folder)? {
        let entry = entry?;
        let metadata = entry.metadata()?;
        if metadata.is_file() {
            files.push((metadata.modified()?, metadata.len(), entry.path()));
        }
    }
    let mut total: u64 = files.iter().map(|(_, bytes, _)| bytes).sum();
    if total <= limit {
        return Ok(());
    }
    files.sort();
    let now = SystemTime::now();
    for (date, bytes, path) in files {
        if total <= goal || !is_older_than(date, IN_USE_FOR, now) {
            break;
        }
        std::fs::remove_file(path)?;
        total -= bytes;
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use std::time::Duration;

    use super::*;

    #[test]
    fn making_room_removes_the_least_recently_used() {
        let folder = tempfile::tempdir().expect("folder");
        let now = SystemTime::now();
        for (name, hours) in [("old", 30), ("middle", 20), ("new", 10)] {
            let path = folder.path().join(name);
            std::fs::write(&path, [0; 10]).expect("write");
            let file = std::fs::File::options()
                .write(true)
                .open(&path)
                .expect("open");
            file.set_modified(now - Duration::from_secs(hours * 60 * 60))
                .expect("date");
        }
        let names = || {
            let mut names: Vec<String> = std::fs::read_dir(folder.path())
                .expect("read")
                .map(|entry| entry.expect("entry").file_name().display().to_string())
                .collect();
            names.sort();
            names
        };
        make_room(folder.path(), 30, 10).expect("under the limit");
        assert_eq!(names().len(), 3);
        make_room(folder.path(), 25, 20).expect("room");
        assert_eq!(names(), ["middle", "new"]);

        // A page shows "middle" again: "new" is now the one left alone longest.
        renew_date(&folder.path().join("middle"), now).expect("renew");
        make_room(folder.path(), 15, 10).expect("room");
        assert_eq!(names(), ["middle"]);
        make_room(folder.path(), 5, 0).expect("room");
        assert_eq!(names(), ["middle"], "what is on screen stays");
    }

    #[tokio::test]
    async fn only_a_tall_picture_is_a_cover() {
        let folder = tempfile::tempdir().expect("folder");
        let path = folder.path().join("a.jpg");
        std::fs::write(&path, "<html>").expect("write");
        assert!(!is_picture(path.clone()).await.expect("reads"));
        let mut bytes = b"\x89PNG\r\n\x1a\n\x00\x00\x00\x0dIHDR".to_vec();
        bytes.extend(300_u32.to_be_bytes());
        bytes.extend(450_u32.to_be_bytes());
        bytes.extend([8, 6, 0, 0, 0]);
        std::fs::write(&path, bytes).expect("write");
        assert!(is_picture(path).await.expect("reads"));
    }
}
