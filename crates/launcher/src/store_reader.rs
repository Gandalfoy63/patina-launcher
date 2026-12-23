//! Reads the store's lists in batches and keeps them for a while. A batch
//! holds what the store says, the same for every profile; what a profile may
//! see is decided each time a page is made of it, in `browse`.

use std::collections::{HashMap, HashSet};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};

use patina_core::multiplayer::PlayMode;
use patina_core::ports::normalized_title;
use patina_metadata::MetadataError;
use patina_metadata::steam_search::{
    self, QueryFilters, QuerySort, RATING_COUNTRIES, SearchFilters, StoreGame, StoreRows,
};
use sqlx::SqlitePool;

use crate::browse::{StoreList, StoreQuery, StoreSort};
use crate::db::now_seconds;
use crate::discover::Ownership;
use crate::error::{CommandError, CommandResult, ErrorCode};
use crate::store_gate::{Asker, StoreGate};

/// Store rows asked for at once.
pub const BATCH_ROWS: u32 = 50;
/// The most the search page gives at once, for filters it does not know:
/// few of its rows match those, and its calls are few too.
const WIDE_BATCH_ROWS: u32 = 2 * BATCH_ROWS;
const FRESH_FOR_SECONDS: i64 = 15 * 60;
/// Someone who scrolls on keeps the list they started, however long they
/// read: a list read anew has other games in other places.
const SAME_LIST_FOR_SECONDS: i64 = 6 * 60 * 60;
/// What is kept for a visit without a connection.
const KEPT_FOR_SECONDS: i64 = 7 * 24 * 60 * 60;
const KEPT_BATCHES: i64 = 400;
/// Steam cannot sort by discount. Its query service can ask for a smallest
/// discount, so the biggest are read first, a band of ten percent at a time.
const DISCOUNT_BANDS: [u8; 10] = [90, 80, 70, 60, 50, 40, 30, 20, 10, 1];
/// Rows of one band; the next band starts at the next multiple.
const BAND_ROWS: u32 = 1_000_000;
/// "New" for a list the store cannot sort another way.
const NEW_FOR_SECONDS: i64 = 90 * 24 * 60 * 60;
const SECONDS_PER_DAY: i64 = 24 * 60 * 60;

pub struct StoreControl {
    pub gate: StoreGate,
    search_gate: StoreGate,
    /// `api.steampowered.com`: store queries, details of games and players.
    pub service_gate: StoreGate,
    /// One request at a time for each list.
    in_flight: Mutex<HashMap<String, Arc<tokio::sync::Mutex<()>>>>,
    /// Steam stopped answering store queries without a key: the search page
    /// does what it can instead, until the next start.
    is_query_closed: AtomicBool,
    /// Held while store pages are read one by one in the background.
    pub details_lock: tokio::sync::Mutex<()>,
    pub covers: crate::store_covers::CoverControl,
}

impl Default for StoreControl {
    fn default() -> Self {
        Self {
            gate: StoreGate::for_store(),
            search_gate: StoreGate::for_search_page(),
            service_gate: StoreGate::for_services(),
            in_flight: Mutex::default(),
            is_query_closed: AtomicBool::new(false),
            details_lock: tokio::sync::Mutex::default(),
            covers: crate::store_covers::CoverControl::default(),
        }
    }
}

/// What reading the store needs, apart from the rest of the app's state.
#[derive(Clone, Copy)]
pub struct StoreReader<'a> {
    pub pool: &'a SqlitePool,
    pub http: &'a reqwest::Client,
    pub control: &'a StoreControl,
    pub asker: Asker,
}

/// Where a page of store games comes from.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Source {
    /// Nothing can match.
    Nothing,
    Search {
        filters: SearchFilters,
        /// Asks for titles that begin with the text too.
        has_suggestions: bool,
        /// Orders each batch by discount: the search page has no such sort.
        by_discount: bool,
        /// Rows asked for at once.
        rows: u32,
    },
    Query(QueryFilters),
    /// The biggest discounts first, down to this one.
    Discounts(QueryFilters, u8),
    /// Known games, such as the library's.
    Apps(Vec<u64>),
}

pub struct Batch {
    /// `None` where the store listed something that is not a game, or a game
    /// an earlier batch already has.
    pub games: Vec<Option<StoreGame>>,
    pub total: u32,
    pub next_start: Option<u32>,
    pub is_stale: bool,
    has_ratings: bool,
    saved_at: i64,
}

/// How a batch is to be read.
#[derive(Debug, Clone, Copy, Default)]
pub struct ReadOptions {
    /// Asks the store even when a saved answer is fresh.
    pub is_forced: bool,
    /// A page further down a list that someone is reading.
    pub is_continued: bool,
    /// The profile has an age limit: every rating must be known.
    pub needs_ratings: bool,
}

