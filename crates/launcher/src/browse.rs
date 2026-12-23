//! Browsing the whole store: endless category pages, the search page and the
//! menu that leads to them. Discover's own rows are in `discover`.

use std::collections::HashMap;
use std::path::{Path, PathBuf};

use patina_core::multiplayer::PlayMode;
use patina_metadata::steam_events::{self, AnnouncedEvent, EventKind};
use patina_metadata::steam_search::{self, StoreGame};
use serde::{Deserialize, Serialize};
use sqlx::SqlitePool;
use ts_rs::TS;

use crate::content::ContentFilter;
use crate::db::now_seconds;
use crate::discover::{DiscoverItem, Ownership, Shelf};
use crate::error::CommandResult;
use crate::settings::Language;
use crate::state::AppState;
use crate::store_covers;
use crate::store_reader::{BATCH_ROWS, ReadOptions, Source, StoreReader, play_mode_categories};

/// A ready-made list of the store, each with its own page.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize, TS)]
#[serde(rename_all = "snake_case")]
#[ts(export)]
pub enum StoreList {
    TopSellers,
    MostPlayed,
    Deals,
    NewReleases,
    PopularNew,
    Upcoming,
    TopRated,
    Free,
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Hash, Serialize, Deserialize, TS)]
#[serde(rename_all = "snake_case")]
#[ts(export)]
pub enum StoreSort {
    /// The list's own order, or the best match for a search.
    #[default]
    Relevance,
    Released,
    Reviews,
    PriceLow,
    PriceHigh,
    Discount,
    Name,
}

/// What a page of store games shows. Empty fields filter nothing.
#[derive(Debug, Clone, Default, PartialEq, Eq, Hash, Serialize, Deserialize, TS)]
#[serde(default)]
#[ts(export)]
pub struct StoreQuery {
    pub text: String,
    pub list: Option<StoreList>,
    /// Steam tag ids; a game must have all of them. Genres are tags too.
    pub tags: Vec<u32>,
    pub players: Vec<PlayMode>,
    /// 0 keeps free games only.
    #[ts(type = "number | null")]
    pub max_price_cents: Option<i64>,
    pub is_on_sale: bool,
    pub min_discount: Option<u8>,
    /// Share of positive reviews, in percent.
    pub min_positive: Option<u8>,
    /// The year a game came to Steam, which for old games is later than its
    /// first release.
    pub min_year: Option<i32>,
    pub max_year: Option<i32>,
    /// Verified or playable on Steam Deck.
    pub is_deck_ready: bool,
    pub has_controller: bool,
    pub hides_ai: bool,
    pub ownership: Ownership,
    pub sort: StoreSort,
}

#[derive(Debug, Clone, Serialize, TS)]
#[ts(export)]
pub struct StorePage {
    pub items: Vec<DiscoverItem>,
    /// How many games the store has for the query, before the ones this
    /// profile hides or owns are taken out.
    pub total: u32,
    /// Pass it back for the next page. None at the end.
    pub next_cursor: Option<u32>,
    /// The store could not be reached: these come from an earlier visit.
    pub is_stale: bool,
    /// Patina applied some of the filters itself, so fewer than `total` match.
    #[ts(optional)]
    pub is_total_rough: Option<bool>,
    /// Few of the many games looked through for this page match. The search
    /// page answers few calls a minute, so the next page is worth a question.
    #[ts(optional)]
    pub is_sparse: Option<bool>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[ts(export)]
pub struct StoreTag {
    pub id: u32,
    pub name: String,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "snake_case")]
#[ts(export)]
pub enum StoreEventKind {
    /// A seasonal sale over the whole store.
    Sale,
    /// A themed fest, such as Deckbuilders Fest.
    Fest,
    NextFest,
}

/// A Steam sale or fest, live or announced.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[ts(export)]
pub struct StoreEvent {
    pub id: String,
    pub title: String,
    pub kind: StoreEventKind,
    #[ts(type = "number")]
    pub starts_at: i64,
    #[ts(type = "number")]
    pub ends_at: i64,
    pub is_live: bool,
    /// The games it is about, for its page in Patina.
    pub query: StoreQuery,
    pub store_url: Option<String>,
}

/// What Discover's category menu and the filters offer.
#[derive(Debug, Clone, Serialize, TS)]
#[ts(export)]
pub struct BrowseMenu {
    /// The big genres, for tiles and the menu.
    pub genres: Vec<StoreTag>,
    /// Every other tag, most used first.
    pub tags: Vec<StoreTag>,
    /// Live ones first, then the soonest.
    pub events: Vec<StoreEvent>,
    /// English names by tag id: games and Discover's rows name genres so,
    /// whatever language `genres` and `tags` are in.
    #[ts(optional)]
    pub english_names: Option<HashMap<u32, String>>,
}

/// Games on one page.
const PAGE_ITEMS: usize = 30;
/// Batches looked through for one page. Few pages need more than two; a
/// narrow filter may end with a short page, whose cursor goes on.
const MAX_BATCHES_PER_PAGE: usize = 6;
/// The same for the search page, which refuses the 31st call in a minute.
const MAX_SEARCHES_PER_PAGE: usize = 3;
/// Places a batch has in a cursor. A batch holds up to a hundred rows and a
/// few suggestions.
const CURSOR_PLACES: u32 = 200;
const MAX_TEXT_LENGTH: usize = 100;
const MAX_TAGS: usize = 10;

