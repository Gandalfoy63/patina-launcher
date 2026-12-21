//! The game page's community section: links to where people talk about a
//! game, Steam news and patch notes, and how well it runs in its emulator
//! (PCSX2's public list and reports from people on the Depot).

use std::collections::HashMap;
use std::path::PathBuf;
use std::sync::{Arc, OnceLock};
use std::time::{Duration, SystemTime};

use futures_util::StreamExt;
use patina_core::compat::{CompatRating, CompatReportUpdate, GameCompatibility};
use patina_core::game::Store;
use patina_core::platform::Platform;
use patina_core::social::PresenceGame;
use patina_emulators::compat_list::{
    MAX_GAME_INDEX_BYTES, PCSX2_GAME_INDEX_URL, parse_pcsx2_game_index,
};
use patina_metadata::steam_news::{self, NewsItem, is_app_id};
use serde::Serialize;
use tokio::io::AsyncWriteExt;
use ts_rs::TS;

use crate::db::now_seconds;
use crate::error::{CommandError, CommandResult, ErrorCode};
use crate::state::AppState;

const NEWS_CACHE_SECONDS: i64 = 6 * 60 * 60;
const GAME_INDEX_MAX_AGE: Duration = Duration::from_secs(7 * 24 * 60 * 60);
const GAME_INDEX_FILE: &str = "cache/pcsx2-game-index.yaml";
const STEAM_COMMUNITY_URL: &str = "https://steamcommunity.com/app/";
const PCGAMINGWIKI_APP_URL: &str = "https://www.pcgamingwiki.com/api/appid.php?appid=";
const PCGAMINGWIKI_SEARCH_URL: &str = "https://www.pcgamingwiki.com/w/index.php?search=";
const REDDIT_SEARCH_URL: &str = "https://www.reddit.com/search/?type=communities&q=";
const MOD_IO_SEARCH_URL: &str = "https://mod.io/search?q=";

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, TS)]
#[serde(rename_all = "snake_case")]
#[ts(export)]
pub enum CommunityLinkKind {
    Website,
    PcGamingWiki,
    SteamCommunity,
    /// A search for the game's subreddit.
    Reddit,
    /// A search on mod.io.
    ModIo,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, TS)]
#[ts(export)]
pub struct CommunityLink {
    pub kind: CommunityLinkKind,
    pub url: String,
}

#[derive(Debug, Clone, Serialize, TS)]
#[ts(export)]
pub struct GameNews {
    pub title: String,
    pub url: String,
    pub source: String,
    #[ts(type = "number")]
    pub published_at: i64,
    pub is_patch_notes: bool,
}

#[derive(Debug, Clone, Serialize, TS)]
#[ts(export)]
pub struct GameCommunity {
    pub links: Vec<CommunityLink>,
    pub news: Vec<GameNews>,
    /// Steam could not be reached; the links still work.
    pub is_news_unavailable: bool,
}

#[derive(Debug, Clone, Serialize, TS)]
#[ts(export)]
pub struct EmulatorCompatibility {
    /// The emulator the game runs in, when one is set up for its platform.
    pub emulator_id: Option<String>,
    /// PCSX2's rating for the disc, 1 (nothing boots) to 6 (perfect).
    pub pcsx2_rating: Option<u8>,
    /// Reports from people on the Depot; `None` without a linked Depot.
    pub depot: Option<GameCompatibility>,
    pub is_depot_unavailable: bool,
}

fn percent_encode(text: &str) -> String {
    crate::depot::percent_encode(text)
}

struct GameFacts {
    game: PresenceGame,
    platform: Platform,
    steam_app_id: Option<String>,
    serial: Option<String>,
}