/// The store's category ids for a way to play: any of them will do.
/// `None` when the store does not say.
pub fn play_mode_categories(mode: PlayMode) -> Option<&'static [u32]> {
    Some(match mode {
        PlayMode::Local | PlayMode::SplitScreen => &[24, 37, 39],
        // Steam does not say how many people fit on one PC.
        PlayMode::LocalFour => return None,
        PlayMode::Online => &[20, 36, 38],
        PlayMode::OnlineCoop => &[38],
        PlayMode::Lan => &[47, 48],
        PlayMode::Crossplay => &[27],
    })
}

/// The one category that holds all of a mode's games, for the search page,
/// which cannot ask for one of several.
fn wide_category(mode: PlayMode) -> Option<u32> {
    match mode {
        PlayMode::Local | PlayMode::SplitScreen => Some(24),
        PlayMode::OnlineCoop => Some(38),
        PlayMode::Crossplay => Some(27),
        PlayMode::Online | PlayMode::Lan | PlayMode::LocalFour => None,
    }
}

/// Chooses who answers a query best. The search page knows text and prices;
/// the query service knows years, review scores and discounts.
pub fn plan(query: &StoreQuery, is_query_open: bool, now: i64) -> Source {
    if query
        .players
        .iter()
        .any(|mode| play_mode_categories(*mode).is_none())
    {
        return Source::Nothing;
    }
    let is_by_price = matches!(query.sort, StoreSort::PriceLow | StoreSort::PriceHigh);
    let wants_query = query.sort == StoreSort::Discount
        || query.min_discount.is_some_and(|percent| percent > 0)
        || query.min_positive.is_some_and(|percent| percent > 0)
        || query.min_year.is_some()
        || query.max_year.is_some()
        || query.list == Some(StoreList::MostPlayed)
        || (query.list == Some(StoreList::NewReleases) && query.sort != StoreSort::Relevance)
        || query
            .players
            .iter()
            .any(|mode| wide_category(*mode).is_none());
    if is_query_open && wants_query && query.text.is_empty() && !is_by_price {
        return plan_query(query, now);
    }
    plan_search(query)
}

/// Whether the query service has the same list as the search page. Lists read
/// ahead come from there, so the search page's few calls go to the person.
fn has_same_list(query: &StoreQuery) -> bool {
    query.text.is_empty()
        && query.max_price_cents.is_none()
        && !matches!(query.sort, StoreSort::PriceLow | StoreSort::PriceHigh)
        && !matches!(
            query.list,
            Some(StoreList::PopularNew | StoreList::Upcoming)
        )
}

fn plan_search(query: &StoreQuery) -> Source {
    let list = match query.list {
        Some(StoreList::TopSellers | StoreList::MostPlayed) => Some("globaltopsellers"),
        Some(StoreList::PopularNew) => Some("popularnew"),
        Some(StoreList::Upcoming) if query.sort == StoreSort::Released => Some("comingsoon"),
        Some(StoreList::Upcoming) => Some("popularcomingsoon"),
        _ => None,
    };
    let sort = match (query.sort, query.list) {
        // The soonest first: far dates are guesses.
        (StoreSort::Released, Some(StoreList::Upcoming)) => Some("Released_ASC"),
        (StoreSort::Released, _) => Some("Released_DESC"),
        (StoreSort::Reviews, _) => Some("Reviews_DESC"),
        (StoreSort::PriceLow, _) => Some("Price_ASC"),
        (StoreSort::PriceHigh, _) => Some("Price_DESC"),
        (StoreSort::Name, _) => Some("Name_ASC"),
        // Without a sort, "popular new" starts with old best sellers.
        (_, Some(StoreList::NewReleases | StoreList::PopularNew)) => Some("Released_DESC"),
        (_, Some(StoreList::TopRated)) => Some("Reviews_DESC"),
        (StoreSort::Relevance | StoreSort::Discount, _) => None,
    };
    let max_price_cents = if query.list == Some(StoreList::Free) {
        Some(0)
    } else {
        query.max_price_cents
    };
    Source::Search {
        filters: SearchFilters {
            text: query.text.clone(),
            tags: query.tags.clone(),
            is_on_sale: is_discounted(query) || query.sort == StoreSort::Discount,
            list,
            sort,
            max_price_cents,
            player_categories: query
                .players
                .iter()
                .filter_map(|mode| wide_category(*mode))
                .collect(),
            has_controller: query.has_controller,
            is_deck_ready: query.is_deck_ready,
        },
        has_suggestions: !query.text.is_empty()
            && query.sort == StoreSort::Relevance
            && query.list.is_none()
            && query.tags.is_empty(),
        by_discount: query.sort == StoreSort::Discount,
        rows: if is_narrower_than_search(query) {
            WIDE_BATCH_ROWS
        } else {
            BATCH_ROWS
        },
    }
}

/// Whether `query` has filters that the search page does not know, or only
/// roughly: `browse` applies them to the rows it gives.
fn is_narrower_than_search(query: &StoreQuery) -> bool {
    query.min_positive.is_some_and(|percent| percent > 0)
        || query.min_discount.is_some_and(|percent| percent > 1)
        || query.min_year.is_some()
        || query.max_year.is_some()
        || query
            .max_price_cents
            .is_some_and(|cents| !steam_search::is_price_step(cents))
        || query
            .players
            .iter()
            .any(|mode| wide_category(*mode).is_none())
}