const TAGS_FRESH_FOR_SECONDS: i64 = 7 * 24 * 60 * 60;
const EVENTS_FRESH_FOR_SECONDS: i64 = 24 * 60 * 60;
/// Announced events shown after the live ones.
const MAX_EVENTS: usize = 12;
const SPECIALS_URL: &str = "https://store.steampowered.com/specials/";
const NEXT_FEST_URL: &str = "https://store.steampowered.com/sale/nextfest";

/// The big genres of the store, in the order of the menu. English names
/// stand in while the store's own could not be read.
const BIG_GENRES: &[(u32, &str)] = &[
    (19, "Action"),
    (21, "Adventure"),
    (122, "RPG"),
    (9, "Strategy"),
    (599, "Simulation"),
    (492, "Indie"),
    (597, "Casual"),
    (1774, "Shooter"),
    (1667, "Horror"),
    (1664, "Puzzle"),
    (1625, "Platformer"),
    (1662, "Survival"),
    (1695, "Open World"),
    (3859, "Multiplayer"),
    (1685, "Co-op"),
    (1716, "Roguelike"),
    (699, "Racing"),
    (701, "Sports"),
    (1743, "Fighting"),
    (128, "Massively Multiplayer"),
    (97376, "Cozy"),
    (4085, "Anime"),
    (21978, "VR"),
];
/// Tags the menu leaves out when a profile hides adult games: Sexual
/// Content, Nudity and Hentai.
const ADULT_TAGS: &[u32] = &[12095, 6650, 9130];

/// What a fest is about when no tag has its name. The rest of the store has
/// no "one of these tags", so Dinos vs. Robots leads to dinosaurs.
const FEST_TAGS: &[(&str, u32)] = &[
    ("couch co-op", 3841),
    ("dinos vs. robots", 5160),
    ("real-time strategy", 1676),
];
/// Fests about something that has no tag at all: what their games are called.
const FEST_TEXTS: &[(&str, &str)] = &[("mountaineering", "climbing")];

impl StoreQuery {
    /// The same question written one way, within what the store takes.
    fn tidied(mut self) -> Self {
        let words: Vec<&str> = self.text.split_whitespace().collect();
        self.text = words.join(" ").chars().take(MAX_TEXT_LENGTH).collect();
        self.tags.sort_unstable();
        self.tags.dedup();
        self.tags.truncate(MAX_TAGS);
        self
    }

    /// The filters the store cannot apply, or only roughly. `checks_all` is
    /// for lists of known games, which the store did not filter at all.
    fn allows(&self, game: &StoreGame, checks_all: bool) -> bool {
        if game.is_software() {
            return false;
        }
        let discount = game.discount_percent();
        let is_sale_only = self.is_on_sale || self.list == Some(StoreList::Deals);
        if is_sale_only && discount <= 0 {
            return false;
        }
        if self
            .min_discount
            .is_some_and(|least| discount < i64::from(least))
        {
            return false;
        }
        if self
            .min_positive
            .is_some_and(|least| least > 0 && game.percent_positive < Some(least))
        {
            return false;
        }
        let year = game.release_year();
        if self.min_year.is_some_and(|first| year < Some(first)) {
            return false;
        }
        if self
            .max_year
            .is_some_and(|last| year.is_none_or(|year| year > last))
        {
            return false;
        }
        let max_price = if self.list == Some(StoreList::Free) {
            Some(0)
        } else {
            self.max_price_cents
        };
        if let Some(most) = max_price
            && game.cents().is_none_or(|cents| cents > most)
        {
            return false;
        }
        if self.list == Some(StoreList::Upcoming) && !game.is_coming_soon {
            return false;
        }
        if game.has_details && !self.allows_players(game) {
            return false;
        }
        !checks_all || self.allows_rest(game)
    }

    fn allows_players(&self, game: &StoreGame) -> bool {
        self.players.iter().all(|mode| {
            play_mode_categories(*mode)
                .is_some_and(|ids| ids.iter().any(|id| game.category_ids.contains(id)))
        })
    }

    fn allows_rest(&self, game: &StoreGame) -> bool {
        let title = game.title.to_lowercase();
        self.text
            .to_lowercase()
            .split(' ')
            .all(|word| title.contains(word))
            && self.tags.iter().all(|tag| game.tag_ids.contains(tag))
            && (!self.has_controller
                || game
                    .category_ids
                    .contains(&steam_search::FULL_CONTROLLER_CATEGORY))
            && (!self.is_deck_ready
                || game
                    .deck
                    .is_some_and(|deck| steam_search::DECK_READY.contains(&deck)))
    }
}

/// Where a page stopped: a batch of the store's list and a place in it.
fn cursor(start: u32, place: usize) -> u32 {
    start / BATCH_ROWS * CURSOR_PLACES + u32::try_from(place).unwrap_or(0)
}

fn read_cursor(cursor: u32) -> (u32, usize) {
    let place = usize::try_from(cursor % CURSOR_PLACES).unwrap_or(0);
    (cursor / CURSOR_PLACES * BATCH_ROWS, place)
}