async fn facts(state: &AppState, game_id: &str) -> CommandResult<GameFacts> {
    let row = sqlx::query!(
        "SELECT merge_key, title, platform FROM games WHERE id = ?",
        game_id
    )
    .fetch_optional(&state.pool)
    .await?
    .ok_or_else(|| CommandError::not_found("game"))?;
    let sources = sqlx::query!(
        "SELECT store, external_id, serial FROM game_sources WHERE game_id = ?",
        game_id
    )
    .fetch_all(&state.pool)
    .await?;
    let steam = Store::Steam.id();
    Ok(GameFacts {
        steam_app_id: sources
            .iter()
            .find(|source| source.store == steam && is_app_id(&source.external_id))
            .map(|source| source.external_id.clone()),
        serial: sources.iter().find_map(|source| source.serial.clone()),
        platform: Platform::from_folder(&row.platform).unwrap_or(Platform::Pc),
        game: PresenceGame {
            game_key: row.merge_key,
            title: row.title,
            platform: row.platform,
        },
    })
}

/// Links that need no lookup. Searches are used where no site maps a
/// game id to its page.
pub fn links(
    title: &str,
    platform: Platform,
    steam_app_id: Option<&str>,
    website: Option<&str>,
) -> Vec<CommunityLink> {
    let query = percent_encode(title);
    let mut links = Vec::new();
    if let Some(website) = website.filter(|website| steam_news::is_web_url(website)) {
        links.push(CommunityLink {
            kind: CommunityLinkKind::Website,
            url: website.to_owned(),
        });
    }
    if platform == Platform::Pc {
        let wiki = match steam_app_id {
            Some(app_id) => format!("{PCGAMINGWIKI_APP_URL}{app_id}"),
            None => format!("{PCGAMINGWIKI_SEARCH_URL}{query}"),
        };
        links.push(CommunityLink {
            kind: CommunityLinkKind::PcGamingWiki,
            url: wiki,
        });
    }
    if let Some(app_id) = steam_app_id {
        links.push(CommunityLink {
            kind: CommunityLinkKind::SteamCommunity,
            url: format!("{STEAM_COMMUNITY_URL}{app_id}"),
        });
    }
    links.push(CommunityLink {
        kind: CommunityLinkKind::Reddit,
        url: format!("{REDDIT_SEARCH_URL}{query}"),
    });
    if platform == Platform::Pc {
        links.push(CommunityLink {
            kind: CommunityLinkKind::ModIo,
            url: format!("{MOD_IO_SEARCH_URL}{query}"),
        });
    }
    links
}

/// News and website from the cache, refreshed from Steam when stale.
async fn steam_news_and_website(
    state: &AppState,
    game_id: &str,
    app_id: &str,
) -> CommandResult<(Vec<NewsItem>, Option<String>)> {
    let cached = sqlx::query!(
        "SELECT website, news, fetched_at FROM community_cache WHERE game_id = ?",
        game_id
    )
    .fetch_optional(&state.pool)
    .await?;
    if let Some(cached) = &cached
        && now_seconds() - cached.fetched_at < NEWS_CACHE_SECONDS
    {
        return Ok((
            serde_json::from_str(&cached.news).unwrap_or_default(),
            cached.website.clone(),
        ));
    }
    let (news, website) = tokio::join!(
        steam_news::fetch_news(&state.http, app_id),
        steam_news::fetch_website(&state.http, app_id)
    );
    let news = steam_news::parse_news(&news?)?;
    // The website is extra: news without it is still worth showing.
    let website = match website.map(|body| steam_news::parse_website(app_id, &body)) {
        Ok(Ok(website)) => website,
        Ok(Err(error)) | Err(error) => {
            tracing::debug!(%error, "no website from the Steam store");
            None
        }
    };
    let stored = serde_json::to_string(&news).expect("news serializes");
    let now = now_seconds();
    sqlx::query!(
        "INSERT INTO community_cache (game_id, website, news, fetched_at) VALUES (?, ?, ?, ?)
         ON CONFLICT (game_id) DO UPDATE SET website = excluded.website, news = excluded.news,
             fetched_at = excluded.fetched_at",
        game_id,
        website,
        stored,
        now
    )
    .execute(&state.pool)
    .await?;
    Ok((news, website))
}

