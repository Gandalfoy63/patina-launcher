//! A series' games beyond the library (section 8.16): IGDB's list for the
//! collection or franchise a library game belongs to, through the Depot or
//! the person's own IGDB keys. Kept in memory for a day; nothing is stored.

use std::collections::HashMap;
use std::sync::{LazyLock, Mutex};
use std::time::{Duration, Instant};

use patina_core::platform::Platform;
use patina_core::sources::Service;
use patina_metadata::igdb;
use serde::Serialize;
use ts_rs::TS;

use crate::error::{CommandError, CommandResult, ErrorCode};
use crate::sources::Sources;
use crate::state::AppState;

const CACHE_FOR: Duration = Duration::from_secs(24 * 60 * 60);
const MAX_NAME_CHARS: usize = 200;
const MAX_CACHED_SERIES: usize = 200;

#[derive(Debug, Clone, Serialize, TS)]
#[ts(export)]
pub struct SeriesStoreGame {
    #[ts(type = "number")]
    pub igdb_id: u64,
    pub title: String,
    pub release_year: Option<i32>,
    pub platforms: Vec<Platform>,
    pub page_url: Option<String>,
}

#[derive(Debug, Clone, Serialize, TS)]
#[serde(tag = "status", rename_all = "snake_case")]
#[ts(export)]
pub enum SeriesCatalog {
    /// No IGDB keys, on the Depot or in Settings, Metadata.
    NotConfigured,
    /// IGDB did not answer; the library's games still show.
    Unavailable,
    Found {
        games: Vec<SeriesStoreGame>,
    },
}

/// When each series was fetched, and its games.
type SeriesCache = HashMap<String, (Instant, Vec<SeriesStoreGame>)>;

static CACHE: LazyLock<Mutex<SeriesCache>> = LazyLock::new(|| Mutex::new(HashMap::new()));

fn cached(name: &str) -> Option<Vec<SeriesStoreGame>> {
    let cache = CACHE.lock().expect("series cache lock is never poisoned");
    cache
        .get(name)
        .filter(|(fetched_at, _)| fetched_at.elapsed() < CACHE_FOR)
        .map(|(_, games)| games.clone())
}

fn remember(name: &str, games: &[SeriesStoreGame]) {
    let mut cache = CACHE.lock().expect("series cache lock is never poisoned");
    cache.retain(|_, (fetched_at, _)| fetched_at.elapsed() < CACHE_FOR);
    if cache.len() >= MAX_CACHED_SERIES {
        cache.clear();
    }
    cache.insert(name.to_owned(), (Instant::now(), games.to_vec()));
}

/// IGDB's games for the series named `name`, oldest first.
pub async fn games(state: &AppState, name: &str) -> CommandResult<SeriesCatalog> {
    let name = name.trim();
    let is_valid = !name.is_empty()
        && name.chars().count() <= MAX_NAME_CHARS
        && !name.chars().any(char::is_control);
    if !is_valid {
        return Err(CommandError::new(
            ErrorCode::InvalidInput,
            "that is not a series name",
        ));
    }
    if let Some(games) = cached(name) {
        return Ok(SeriesCatalog::Found { games });
    }
    let sources = Sources::load(state).await?;
    if !sources.has(Service::Igdb) {
        return Ok(SeriesCatalog::NotConfigured);
    }
    let entries = match igdb::series(&sources, name).await {
        Ok(entries) => entries,
        Err(error) => {
            tracing::info!(?error, "IGDB did not list the series");
            return Ok(SeriesCatalog::Unavailable);
        }
    };
    let games: Vec<SeriesStoreGame> = entries
        .into_iter()
        .map(|entry| SeriesStoreGame {
            igdb_id: entry.igdb_id,
            title: entry.title,
            release_year: entry.release_year,
            platforms: entry.platforms,
            page_url: entry.page_url,
        })
        .collect();
    remember(name, &games);
    Ok(SeriesCatalog::Found { games })
}