fn is_discounted(query: &StoreQuery) -> bool {
    query.is_on_sale
        || query.list == Some(StoreList::Deals)
        || query.min_discount.is_some_and(|percent| percent > 0)
}

fn plan_query(query: &StoreQuery, now: i64) -> Source {
    let sort = match (query.sort, query.list) {
        (StoreSort::Name, _) => QuerySort::Name,
        (StoreSort::Reviews, _) => QuerySort::Reviews,
        (StoreSort::Released, _) => QuerySort::Released,
        (_, Some(StoreList::MostPlayed)) => QuerySort::MostPlayed,
        (_, Some(StoreList::TopRated)) => QuerySort::Reviews,
        (_, Some(StoreList::NewReleases | StoreList::PopularNew)) => QuerySort::Released,
        (_, Some(StoreList::TopSellers)) => QuerySort::GlobalTopSellers,
        _ => QuerySort::TopSellers,
    };
    let is_new = matches!(
        query.list,
        Some(StoreList::NewReleases | StoreList::PopularNew)
    );
    let year_start =
        |year: i32| patina_metadata::dates::unix_date(i64::from(year), 1, 1).unwrap_or_default();
    // Whole days, so the same question keeps the same name all day.
    let new_since = (now - NEW_FOR_SECONDS).div_euclid(SECONDS_PER_DAY) * SECONDS_PER_DAY;
    let released_after = query
        .min_year
        .map(year_start)
        .max(is_new.then_some(new_since));
    let is_upcoming = query.list == Some(StoreList::Upcoming);
    let is_free = query.list == Some(StoreList::Free) || query.max_price_cents == Some(0);
    let mut filters = QueryFilters {
        tags: query.tags.clone(),
        categories: query
            .players
            .iter()
            .filter_map(|mode| play_mode_categories(*mode))
            .map(<[u32]>::to_vec)
            .collect(),
        is_free,
        min_discount: is_discounted(query).then(|| query.min_discount.unwrap_or(1).max(1)),
        min_positive: query.min_positive,
        released_after,
        released_before: query.max_year.map(|year| year_start(year + 1) - 1),
        is_released: !is_upcoming && query.list.is_some(),
        is_coming_soon: is_upcoming,
        is_deck_ready: query.is_deck_ready,
        ..QueryFilters::new(sort)
    };
    if query.has_controller {
        filters
            .categories
            .push(vec![steam_search::FULL_CONTROLLER_CATEGORY]);
    }
    if query.sort == StoreSort::Discount && !is_free {
        let smallest = query.min_discount.unwrap_or(1).max(1);
        return Source::Discounts(filters, smallest);
    }
    Source::Query(filters)
}

/// The bands down to `smallest`, which is always the last.
fn discount_bands(smallest: u8) -> Vec<u8> {
    let mut bands: Vec<u8> = DISCOUNT_BANDS
        .into_iter()
        .filter(|percent| *percent > smallest)
        .collect();
    bands.push(smallest);
    bands
}

impl Source {
    /// Names what is asked, whoever asks. The background keeps its own
    /// copies: replacing a list someone is reading would move its games.
    fn key(&self, asker: Asker) -> String {
        let described = match self {
            Self::Nothing => "nothing".to_owned(),
            Self::Search {
                filters,
                has_suggestions,
                by_discount,
                rows,
            } => format!(
                "search {has_suggestions} {by_discount} {rows} {}",
                filters.query()
            ),
            Self::Query(filters) => format!("query {}", filters.request(0, BATCH_ROWS)),
            Self::Discounts(filters, smallest) => {
                format!("discounts {smallest} {}", filters.request(0, BATCH_ROWS))
            }
            Self::Apps(ids) => format!("apps {ids:?}"),
        };
        blake3::hash(format!("{asker:?} {described}").as_bytes())
            .to_hex()
            .to_string()
    }

    fn uses_query_service(&self) -> bool {
        matches!(self, Self::Query(_) | Self::Discounts(..))
    }

    /// Whether the total this source gives leaves out what `query` does.
    pub fn counts_exactly(&self, query: &StoreQuery) -> bool {
        match self {
            Self::Nothing => true,
            Self::Search { .. } => !is_narrower_than_search(query),
            // The service knows free games but no other price, and nine
            // review scores instead of a percent.
            Self::Query(_) | Self::Discounts(..) => {
                query.max_price_cents.is_none_or(|cents| cents <= 0)
                    && query.min_positive.is_none_or(|percent| percent == 0)
            }
            // Every filter comes after the count.
            Self::Apps(_) => {
                let unfiltered = StoreQuery {
                    list: query.list,
                    ownership: query.ownership,
                    sort: query.sort,
                    ..StoreQuery::default()
                };
                *query == unfiltered
            }
        }
    }
}

struct Fetched {
    games: Vec<Option<StoreGame>>,
    total: u32,
    next_start: Option<u32>,
    /// Why the games came without their details, when they did.
    missing_details: Option<CommandError>,
}