pub async fn community(state: &AppState, game_id: &str) -> CommandResult<GameCommunity> {
    let facts = facts(state, game_id).await?;
    let Some(app_id) = facts.steam_app_id.as_deref() else {
        return Ok(GameCommunity {
            links: links(&facts.game.title, facts.platform, None, None),
            news: Vec::new(),
            is_news_unavailable: false,
        });
    };
    let (news, website, is_news_unavailable) =
        match steam_news_and_website(state, game_id, app_id).await {
            Ok((news, website)) => (news, website, false),
            Err(error) => {
                tracing::info!(?error, "could not get Steam news");
                (Vec::new(), None, true)
            }
        };
    Ok(GameCommunity {
        links: links(
            &facts.game.title,
            facts.platform,
            Some(app_id),
            website.as_deref(),
        ),
        news: news
            .into_iter()
            .map(|item| GameNews {
                title: item.title,
                url: item.url,
                source: item.source,
                published_at: item.published_at,
                is_patch_notes: item.is_patch_notes,
            })
            .collect(),
        is_news_unavailable,
    })
}

type Ratings = Arc<HashMap<String, u8>>;

fn game_index_cache() -> &'static tokio::sync::Mutex<Option<(SystemTime, Ratings)>> {
    static CACHE: OnceLock<tokio::sync::Mutex<Option<(SystemTime, Ratings)>>> = OnceLock::new();
    CACHE.get_or_init(|| tokio::sync::Mutex::new(None))
}

fn is_fresh(modified: SystemTime) -> bool {
    modified.elapsed().is_ok_and(|age| age < GAME_INDEX_MAX_AGE)
}

/// Downloads PCSX2's database next to the file it replaces, then swaps it in.
async fn download_game_index(state: &AppState, path: &PathBuf) -> CommandResult<()> {
    let response = state
        .http
        .get(PCSX2_GAME_INDEX_URL)
        .send()
        .await?
        .error_for_status()?;
    if response
        .content_length()
        .is_some_and(|length| length > MAX_GAME_INDEX_BYTES)
    {
        return Err(CommandError::new(
            ErrorCode::Network,
            "the PCSX2 list is too large",
        ));
    }
    if let Some(folder) = path.parent() {
        tokio::fs::create_dir_all(folder).await?;
    }
    let partial = path.with_extension("part");
    let mut file = tokio::fs::File::create(&partial).await?;
    let mut received = 0_u64;
    let mut stream = response.bytes_stream();
    while let Some(bytes) = stream.next().await {
        let bytes = bytes?;
        received += bytes.len() as u64;
        if received > MAX_GAME_INDEX_BYTES {
            drop(file);
            let _ = tokio::fs::remove_file(&partial).await;
            return Err(CommandError::new(
                ErrorCode::Network,
                "the PCSX2 list is too large",
            ));
        }
        file.write_all(&bytes).await?;
    }
    file.flush().await?;
    drop(file);
    tokio::fs::rename(&partial, path).await?;
    Ok(())
}

/// PCSX2's ratings, from memory, the file a week old at most, or a download.
/// A failed download falls back to an older file.
async fn pcsx2_ratings(state: &AppState) -> CommandResult<Ratings> {
    let mut cache = game_index_cache().lock().await;
    if let Some((loaded_at, ratings)) = cache.as_ref()
        && is_fresh(*loaded_at)
    {
        return Ok(ratings.clone());
    }
    let path = state.paths.data_dir.join(GAME_INDEX_FILE);
    let modified = tokio::fs::metadata(&path)
        .await
        .and_then(|meta| meta.modified())
        .ok();
    if modified.is_none_or(|modified| !is_fresh(modified))
        && let Err(error) = download_game_index(state, &path).await
    {
        if modified.is_none() {
            return Err(error);
        }
        tracing::info!(
            ?error,
            "could not refresh the PCSX2 list, using the older copy"
        );
    }
    let text = tokio::fs::read_to_string(&path).await?;
    let ratings =
        Arc::new(tokio::task::spawn_blocking(move || parse_pcsx2_game_index(&text)).await?);
    *cache = Some((SystemTime::now(), ratings.clone()));
    Ok(ratings)
}