/// One page of `query`, from `from` on. Reads batches of the store's list
/// until the page is full, and takes out what the profile may not see, does
/// not want or, when asked, has already.
pub async fn page(
    reader: &StoreReader<'_>,
    data_dir: &Path,
    profile_id: &str,
    query: StoreQuery,
    from: Option<u32>,
    is_forced: bool,
) -> CommandResult<StorePage> {
    let query = query.tidied();
    let shelf = Shelf::load(reader.pool, profile_id).await?;
    let tag_names = english_tag_names(reader.pool).await?;
    let owned = shelf.owned_app_ids();
    let mut source = reader.source(&query, &owned).await?;
    let options = ReadOptions {
        // Reading a later page anew would move games between the pages.
        is_forced: is_forced && from.is_none(),
        is_continued: from.is_some(),
        needs_ratings: shelf.needs_ratings(),
    };
    let (mut start, mut place) = from.map_or((0, 0), read_cursor);
    let mut page = StorePage {
        items: Vec::new(),
        total: 0,
        next_cursor: None,
        is_stale: false,
        is_total_rough: Some(!source.counts_exactly(&query)),
        is_sparse: Some(false),
    };
    let mut covers = Vec::new();
    for index in 0..MAX_BATCHES_PER_PAGE {
        let options = ReadOptions {
            is_forced: options.is_forced && index == 0,
            ..options
        };
        let was_open = reader.is_query_open();
        let mut read = reader.batch(&source, start, options).await;
        if read.is_err() && was_open && !reader.is_query_open() && from.is_none() && index == 0 {
            source = reader.source(&query, &owned).await?;
            page.is_total_rough = Some(!source.counts_exactly(&query));
            read = reader.batch(&source, start, options).await;
        }
        let batch = match read {
            Ok(batch) => batch,
            // Half a page is worth showing, and an empty one says how far it
            // looked. The next one tells what is wrong.
            Err(error) if index > 0 => {
                tracing::debug!(?error, "a page of store games ends early");
                page.is_sparse = Some(page.items.is_empty());
                page.next_cursor = Some(cursor(start, place));
                break;
            }
            Err(error) => return Err(error),
        };
        page.total = page.total.max(batch.total);
        page.is_stale |= batch.is_stale;
        let checks_all = matches!(source, Source::Apps(_));
        while page.items.len() < PAGE_ITEMS
            && let Some(game) = batch.games.get(place)
        {
            place += 1;
            let Some(game) = game.as_ref().filter(|game| query.allows(game, checks_all)) else {
                continue;
            };
            if let Some(mut item) = shelf.item(game, &query, &tag_names) {
                if let Some(address) = &game.cover_url {
                    reader
                        .control
                        .covers
                        .remember(game.app_id, Some(address.clone()));
                }
                if item.cover_path.is_none() {
                    item.cover_path = store_covers::saved(data_dir, game.app_id).await;
                    covers.extend(item.cover_path.as_ref().map(PathBuf::from));
                }
                page.items.push(item);
            }
        }
        let is_batch_done = place >= batch.games.len();
        page.next_cursor = if is_batch_done {
            batch.next_start.map(|start| cursor(start, 0))
        } else {
            Some(cursor(start, place))
        };
        let Some(next) = batch.next_start else { break };
        if page.items.len() >= PAGE_ITEMS {
            break;
        }
        (start, place) = (next, 0);
        if matches!(source, Source::Search { .. }) && index + 1 == MAX_SEARCHES_PER_PAGE {
            page.is_sparse = Some(true);
            break;
        }
    }
    if !covers.is_empty() {
        store_covers::mark_used(covers).await;
    }
    Ok(page)
}

/// A page kept in the database while it is fresh, or for as long as the
/// address cannot be reached. `None` when it never could.
async fn cached_text(
    pool: &SqlitePool,
    http: &reqwest::Client,
    url: &str,
    fresh_for: i64,
    is_valid: impl Fn(&str) -> bool,
) -> CommandResult<Option<String>> {
    let saved = sqlx::query!("SELECT body, fetched_at FROM http_cache WHERE url = ?", url)
        .fetch_optional(pool)
        .await?;
    let now = now_seconds();
    let (body, is_fresh) = saved.map_or((None, false), |row| {
        (Some(row.body), now - row.fetched_at < fresh_for)
    });
    if is_fresh {
        return Ok(body);
    }
    let fetched = match crate::http::get_text(http, url).await {
        Ok(Some(text)) if is_valid(&text) => text,
        Ok(_) => {
            tracing::warn!(url, "a store page is not what it was");
            return Ok(body);
        }
        Err(error) => {
            tracing::debug!(?error, url, "could not read a store page");
            return Ok(body);
        }
    };
    sqlx::query!(
        "INSERT INTO http_cache (url, body, fetched_at) VALUES (?, ?, ?)
         ON CONFLICT (url) DO UPDATE SET body = excluded.body, fetched_at = excluded.fetched_at",
        url,
        fetched,
        now
    )
    .execute(pool)
    .await?;
    Ok(Some(fetched))
}