impl Fetched {
    fn nothing() -> Self {
        Self {
            games: Vec::new(),
            total: 0,
            next_start: None,
            missing_details: None,
        }
    }
}

impl StoreReader<'_> {
    pub fn is_query_open(&self) -> bool {
        !self.control.is_query_closed.load(Ordering::Relaxed)
    }

    /// Where the games of `query` come from now. `owned` are the library's
    /// Steam app ids, for a query about owned games only.
    pub async fn source(&self, query: &StoreQuery, owned: &[u64]) -> CommandResult<Source> {
        if query.ownership == Ownership::Owned {
            return Ok(Source::Apps(owned.to_vec()));
        }
        let is_query_open = self.is_query_open();
        // Without the query service, Steam's weekly chart has the top hundred.
        if query.list == Some(StoreList::MostPlayed) && !is_query_open {
            let body = steam_search::fetch_most_played(self.http).await?;
            return Ok(Source::Apps(steam_search::parse_most_played(&body)?));
        }
        if self.asker == Asker::Background && is_query_open && has_same_list(query) {
            return Ok(plan_query(query, now_seconds()));
        }
        Ok(plan(query, is_query_open, now_seconds()))
    }

    /// The batch at `start`: a saved one while it is fresh, else the store's
    /// answer, else whatever was saved before.
    pub async fn batch(
        &self,
        source: &Source,
        start: u32,
        options: ReadOptions,
    ) -> CommandResult<Batch> {
        let key = source.key(self.asker);
        let lock = self.lock_for(&key);
        let _guard = lock.lock().await;
        let saved = self.load(&key, start).await?;
        let list_since = self.list_since(&key).await?;
        let is_fresh = saved
            .as_ref()
            .is_some_and(|saved| is_usable(saved.saved_at, list_since, options.is_continued));
        if is_fresh
            && !options.is_forced
            && let Some(batch) = saved
        {
            return self.with_ratings(&key, start, batch, options).await;
        }
        let fetched = match self.fetch(source, start).await {
            // Without details nobody knows a game's rating, so every one of
            // them would be left out: that is no answer.
            Ok(Fetched {
                missing_details: Some(error),
                ..
            }) if options.needs_ratings => Err(error),
            fetched => fetched,
        };
        match fetched {
            // Good enough to look at, but asked for again next time.
            Ok(fetched) if fetched.missing_details.is_some() => {
                self.without_repeats(&key, start, fetched).await
            }
            Ok(fetched) => {
                let batch = self.save(&key, start, fetched).await?;
                self.with_ratings(&key, start, batch, options).await
            }
            Err(error) => {
                if source.uses_query_service() && error.code == ErrorCode::Unauthorized {
                    tracing::warn!("Steam's store queries need a key now");
                    self.control.is_query_closed.store(true, Ordering::Relaxed);
                    return Err(error);
                }
                let Some(mut batch) = saved else {
                    return Err(error);
                };
                tracing::debug!(?error, "the store is out of reach, using a saved answer");
                batch.is_stale = true;
                self.with_ratings(&key, start, batch, options).await
            }
        }
    }

    fn lock_for(&self, key: &str) -> Arc<tokio::sync::Mutex<()>> {
        let mut locks = self
            .control
            .in_flight
            .lock()
            .expect("store list locks are never poisoned");
        // Nobody else holds a lock counted once.
        locks.retain(|_, lock| Arc::strong_count(lock) > 1);
        locks.entry(key.to_owned()).or_default().clone()
    }

    /// When the first batch of a list was read: later ones belong to it only
    /// if they were read after it.
    async fn list_since(&self, key: &str) -> CommandResult<i64> {
        Ok(sqlx::query_scalar!(
            "SELECT saved_at FROM store_batches WHERE query_key = ? ORDER BY start LIMIT 1",
            key
        )
        .fetch_optional(self.pool)
        .await?
        .unwrap_or(0))
    }

    async fn load(&self, key: &str, start: u32) -> CommandResult<Option<Batch>> {
        let row = sqlx::query!(
            r#"SELECT games, total, next_start, has_ratings AS "has_ratings: bool", saved_at
               FROM store_batches WHERE query_key = ? AND start = ?"#,
            key,
            start
        )
        .fetch_optional(self.pool)
        .await?;
        Ok(row.and_then(|row| {
            // Written by another version of Patina: read again.
            let games = serde_json::from_str(&row.games).ok()?;
            Some(Batch {
                games,
                total: u32::try_from(row.total).unwrap_or(0),
                next_start: row.next_start.and_then(|start| u32::try_from(start).ok()),
                is_stale: false,
                has_ratings: row.has_ratings,
                saved_at: row.saved_at,
            })
        }))
    }

    /// A batch without the games earlier batches of the list have: the
    /// store's lists move while they are read.
    async fn without_repeats(
        &self,
        key: &str,
        start: u32,
        fetched: Fetched,
    ) -> CommandResult<Batch> {
        let list_since = self.list_since(key).await?;
        let mut seen: HashSet<u64> = sqlx::query_scalar!(
            r#"SELECT CAST(ids.value AS INTEGER) AS "id!: i64" FROM store_batches, json_each(store_batches.app_ids) AS ids
               WHERE query_key = ? AND start < ? AND saved_at >= ?"#,
            key,
            start,
            list_since
        )
        .fetch_all(self.pool)
        .await?
        .into_iter()
        .filter_map(|id| u64::try_from(id).ok())
        .collect();
        let games: Vec<Option<StoreGame>> = fetched
            .games
            .into_iter()
            .map(|game| game.filter(|game| seen.insert(game.app_id)))
            .collect();
        // The first batch counted the whole list; a later one may count less.
        let first_total = sqlx::query_scalar!(
            "SELECT total FROM store_batches WHERE query_key = ? AND start = 0 AND start < ?",
            key,
            start
        )
        .fetch_optional(self.pool)
        .await?
        .and_then(|total| u32::try_from(total).ok());
        Ok(Batch {
            games,
            total: first_total.unwrap_or(fetched.total),
            next_start: fetched.next_start,
            is_stale: false,
            has_ratings: false,
            saved_at: now_seconds(),
        })
    }

    async fn save(&self, key: &str, start: u32, fetched: Fetched) -> CommandResult<Batch> {
        let batch = self.without_repeats(key, start, fetched).await?;
        let ids: Vec<u64> = batch
            .games
            .iter()
            .flatten()
            .map(|game| game.app_id)
            .collect();
        let games = serde_json::to_string(&batch.games).expect("games serialize");
        let ids = serde_json::to_string(&ids).expect("numbers serialize");
        sqlx::query!(
            "INSERT INTO store_batches (query_key, start, games, app_ids, total, next_start, saved_at)
             VALUES (?, ?, ?, ?, ?, ?, ?)
             ON CONFLICT (query_key, start) DO UPDATE SET games = excluded.games, app_ids = excluded.app_ids,
                 total = excluded.total, next_start = excluded.next_start, has_ratings = 0, saved_at = excluded.saved_at",
            key,
            start,
            games,
            ids,
            batch.total,
            batch.next_start,
            batch.saved_at
        )
        .execute(self.pool)
        .await?;
        if start == 0 {
            self.forget_old().await?;
        }
        Ok(batch)
    }

    async fn forget_old(&self) -> CommandResult<()> {
        let kept_since = now_seconds() - KEPT_FOR_SECONDS;
        sqlx::query!(
            "DELETE FROM store_batches WHERE saved_at < ? OR saved_at < (
                 SELECT saved_at FROM store_batches ORDER BY saved_at DESC LIMIT 1 OFFSET ?)",
            kept_since,
            KEPT_BATCHES
        )
        .execute(self.pool)
        .await?;
        Ok(())
    }

    /// Adds PEGI and USK ratings when the profile needs them. Without them
    /// an age limit could let a game through, so failing here is an error.
    async fn with_ratings(
        &self,
        key: &str,
        start: u32,
        mut batch: Batch,
        options: ReadOptions,
    ) -> CommandResult<Batch> {
        if !options.needs_ratings || batch.has_ratings {
            return Ok(batch);
        }
        self.add_ratings(&mut batch.games).await?;
        batch.has_ratings = true;
        let games = serde_json::to_string(&batch.games).expect("games serialize");
        sqlx::query!(
            "UPDATE store_batches SET games = ?, has_ratings = 1 WHERE query_key = ? AND start = ?",
            games,
            key,
            start
        )
        .execute(self.pool)
        .await?;
        Ok(batch)
    }

    pub async fn add_ratings(&self, games: &mut [Option<StoreGame>]) -> CommandResult<()> {
        let ids: Vec<u64> = games.iter().flatten().map(|game| game.app_id).collect();
        let [british, german] = RATING_COUNTRIES;
        let (british, german) =
            tokio::try_join!(self.items(&ids, british), self.items(&ids, german))?;
        for game in games.iter_mut().flatten() {
            for rated in [british.get(&game.app_id), german.get(&game.app_id)] {
                game.age_rating = game
                    .age_rating
                    .max(rated.and_then(|rated| rated.age_rating));
            }
        }
        Ok(())
    }

    /// Details by app id; an id without one is not a game.
    pub async fn items(
        &self,
        ids: &[u64],
        country: &str,
    ) -> CommandResult<HashMap<u64, StoreGame>> {
        let mut found = HashMap::new();
        for ids in ids.chunks(steam_search::ITEMS_BATCH) {
            self.control.service_gate.enter(self.asker).await?;
            let answer = steam_search::fetch_items(self.http, ids, country).await;
            self.control.service_gate.note(&answer);
            found.extend(steam_search::parse_items(&answer?)?);
        }
        Ok(found)
    }

    /// Art paths and reviews of up to `ASSETS_BATCH` apps, as the store
    /// writes them.
    pub async fn assets(&self, app_ids: &[&str]) -> CommandResult<String> {
        self.control.service_gate.enter(self.asker).await?;
        let answer = patina_metadata::steam_store::fetch_assets(self.http, app_ids).await;
        self.control.service_gate.note(&answer);
        Ok(answer?)
    }

    async fn fetch(&self, source: &Source, start: u32) -> CommandResult<Fetched> {
        match source {
            Source::Nothing => Ok(Fetched::nothing()),
            Source::Search {
                filters,
                has_suggestions,
                by_discount,
                rows,
            } => {
                let suggested = *has_suggestions && start == 0;
                let mut fetched = self.fetch_search(filters, start, *rows, suggested).await?;
                if *by_discount {
                    sort_by_discount(&mut fetched.games);
                }
                Ok(fetched)
            }
            Source::Query(filters) => {
                let page = self.fetch_query(filters, start).await?;
                Ok(Fetched {
                    next_start: next_start(start, BATCH_ROWS, &page),
                    total: page.total,
                    games: page.rows,
                    missing_details: None,
                })
            }
            Source::Discounts(filters, smallest) => {
                self.fetch_discounts(filters, *smallest, start).await
            }
            Source::Apps(ids) => self.fetch_apps(ids, start).await,
        }
    }

    async fn fetch_search(
        &self,
        filters: &SearchFilters,
        start: u32,
        rows: u32,
        has_suggestions: bool,
    ) -> CommandResult<Fetched> {
        let query = filters.query();
        let (page, suggested) = tokio::join!(self.fetch_search_page(&query, start, rows), async {
            if has_suggestions {
                self.fetch_suggestions(&filters.text).await
            } else {
                Vec::new()
            }
        });
        let page = page?;
        let next_start = next_start(start, rows, &page);
        let mut games = page.rows;
        let listed: HashSet<u64> = games.iter().flatten().map(|game| game.app_id).collect();
        let suggested_ids: Vec<u64> = suggested.iter().map(|(id, _)| *id).collect();
        let added: Vec<StoreGame> = suggested
            .into_iter()
            .filter(|(id, _)| !listed.contains(id))
            .map(|(app_id, title)| StoreGame {
                app_id,
                title,
                ..StoreGame::default()
            })
            .collect();
        let ids: Vec<u64> = added
            .iter()
            .chain(games.iter().flatten())
            .map(|game| game.app_id)
            .collect();
        let missing_details = match self
            .items(&ids, patina_metadata::steam_store::PRICE_COUNTRY)
            .await
        {
            Ok(mut details) => {
                let mut found: Vec<Option<StoreGame>> = added
                    .iter()
                    .filter_map(|game| details.remove(&game.app_id))
                    .map(Some)
                    .collect();
                found.extend(games.into_iter().map(|game| details.remove(&game?.app_id)));
                games = found;
                None
            }
            // The rows themselves say enough for a page. What a suggestion
            // is stays unknown, so it is left out.
            Err(error) => {
                tracing::debug!(?error, "could not read details of a search");
                Some(error)
            }
        };
        if has_suggestions {
            sort_matches(&mut games, &suggested_ids, &filters.text);
        }
        let extra = u32::try_from(added.len()).unwrap_or(0);
        Ok(Fetched {
            games,
            total: page.total + extra,
            next_start,
            missing_details,
        })
    }

    async fn fetch_search_page(
        &self,
        query: &str,
        start: u32,
        rows: u32,
    ) -> CommandResult<StoreRows> {
        let asker = match self.asker {
            Asker::Person if start > 0 => Asker::Reader,
            asker => asker,
        };
        self.control.search_gate.enter(asker).await?;
        self.control.gate.enter(asker).await?;
        let answer = steam_search::fetch_search_page(self.http, query, start, rows).await;
        // Its refusals say nothing about the other pages.
        self.control.search_gate.note(&answer);
        Ok(steam_search::parse_search_page(&answer?, now_seconds())?)
    }

    /// Only an addition to the search: a failure costs nothing else.
    async fn fetch_suggestions(&self, text: &str) -> Vec<(u64, String)> {
        if let Err(error) = self.control.gate.enter(self.asker).await {
            tracing::debug!(?error, "no turn for store suggestions");
            return Vec::new();
        }
        let answer = steam_search::fetch_suggestions(self.http, text).await;
        self.control.gate.note(&answer);
        match answer {
            Ok(html) => steam_search::parse_suggestions(&html),
            Err(error) => {
                tracing::debug!(?error, "could not read store suggestions");
                Vec::new()
            }
        }
    }

    async fn fetch_query(&self, filters: &QueryFilters, start: u32) -> CommandResult<StoreRows> {
        self.control.service_gate.enter(self.asker).await?;
        let answer = steam_search::fetch_query(self.http, filters, start, BATCH_ROWS).await;
        self.control.service_gate.note(&answer);
        let body = answer.map_err(|error| match error {
            // Both mean that the service is not for us any more.
            MetadataError::Unauthorized | MetadataError::NotFound => {
                CommandError::from(MetadataError::Unauthorized)
            }
            other => other.into(),
        })?;
        Ok(steam_search::parse_query(&body)?)
    }

    async fn fetch_discounts(
        &self,
        filters: &QueryFilters,
        smallest: u8,
        start: u32,
    ) -> CommandResult<Fetched> {
        let bands = discount_bands(smallest);
        let (band, row) = ((start / BAND_ROWS) as usize, start % BAND_ROWS);
        let Some(percent) = bands.get(band).copied() else {
            return Ok(Fetched::nothing());
        };
        let within = |percent: u8| QueryFilters {
            min_discount: Some(percent),
            ..filters.clone()
        };
        let whole = within(smallest);
        let banded = within(percent);
        // The first batch also counts the games of every band together.
        let (page, total) = tokio::try_join!(self.fetch_query(&banded, row), async {
            if start == 0 && percent != smallest {
                Ok(self.fetch_query(&whole, 0).await?.total)
            } else {
                Ok(0)
            }
        })?;
        let next_start = next_start(row, BATCH_ROWS, &page)
            .filter(|next| *next < BAND_ROWS)
            .map(|next| start - row + next)
            .or_else(|| {
                let next_band = u32::try_from(band + 1).ok()?;
                (band + 1 < bands.len()).then(|| next_band * BAND_ROWS)
            });
        let above = band
            .checked_sub(1)
            .map_or(i64::MAX, |band| i64::from(bands[band]));
        let mut games: Vec<Option<StoreGame>> = page
            .rows
            .into_iter()
            // Bigger discounts were in the bands before.
            .map(|game| game.filter(|game| game.discount_percent() < above))
            .collect();
        sort_by_discount(&mut games);
        Ok(Fetched {
            games,
            total: total.max(page.total),
            next_start,
            missing_details: None,
        })
    }

    async fn fetch_apps(&self, ids: &[u64], start: u32) -> CommandResult<Fetched> {
        let first = (start as usize).min(ids.len());
        let last = (first + BATCH_ROWS as usize).min(ids.len());
        let wanted = &ids[first..last];
        let mut found = self
            .items(wanted, patina_metadata::steam_store::PRICE_COUNTRY)
            .await?;
        Ok(Fetched {
            games: wanted.iter().map(|id| found.remove(id)).collect(),
            total: u32::try_from(ids.len()).unwrap_or(u32::MAX),
            next_start: (last < ids.len()).then_some(start + BATCH_ROWS),
            missing_details: None,
        })
    }

    /// A game some saved batch holds, without asking the store.
    pub async fn saved_game(&self, app_id: u64) -> CommandResult<Option<StoreGame>> {
        let id = i64::try_from(app_id).unwrap_or(i64::MAX);
        let games = sqlx::query_scalar!(
            "SELECT games FROM store_batches
             WHERE EXISTS (SELECT 1 FROM json_each(store_batches.app_ids) WHERE value = ?)
             ORDER BY saved_at DESC LIMIT 1",
            id
        )
        .fetch_optional(self.pool)
        .await?;
        Ok(games
            .and_then(|games| serde_json::from_str::<Vec<Option<StoreGame>>>(&games).ok())
            .into_iter()
            .flatten()
            .flatten()
            .find(|game| game.app_id == app_id))
    }
}

