//! A series' games beyond the library (section 8.16): IGDB's list for the
//! collection or franchise a library game belongs to, with the person's
//! own IGDB keys. Kept in memory for a day; nothing is stored.

use std::collections::HashMap;
use std::sync::{LazyLock, Mutex};
use std::time::{Duration, Instant};

use patina_core::platform::Platform;
use patina_metadata::igdb;
use serde::Serialize;
use ts_rs::TS;

use crate::error::{CommandError, CommandResult, ErrorCode};
use crate::secrets;
use crate::state::AppState;

const CACHE_FOR: Duration = Duration::from_secs(24 * 60 * 60);
/// A token is renewed this long before IGDB says it ends.
const TOKEN_MARGIN: Duration = Duration::from_secs(60 * 60);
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
    /// No IGDB keys in Settings, Metadata.
    NotConfigured,
    /// IGDB did not answer; the library's games still show.
    Unavailable,
    Found {
        games: Vec<SeriesStoreGame>,
    },
}

struct CachedToken {
    token: String,
    valid_until: Instant,
}

static TOKEN: LazyLock<Mutex<Option<CachedToken>>> = LazyLock::new(|| Mutex::new(None));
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

async fn token(state: &AppState, client_id: &str, client_secret: &str) -> CommandResult<String> {
    if let Some(cached) = TOKEN
        .lock()
        .expect("token lock is never poisoned")
        .as_ref()
        .filter(|cached| Instant::now() < cached.valid_until)
    {
        return Ok(cached.token.clone());
    }
    let fresh = igdb::fetch_token(&state.http, client_id, client_secret).await?;
    let lasts = Duration::from_secs(fresh.expires_in).saturating_sub(TOKEN_MARGIN);
    *TOKEN.lock().expect("token lock is never poisoned") = Some(CachedToken {
        token: fresh.access_token.clone(),
        valid_until: Instant::now() + lasts,
    });
    Ok(fresh.access_token)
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
    let keys = tokio::task::spawn_blocking(secrets::metadata_keys).await?;
    let Some((client_id, client_secret)) = keys.igdb else {
        return Ok(SeriesCatalog::NotConfigured);
    };
    let answer = async {
        let token = token(state, &client_id, &client_secret).await?;
        let body = igdb::search(&state.http, &client_id, &token, &igdb::series_query(name)).await?;
        Ok::<_, CommandError>(igdb::parse_series(&body)?)
    }
    .await;
    let entries = match answer {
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