async fn emulator_id(state: &AppState, game_id: &str) -> Option<String> {
    let options = crate::library::load_launch_options(&state.pool, game_id)
        .await
        .ok()?;
    crate::launch::game_emulator(state, game_id, &options)
        .await
        .ok()
        .map(|(emulator, _)| emulator.id.to_owned())
}

pub async fn compatibility(
    state: &AppState,
    game_id: &str,
) -> CommandResult<EmulatorCompatibility> {
    let facts = facts(state, game_id).await?;
    let emulator_id = emulator_id(state, game_id).await;
    let pcsx2_rating = match facts
        .serial
        .as_deref()
        .filter(|_| facts.platform == Platform::Ps2)
    {
        Some(serial) => match pcsx2_ratings(state).await {
            Ok(ratings) => ratings.get(serial).copied(),
            Err(error) => {
                tracing::info!(?error, "no PCSX2 compatibility list");
                None
            }
        },
        None => None,
    };
    let is_linked = crate::depot::status(&state.pool, &state.profile_id())
        .await
        .is_ok_and(|status| status.is_linked);
    let (depot, is_depot_unavailable) = if is_linked {
        match crate::depot::client(state)
            .await?
            .compatibility(&facts.game.game_key)
            .await
        {
            Ok(reports) => (Some(reports), false),
            Err(error) => {
                tracing::info!(?error, "could not get compatibility reports");
                (None, true)
            }
        }
    } else {
        (None, false)
    };
    Ok(EmulatorCompatibility {
        emulator_id,
        pcsx2_rating,
        depot,
        is_depot_unavailable,
    })
}

/// Reports how the game runs in the emulator it is set up with.
pub async fn save_report(
    state: &AppState,
    game_id: &str,
    rating: CompatRating,
    note: String,
) -> CommandResult<()> {
    let facts = facts(state, game_id).await?;
    let emulator_id = emulator_id(state, game_id).await.ok_or_else(|| {
        CommandError::new(ErrorCode::EmulatorMissing, "no emulator for this game")
    })?;
    let report = CompatReportUpdate {
        game: facts.game,
        emulator_id,
        rating,
        note,
    };
    if !patina_core::compat::is_valid_report(&report) {
        return Err(CommandError::new(
            ErrorCode::InvalidInput,
            "the note is too long",
        ));
    }
    crate::depot::client(state)
        .await?
        .save_compat_report(&report)
        .await
}

pub async fn delete_report(
    state: &AppState,
    game_id: &str,
    emulator_id: &str,
) -> CommandResult<()> {
    let facts = facts(state, game_id).await?;
    crate::depot::client(state)
        .await?
        .delete_compat_report(&facts.game.game_key, emulator_id)
        .await
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn steam_games_link_to_their_pages() {
        let links = links(
            "Portal 2",
            Platform::Pc,
            Some("620"),
            Some("http://www.thinkwithportals.com/"),
        );
        let kinds: Vec<_> = links.iter().map(|link| link.kind).collect();
        assert_eq!(
            kinds,
            vec![
                CommunityLinkKind::Website,
                CommunityLinkKind::PcGamingWiki,
                CommunityLinkKind::SteamCommunity,
                CommunityLinkKind::Reddit,
                CommunityLinkKind::ModIo
            ]
        );
        assert_eq!(
            links[1].url,
            "https://www.pcgamingwiki.com/api/appid.php?appid=620"
        );
        assert!(links[3].url.ends_with("q=Portal%202"));
    }

    #[test]
    fn console_games_get_no_pc_links() {
        let links = links(
            "Okami & Co",
            Platform::Ps2,
            None,
            Some("javascript:alert(1)"),
        );
        let kinds: Vec<_> = links.iter().map(|link| link.kind).collect();
        assert_eq!(kinds, vec![CommunityLinkKind::Reddit]);
        assert!(links[0].url.ends_with("q=Okami%20%26%20Co"));
    }
}