fn read_tags(body: Option<&str>) -> Vec<StoreTag> {
    body.and_then(|body| steam_search::parse_popular_tags(body).ok())
        .unwrap_or_default()
        .into_iter()
        .map(|tag| StoreTag {
            id: tag.tagid,
            name: tag.name,
        })
        .collect()
}

/// The store's tags in one of its languages, most used first. Empty until
/// they could be read once.
async fn tags(
    pool: &SqlitePool,
    http: &reqwest::Client,
    language: &str,
) -> CommandResult<Vec<StoreTag>> {
    let url = steam_search::popular_tags_url(language);
    let is_valid =
        |body: &str| steam_search::parse_popular_tags(body).is_ok_and(|tags| !tags.is_empty());
    let body = cached_text(pool, http, &url, TAGS_FRESH_FOR_SECONDS, is_valid).await?;
    Ok(read_tags(body.as_deref()))
}

pub(crate) async fn english_tags(
    pool: &SqlitePool,
    http: &reqwest::Client,
) -> CommandResult<Vec<StoreTag>> {
    tags(pool, http, "english").await
}

/// English tag names by id, from what is saved: reading games never waits
/// for them.
pub(crate) async fn english_tag_names(pool: &SqlitePool) -> CommandResult<HashMap<u32, String>> {
    let url = steam_search::popular_tags_url("english");
    let body = sqlx::query_scalar!("SELECT body FROM http_cache WHERE url = ?", url)
        .fetch_optional(pool)
        .await?;
    Ok(read_tags(body.as_deref())
        .into_iter()
        .map(|tag| (tag.id, tag.name))
        .collect())
}

/// The big genres, named as in `tags`.
pub(crate) fn big_genres(tags: &[StoreTag]) -> Vec<StoreTag> {
    BIG_GENRES
        .iter()
        .map(|(id, name)| StoreTag {
            id: *id,
            name: tags
                .iter()
                .find(|tag| tag.id == *id)
                .map_or_else(|| (*name).to_owned(), |tag| tag.name.clone()),
        })
        .collect()
}

pub async fn menu(state: &AppState) -> CommandResult<BrowseMenu> {
    let settings = crate::db::load_settings(&state.pool).await?;
    let filter = ContentFilter::for_profile(&state.pool, &state.profile_id()).await?;
    let language = if settings.resolved_language() == Language::Fr {
        "french"
    } else {
        "english"
    };
    // The English names are kept too: they are what mutes and rows go by.
    let (english, named) = tokio::try_join!(
        english_tags(&state.pool, &state.http),
        tags(&state.pool, &state.http, language)
    )?;
    let genres = big_genres(&named);
    let mut others: Vec<StoreTag> = named
        .into_iter()
        .filter(|tag| !BIG_GENRES.iter().any(|(id, _)| *id == tag.id))
        .collect();
    if !filter.allows_owned(true, None) {
        others.retain(|tag| !ADULT_TAGS.contains(&tag.id));
    }
    let calendar = cached_text(
        &state.pool,
        &state.http,
        steam_events::EVENTS_URL,
        EVENTS_FRESH_FOR_SECONDS,
        |page| steam_events::parse_events(page).is_ok(),
    )
    .await?;
    let announced = calendar
        .and_then(|page| steam_events::parse_events(&page).ok())
        .unwrap_or_else(steam_events::published_events);
    let english_names = big_genres(&english)
        .into_iter()
        .chain(english.iter().cloned())
        .map(|tag| (tag.id, tag.name))
        .collect();
    Ok(BrowseMenu {
        genres,
        tags: others,
        events: events(announced, &english, now_seconds()),
        english_names: Some(english_names),
    })
}

/// Events that are not over, live ones first, then the soonest.
fn events(announced: Vec<AnnouncedEvent>, tags: &[StoreTag], now: i64) -> Vec<StoreEvent> {
    let mut events: Vec<StoreEvent> = announced
        .into_iter()
        .filter(|event| event.ends_at > now)
        .map(|event| store_event(event, tags, now))
        .collect();
    events.sort_by_key(|event| (!event.is_live, event.starts_at));
    events.truncate(MAX_EVENTS);
    events
}

fn store_event(event: AnnouncedEvent, tags: &[StoreTag], now: i64) -> StoreEvent {
    let is_live = event.starts_at <= now;
    let (year, _, _) = patina_metadata::dates::civil_date(event.starts_at);
    let mut id: String = event
        .title
        .to_lowercase()
        .split(|character: char| !character.is_ascii_alphanumeric())
        .filter(|word| !word.is_empty())
        .collect::<Vec<_>>()
        .join("-");
    if !id.ends_with(&year.to_string()) {
        id = format!("{id}-{year}");
    }
    let (kind, query, store_url) = match event.kind {
        EventKind::Sale => (
            StoreEventKind::Sale,
            StoreQuery {
                list: Some(StoreList::Deals),
                is_on_sale: true,
                ..StoreQuery::default()
            },
            Some(SPECIALS_URL.to_owned()),
        ),
        // Demos of games that are not out yet.
        EventKind::NextFest => (
            StoreEventKind::NextFest,
            StoreQuery {
                list: Some(StoreList::Upcoming),
                ..StoreQuery::default()
            },
            Some(NEXT_FEST_URL.to_owned()),
        ),
        EventKind::Fest => (
            StoreEventKind::Fest,
            StoreQuery {
                // The discounts come with the fest.
                is_on_sale: is_live,
                ..fest_query(&event.title, tags)
            },
            None,
        ),
    };
    StoreEvent {
        id,
        title: event.title,
        kind,
        starts_at: event.starts_at,
        ends_at: event.ends_at,
        is_live,
        query,
        store_url,
    }
}