fn is_usable(saved_at: i64, list_since: i64, is_continued: bool) -> bool {
    let kept_for = if is_continued {
        SAME_LIST_FOR_SECONDS
    } else {
        FRESH_FOR_SECONDS
    };
    saved_at >= list_since && now_seconds() - saved_at < kept_for
}

fn next_start(start: u32, rows: u32, page: &StoreRows) -> Option<u32> {
    let next = start + rows;
    (!page.rows.is_empty() && next < page.total).then_some(next)
}

fn sort_by_discount(games: &mut [Option<StoreGame>]) {
    games.sort_by_key(|game| {
        std::cmp::Reverse(game.as_ref().map_or(0, StoreGame::discount_percent))
    });
}

/// What the store itself suggests for the text first, in its order: it knows
/// that `gta` is Grand Theft Auto. Then titles that match, the most reviewed
/// first, so a game nobody knows does not lead because its name is short.
/// The rest stay in the order of the search page.
fn sort_matches(games: &mut [Option<StoreGame>], suggested: &[u64], text: &str) {
    games.sort_by_key(|game| {
        let Some(game) = game else {
            return (usize::MAX, TITLE_OTHER, std::cmp::Reverse(0));
        };
        let place = suggested
            .iter()
            .position(|id| *id == game.app_id)
            .unwrap_or(usize::MAX);
        let rank = title_rank(&game.title, text);
        let reviews = if rank < TITLE_OTHER {
            game.review_count.unwrap_or(0)
        } else {
            0
        };
        (place, rank, std::cmp::Reverse(reviews))
    });
}