/// The games of `Rhythm Fest`: those with the tag of that name, else those
/// a search for the theme finds.
fn fest_query(title: &str, tags: &[StoreTag]) -> StoreQuery {
    let theme = title.to_lowercase();
    let theme = theme.trim().trim_end_matches("fest").trim();
    let chosen = FEST_TAGS
        .iter()
        .find(|(name, _)| *name == theme)
        .map(|(_, id)| *id);
    let by_name = || {
        tags.iter()
            .find(|tag| tag.name.to_lowercase() == theme)
            .map(|tag| tag.id)
    };
    if let Some(id) = chosen.or_else(by_name) {
        return StoreQuery {
            tags: vec![id],
            ..StoreQuery::default()
        };
    }
    let text = FEST_TEXTS
        .iter()
        .find(|(name, _)| *name == theme)
        .map_or(theme, |(_, text)| *text);
    StoreQuery {
        text: text.to_owned(),
        ..StoreQuery::default()
    }
}

#[cfg(test)]
mod tests {
    use patina_core::game::Store;
    use patina_importers::ImportedGame;
    use patina_metadata::steam_store::Price;

    use super::*;
    use crate::db::{ensure_active_profile, test_pool};
    use crate::discover::{Feedback, set_feedback};
    use crate::error::ErrorCode;
    use crate::library::{Scope, merge_scan};
    use crate::store_gate::Asker;
    use crate::store_reader::StoreControl;

    fn game(app_id: u64) -> StoreGame {
        StoreGame {
            app_id,
            title: format!("Game {app_id}"),
            tag_ids: vec![19],
            release_date: Some(1_600_000_000),
            price: Some(Price {
                currency: "USD".to_owned(),
                initial_cents: 2_000,
                final_cents: 1_000,
                discount_percent: 50,
            }),
            percent_positive: Some(90),
            review_count: Some(5_000),
            has_details: true,
            ..StoreGame::default()
        }
    }

    /// A store that cannot be reached: nothing listens on this port.
    fn offline() -> reqwest::Client {
        reqwest::Client::builder()
            .proxy(reqwest::Proxy::all("http://127.0.0.1:9").expect("proxy"))
            .build()
            .expect("client")
    }

    struct Shop {
        pool: SqlitePool,
        http: reqwest::Client,
        control: StoreControl,
        profile: String,
    }

    impl Shop {
        async fn open() -> Self {
            let pool = test_pool().await;
            let profile = ensure_active_profile(&pool).await.expect("profile");
            Self {
                pool,
                http: offline(),
                control: StoreControl::default(),
                profile,
            }
        }

        fn reader(&self) -> StoreReader<'_> {
            StoreReader {
                pool: &self.pool,
                http: &self.http,
                control: &self.control,
                asker: Asker::Person,
            }
        }

        /// Saves batches as if the store had just answered `query`.
        async fn stock(&self, query: &StoreQuery, batches: Vec<Vec<Option<StoreGame>>>) {
            let reader = self.reader();
            let source = reader.source(query, &[]).await.expect("source");
            let count = batches.len();
            for (index, games) in batches.into_iter().enumerate() {
                let start = u32::try_from(index).expect("small") * BATCH_ROWS;
                let next = (index + 1 < count).then_some(start + BATCH_ROWS);
                reader.keep(&source, start, games, next).await;
            }
        }

        async fn page(&self, query: &StoreQuery, from: Option<u32>) -> CommandResult<StorePage> {
            let folder = Path::new("/nonexistent");
            page(
                &self.reader(),
                folder,
                &self.profile,
                query.clone(),
                from,
                false,
            )
            .await
        }

        async fn keys(&self, query: &StoreQuery) -> Vec<String> {
            let page = self.page(query, None).await.expect("page");
            page.items.into_iter().map(|item| item.key).collect()
        }

        async fn limit(&self, age_limit: i64, is_child: bool) {
            sqlx::query("UPDATE profiles SET age_limit = ?, is_child = ?")
                .bind(age_limit)
                .bind(is_child)
                .execute(&self.pool)
                .await
                .expect("limits");
        }