const TITLE_OTHER: u8 = 3;

/// 0 for the title itself, 1 for its beginning, 2 for the beginning of one
/// of its words, `TITLE_OTHER` for the rest.
fn title_rank(title: &str, text: &str) -> u8 {
    let (title_key, text_key) = (normalized_title(title), normalized_title(text));
    if text_key.is_empty() {
        return TITLE_OTHER;
    }
    if title_key == text_key {
        return 0;
    }
    if title_key.starts_with(&text_key) {
        return 1;
    }
    let words = |text: &str| format!(" {}", text.to_lowercase());
    if words(title).contains(&words(text.trim())) {
        return 2;
    }
    TITLE_OTHER
}

#[cfg(test)]
impl StoreReader<'_> {
    /// Saves a batch as if the store had just answered with it.
    pub async fn keep(
        &self,
        source: &Source,
        start: u32,
        games: Vec<Option<StoreGame>>,
        next_start: Option<u32>,
    ) {
        let fetched = Fetched {
            total: u32::try_from(games.len()).expect("small"),
            games,
            next_start,
            missing_details: None,
        };
        self.save(&source.key(self.asker), start, fetched)
            .await
            .expect("save");
    }

    /// As if every rating board had been asked.
    pub async fn mark_rated(&self) {
        sqlx::query("UPDATE store_batches SET has_ratings = 1")
            .execute(self.pool)
            .await
            .expect("mark");
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const NOW: i64 = 1_798_000_000;

    fn search(query: &StoreQuery) -> SearchFilters {
        match plan(query, true, NOW) {
            Source::Search { filters, .. } => filters,
            other => panic!("the search page was expected, not {other:?}"),
        }
    }

    #[test]
    fn text_and_prices_go_to_the_search_page() {
        let filters = search(&StoreQuery {
            text: "portal".to_owned(),
            min_year: Some(2000),
            sort: StoreSort::Reviews,
            ..StoreQuery::default()
        });
        assert_eq!(
            (filters.text.as_str(), filters.sort),
            ("portal", Some("Reviews_DESC"))
        );
        let filters = search(&StoreQuery {
            sort: StoreSort::PriceLow,
            min_discount: Some(20),
            ..StoreQuery::default()
        });
        assert!(filters.is_on_sale && filters.sort == Some("Price_ASC"));
        let filters = search(&StoreQuery {
            list: Some(StoreList::Free),
            ..StoreQuery::default()
        });
        assert_eq!(filters.max_price_cents, Some(0));
    }

    #[test]
    fn years_reviews_and_discounts_go_to_the_query_service() {
        let query = StoreQuery {
            list: Some(StoreList::Deals),
            sort: StoreSort::Discount,
            min_discount: Some(75),
            ..StoreQuery::default()
        };
        let Source::Discounts(_, smallest) = plan(&query, true, NOW) else {
            panic!("bands of discounts were expected");
        };
        assert_eq!(discount_bands(smallest), [90, 80, 75]);
        // Once the service wants a key, the search page does what it can.
        let Source::Search {
            filters,
            by_discount,
            ..
        } = plan(&query, false, NOW)
        else {
            panic!("the search page was expected");
        };
        assert!(filters.is_on_sale && by_discount);

        let query = StoreQuery {
            min_year: Some(1998),
            max_year: Some(1999),
            players: vec![PlayMode::Lan],
            ..StoreQuery::default()
        };
        let Source::Query(filters) = plan(&query, true, NOW) else {
            panic!("the query service was expected");
        };
        assert_eq!(filters.released_after, Some(883_612_800));
        assert_eq!(filters.released_before, Some(946_684_799));
        assert_eq!(filters.categories, [[47, 48]]);
    }

    #[test]
    fn four_on_one_pc_is_not_something_the_store_says() {
        let query = StoreQuery {
            players: vec![PlayMode::LocalFour],
            ..StoreQuery::default()
        };
        assert_eq!(plan(&query, true, NOW), Source::Nothing);
    }

    #[test]
    fn titles_that_begin_with_the_text_come_first() {
        assert_eq!(title_rank("The Portal™", "portal"), 0);
        assert_eq!(title_rank("Portal 2", "portal"), 1);
        assert_eq!(title_rank("ELDEN RING", "elden r"), 1);
        assert_eq!(title_rank("Bridge Constructor Portal", "portal"), 2);
        assert_eq!(title_rank("Teleportal", "portal"), TITLE_OTHER);
        assert_eq!(title_rank("Anything", "  "), TITLE_OTHER);
    }

    #[test]
    fn search_leads_with_what_the_store_suggests_then_with_known_games() {
        let game = |app_id: u64, title: &str, reviews: u32| {
            Some(StoreGame {
                app_id,
                title: title.to_owned(),
                review_count: Some(reviews),
                ..StoreGame::default()
            })
        };
        let mut games = vec![
            game(1, "Unrelated", 90_000),
            game(2, "Silk & Sorrow", 0),
            None,
            game(3, "Silk Roads", 46),
            game(4, "Another", 100_000),
            game(5, "Hollow Knight: Silksong", 413_000),
        ];
        sort_matches(&mut games, &[5], "silk");
        let order: Vec<u64> = games.iter().flatten().map(|game| game.app_id).collect();
        assert_eq!(order, [5, 3, 2, 1, 4]);
    }

    #[test]
    fn the_background_keeps_its_own_copy_of_a_list() {
        let source = plan(&StoreQuery::default(), true, NOW);
        assert_ne!(source.key(Asker::Person), source.key(Asker::Background));
    }
}