        async fn own(&self, store: Store, external_id: &str, title: &str) {
            let game = ImportedGame::pc(store, external_id, title);
            merge_scan(&self.pool, store, Scope::Store, &[game])
                .await
                .expect("scan");
        }
    }

    fn deals() -> StoreQuery {
        StoreQuery {
            list: Some(StoreList::Deals),
            ..StoreQuery::default()
        }
    }

    #[tokio::test]
    async fn pages_go_on_where_they_stopped_and_never_repeat_a_game() {
        let shop = Shop::open().await;
        let first: Vec<_> = (1..=50)
            .map(|id| (id % 10 != 0).then(|| game(id)))
            .collect();
        // The store moved while it was read: games 41 to 49 come again.
        let second: Vec<_> = (41..=90).map(|id| Some(game(id))).collect();
        shop.stock(&deals(), vec![first, second]).await;

        let mut seen: Vec<String> = Vec::new();
        let mut from = None;
        let mut sizes = Vec::new();
        loop {
            let page = shop.page(&deals(), from).await.expect("page");
            assert!(!page.is_stale);
            sizes.push(page.items.len());
            seen.extend(page.items.into_iter().map(|item| item.key));
            from = page.next_cursor;
            if from.is_none() {
                break;
            }
        }
        assert_eq!(sizes, [30, 30, 26], "full pages across batches");
        let mut unique = seen.clone();
        unique.sort();
        unique.dedup();
        assert_eq!(unique.len(), seen.len(), "no game twice");
        // 1 to 90 without 10, 20, 30, 40; 50 was missing first and came later.
        assert_eq!(seen.len(), 86);
    }

    #[tokio::test]
    async fn owned_games_are_known_by_id_and_by_title() {
        let shop = Shop::open().await;
        shop.own(Store::Steam, "1", "Another name").await;
        shop.own(Store::Gog, "gog-2", "Game 2™ (Windows)").await;
        let games = (1..=3).map(|id| Some(game(id))).collect();
        shop.stock(&deals(), vec![games]).await;

        let all = shop.page(&deals(), None).await.expect("page");
        let owned: Vec<bool> = all
            .items
            .iter()
            .map(|item| item.game_id.is_some())
            .collect();
        assert_eq!(owned, [true, true, false]);
        let not_owned = StoreQuery {
            ownership: Ownership::NotOwned,
            ..deals()
        };
        assert_eq!(shop.keys(&not_owned).await, ["steam:3"]);
    }

    #[tokio::test]
    async fn games_someone_does_not_want_stay_out() {
        let shop = Shop::open().await;
        let software = StoreGame {
            tag_ids: vec![8_013, 87],
            ..game(4)
        };
        let mut games: Vec<_> = (1..=3).map(|id| Some(game(id))).collect();
        games.push(Some(software));
        shop.stock(&deals(), vec![games]).await;
        for (key, verdict) in [
            ("steam:1", Feedback::NotInterested),
            ("steam:2", Feedback::Down),
        ] {
            set_feedback(&shop.pool, &shop.profile, key, Some(verdict))
                .await
                .expect("feedback");
        }
        assert_eq!(shop.keys(&deals()).await, ["steam:3"]);
    }

    fn rated(app_id: u64, age_rating: Option<u8>) -> Option<StoreGame> {
        Some(StoreGame {
            age_rating,
            ..game(app_id)
        })
    }

    #[tokio::test]
    async fn adult_games_never_reach_a_page() {
        let shop = Shop::open().await;
        let adult = |app_id, descriptor| {
            Some(StoreGame {
                descriptor_ids: vec![descriptor],
                ..game(app_id)
            })
        };
        // 3 and 4 are the store's adult descriptors, 1 and 5 are milder.
        let games = vec![adult(1, 1), adult(2, 3), adult(3, 4), adult(4, 5)];
        shop.stock(&deals(), vec![games.clone()]).await;
        assert_eq!(shop.keys(&deals()).await, ["steam:1", "steam:4"]);
        // The same in a search, and when only the catalog knows.
        let search = StoreQuery {
            text: "game".to_owned(),
            ..StoreQuery::default()
        };
        shop.stock(&search, vec![games]).await;
        sqlx::query(
            "INSERT INTO catalog_games (id, title, store_url, is_adult, steam_app_id, seen_at)
             VALUES ('steam:4', 'Game 4', 'https://example.invalid', 1, '4', 1)",
        )
        .execute(&shop.pool)
        .await
        .expect("catalog game");
        assert_eq!(shop.keys(&search).await, ["steam:1"]);
    }

    #[tokio::test]
    async fn an_age_limit_holds_in_pages_as_in_the_catalog() {
        let shop = Shop::open().await;
        let unread = StoreGame {
            has_details: false,
            ..game(4)
        };
        let games = vec![
            rated(1, Some(7)),
            rated(2, Some(16)),
            rated(3, None),
            Some(unread),
        ];
        shop.stock(&deals(), vec![games]).await;
        shop.limit(12, false).await;
        // Ratings of other boards are not read yet and the store is away.
        let error = shop.page(&deals(), None).await.expect_err("no ratings");
        assert_eq!(error.code, ErrorCode::Network);

        shop.reader().mark_rated().await;
        assert_eq!(
            shop.keys(&deals()).await,
            ["steam:1", "steam:3"],
            "a limit alone lets unrated games through, but not unread ones"
        );
        shop.limit(12, true).await;
        assert_eq!(
            shop.keys(&deals()).await,
            ["steam:1"],
            "a child sees rated games only"
        );
        // The catalog read the page of game 1 and found no rating there.
        sqlx::query(
            "INSERT INTO catalog_games (id, title, store_url, steam_app_id, seen_at, details_at)
             VALUES ('steam:1', 'Game 1', 'https://example.invalid', '1', 1, 1)",
        )
        .execute(&shop.pool)
        .await
        .expect("catalog game");
        assert!(shop.keys(&deals()).await.is_empty());
    }

    #[tokio::test]
    async fn without_a_connection_the_last_answer_stays() {
        let shop = Shop::open().await;
        let error = shop.page(&deals(), None).await.expect_err("nothing saved");
        assert_eq!(error.code, ErrorCode::Network);
        shop.stock(&deals(), vec![vec![Some(game(1))]]).await;
        sqlx::query("UPDATE store_batches SET saved_at = saved_at - 3600")
            .execute(&shop.pool)
            .await
            .expect("age");
        let page = shop.page(&deals(), None).await.expect("saved page");
        assert!(page.is_stale);
        assert_eq!(page.items.len(), 1);
    }

    #[tokio::test]
    async fn a_narrow_search_stops_and_asks_before_the_store_refuses() {
        let shop = Shop::open().await;
        let query = StoreQuery {
            text: "game".to_owned(),
            max_year: Some(2000),
            ..StoreQuery::default()
        };
        let reader = shop.reader();
        let source = reader.source(&query, &[]).await.expect("source");
        for batch in 0..5_u32 {
            // Only the last batch has an old game.
            let games = (1..=100).map(|place| {
                let mut game = game(u64::from(batch * 100 + place));
                if batch == 4 && place == 100 {
                    game.release_date = Some(900_000_000);
                }
                Some(game)
            });
            let next = (batch < 4).then_some((batch + 1) * 100);
            reader
                .keep(&source, batch * 100, games.collect(), next)
                .await;
        }
        let first = shop.page(&query, None).await.expect("page");
        assert!(first.items.is_empty());
        assert_eq!(first.is_sparse, Some(true));
        assert_eq!(first.is_total_rough, Some(true), "none of the 100 match");
        // Three searches for one page, then the reader decides.
        assert_eq!(first.next_cursor, Some(cursor(300, 0)));
        let second = shop.page(&query, first.next_cursor).await.expect("page");
        assert_eq!(second.items.len(), 1);
        assert_eq!((second.is_sparse, second.next_cursor), (Some(false), None));

        // The store refuses in the middle: what was looked through is kept.
        sqlx::query("DELETE FROM store_batches WHERE start = 200")
            .execute(&shop.pool)
            .await
            .expect("forget one");
        let broken = shop.page(&query, None).await.expect("half a page");
        assert_eq!(broken.next_cursor, Some(cursor(200, 0)));
        assert_eq!(broken.is_sparse, Some(true));
        assert!(shop.page(&query, broken.next_cursor).await.is_err());

        shop.stock(&deals(), vec![vec![Some(game(1))]]).await;
        let whole = shop.page(&deals(), None).await.expect("page");
        assert_eq!(whole.is_total_rough, Some(false));
    }

    #[test]
    fn filters_what_the_store_cannot() {
        let allows = |query: StoreQuery| query.allows(&game(1), false);
        assert!(allows(StoreQuery::default()));
        let with = StoreQuery::default;
        assert!(!allows(StoreQuery {
            min_discount: Some(51),
            ..with()
        }));
        assert!(allows(StoreQuery {
            min_discount: Some(50),
            ..with()
        }));
        assert!(!allows(StoreQuery {
            min_positive: Some(91),
            ..with()
        }));
        assert!(!allows(StoreQuery {
            max_price_cents: Some(999),
            ..with()
        }));
        assert!(allows(StoreQuery {
            min_year: Some(2020),
            max_year: Some(2020),
            ..with()
        }));
        assert!(!allows(StoreQuery {
            max_year: Some(2019),
            ..with()
        }));
        assert!(!allows(StoreQuery {
            players: vec![PlayMode::OnlineCoop],
            ..with()
        }));
        let unknown = StoreGame::default();
        let from_2000 = StoreQuery {
            min_year: Some(2000),
            ..with()
        };
        assert!(!from_2000.allows(&unknown, false), "no date, no match");
        let tagged = StoreQuery {
            tags: vec![122],
            ..with()
        };
        assert!(tagged.allows(&game(1), false), "the store filtered already");
        assert!(!tagged.allows(&game(1), true));
    }

    #[test]
    fn cursors_name_a_batch_and_a_place() {
        for (start, place) in [(0, 0), (0, 54), (50, 30), (100, 109), (9_000_050, 7)] {
            assert_eq!(read_cursor(cursor(start, place)), (start, place));
        }
    }

    #[test]
    fn events_lead_to_fitting_games() {
        let tags =
            [(1752, "Rhythm"), (1743, "Fighting"), (1676, "RTS")].map(|(id, name)| StoreTag {
                id,
                name: name.to_owned(),
            });
        // 2027-03-10, in the middle of Rhythm Fest.
        let now = 1_804_680_000;
        let events = events(steam_events::published_events(), &tags, now);
        let rhythm = &events[0];
        assert!(rhythm.is_live && rhythm.query.is_on_sale);
        assert_eq!(
            (rhythm.id.as_str(), rhythm.query.tags[0]),
            ("rhythm-fest-2027", 1752)
        );
        assert!(events[1..].iter().all(|event| !event.is_live));
        assert!(
            events
                .windows(2)
                .skip(1)
                .all(|pair| pair[0].starts_at <= pair[1].starts_at)
        );
        let find = |id: &str| events.iter().find(|event| event.id == id).expect(id);
        assert_eq!(find("spring-sale-2027").query.list, Some(StoreList::Deals));
        assert_eq!(find("real-time-strategy-fest-2027").query.tags, [1676]);
        assert_eq!(find("witch-fest-2027").query.text, "witch");
        assert_eq!(find("next-fest-2027").kind, StoreEventKind::NextFest);
        assert!(
            !events.iter().any(|event| event.id.starts_with("winter")),
            "it is over"
        );
    }

    /// Asks the real store: `cargo test -p patina-launcher live_store -- --ignored --nocapture`.
    #[tokio::test]
    #[ignore = "uses the network"]
    async fn live_store_answers_deals_and_a_search() {
        let shop = Shop {
            http: crate::state::http_client(),
            ..Shop::open().await
        };
        english_tags(&shop.pool, &shop.http).await.expect("tags");
        let mut from = None;
        let mut seen = std::collections::HashSet::new();
        for number in 1..=3 {
            let since = std::time::Instant::now();
            let page = shop.page(&deals(), from).await.expect("page");
            let first: Vec<_> = page
                .items
                .iter()
                .take(4)
                .map(|item| {
                    let price = item.price.as_ref().expect("a deal has a price");
                    (
                        &item.title,
                        price.discount_percent,
                        price.final_cents,
                        item.percent_positive,
                    )
                })
                .collect();
            println!(
                "deals {number}: {} of {} in {:?}, {first:?}",
                page.items.len(),
                page.total,
                since.elapsed()
            );
            for item in &page.items {
                assert!(seen.insert(item.key.clone()), "{} came twice", item.title);
            }
            from = page.next_cursor;
        }
        let with = StoreQuery::default;
        let questions = [
            (
                "search elden",
                StoreQuery {
                    text: "elden".to_owned(),
                    ..with()
                },
            ),
            (
                "search eld",
                StoreQuery {
                    text: "eld".to_owned(),
                    ..with()
                },
            ),
            (
                "search portal",
                StoreQuery {
                    text: "portal".to_owned(),
                    ..with()
                },
            ),
            (
                "biggest discounts",
                StoreQuery {
                    sort: StoreSort::Discount,
                    tags: vec![122],
                    ..with()
                },
            ),
            (
                "discounts, page of 75",
                StoreQuery {
                    sort: StoreSort::Discount,
                    min_discount: Some(75),
                    ..deals()
                },
            ),
            (
                "rpg 2009 to 2012, 90 %",
                StoreQuery {
                    tags: vec![122],
                    min_year: Some(2009),
                    max_year: Some(2012),
                    min_positive: Some(90),
                    ..with()
                },
            ),
            (
                "most played",
                StoreQuery {
                    list: Some(StoreList::MostPlayed),
                    ..with()
                },
            ),
            (
                "popular new",
                StoreQuery {
                    list: Some(StoreList::PopularNew),
                    ..with()
                },
            ),
            (
                "new releases",
                StoreQuery {
                    list: Some(StoreList::NewReleases),
                    ..with()
                },
            ),
            (
                "upcoming",
                StoreQuery {
                    list: Some(StoreList::Upcoming),
                    ..with()
                },
            ),
            (
                "top rated",
                StoreQuery {
                    list: Some(StoreList::TopRated),
                    ..with()
                },
            ),
            (
                "free",
                StoreQuery {
                    list: Some(StoreList::Free),
                    ..with()
                },
            ),
            (
                "under 7.50",
                StoreQuery {
                    list: Some(StoreList::TopSellers),
                    max_price_cents: Some(750),
                    ..with()
                },
            ),
            (
                "lan with controller",
                StoreQuery {
                    players: vec![PlayMode::Lan],
                    has_controller: true,
                    ..with()
                },
            ),
            (
                "couch on deck",
                StoreQuery {
                    players: vec![PlayMode::Local],
                    is_deck_ready: true,
                    ..with()
                },
            ),
            (
                "cheapest rpg",
                StoreQuery {
                    sort: StoreSort::PriceLow,
                    tags: vec![122],
                    ..with()
                },
            ),
        ];
        for (name, query) in questions {
            let since = std::time::Instant::now();
            let page = shop.page(&query, None).await.expect(name);
            let first: Vec<_> = page
                .items
                .iter()
                .take(5)
                .map(|item| {
                    (
                        &item.title,
                        item.price
                            .as_ref()
                            .map(|price| (price.final_cents, price.discount_percent)),
                        item.percent_positive,
                        item.release_year,
                    )
                })
                .collect();
            println!(
                "{name}: {} of {} in {:?}, next {:?}, {first:?}",
                page.items.len(),
                page.total,
                since.elapsed(),
                page.next_cursor
            );
            assert!(!page.items.is_empty(), "{name}");
        }
        shop.limit(12, true).await;
        let page = shop.page(&deals(), None).await.expect("a child's page");
        let titles: Vec<_> = page.items.iter().map(|item| &item.title).collect();
        println!("deals for a child of 12: {} {titles:?}", page.items.len());
        let folder = tempfile::tempdir().expect("folder");
        let cover = store_covers::fetch(&shop.reader(), folder.path(), 1_245_620)
            .await
            .expect("cover");
        println!("cover: {}", cover.is_some());
    }
}
