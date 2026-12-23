//! The store catalog behind Discover: Steam's store front lists, their full
//! store pages, and Epic's free games. Keyless public endpoints only; images
//! are saved in the data folder because the webview loads local files only.

use std::collections::{BTreeSet, HashMap, HashSet};
use std::path::{Path, PathBuf};
use std::time::Duration;

use patina_metadata::epic;
use patina_metadata::steam_search::{ITEMS_BATCH, StoreGame};
use patina_metadata::steam_store::{self, FeaturedList, StoreAssets, StoreListing};
use sqlx::SqlitePool;
use tauri::{AppHandle, Emitter, Manager};

use crate::browse::{StoreList, StoreQuery};
use crate::db::now_seconds;
use crate::error::{CommandError, CommandResult};
use crate::state::AppState;
use crate::store_gate::Asker;
use crate::store_reader::{BATCH_ROWS, ReadOptions, StoreReader};

/// Carries whether an open Discover should show the change now: someone asked
/// for it, or it was still empty. Otherwise it waits for the next visit.
pub const CATALOG_CHANGED_EVENT: &str = "catalog-changed";
/// Store front lists change through the day; a visit after this finds new ones.
const LISTS_FRESH_FOR_SECONDS: i64 = 30 * 60;
const DETAILS_FRESH_FOR_SECONDS: i64 = 7 * 24 * 60 * 60;
const DETAILS_PER_RUN: i64 = 80;
/// Between two store pages, on top of the turns `StoreGate` gives.
const PAUSE_BETWEEN_PAGES: Duration = Duration::from_millis(1600);
const MAX_IMAGE_BYTES: u64 = 10 * 1024 * 1024;
const CATALOG_FOLDER: &str = "catalog";
const LISTS_CHECKED_KEY: &str = "catalog_lists_checked_at";
const SEARCH_CHECKED_KEY: &str = "catalog_search_checked_at";
/// Reviews and player counts move slowly; once a day is enough.
const RECEPTION_FRESH_FOR_SECONDS: i64 = 24 * 60 * 60;
/// Ten batched store calls a run.
const RECEPTION_PER_RUN: i64 = 400;
/// Player counts take a call each, so only the games most likely shown.
const PLAYERS_PER_RUN: usize = 120;
const PAUSE_BETWEEN_PLAYER_CALLS: Duration = Duration::from_millis(300);
/// AI disclosures rarely change; store pages count against Steam's limit.
const AI_CHECK_FRESH_FOR_SECONDS: i64 = 30 * 24 * 60 * 60;
const AI_CHECKS_PER_RUN: i64 = 40;
/// A store page that could not be read is asked for again after this long.
/// Undated, it would stay first in line and be asked for on every run.
const RETRY_AFTER_SECONDS: i64 = 60 * 60;
/// Steam is out of reach, not one page: the rest of the run would fail too.
const MAX_FAILURES_IN_A_ROW: usize = 3;
/// While the very first catalog fills, Discover hears of it this often.
const FIRST_FILL_NOTIFY_EVERY: usize = 10;
/// Batches further down a list that take turns, so each reading of the store
/// brings other games: one of this many.
const TURNS: u64 = 8;
const GENRES_PER_READING: usize = 5;
/// The genres in turn come from this many of the best liked.
const LIKED_GENRES: usize = 12;
/// A store game nobody asked about leaves the catalog this long after it
/// left every list.
const KEPT_AFTER_LEAVING_SECONDS: i64 = 21 * 24 * 60 * 60;
const FORGOTTEN_PER_RUN: i64 = 200;
const NEW_GAMES_PER_RUN: i64 = 400;

/// The date to give a row whose check failed, so that it is due again in
/// `RETRY_AFTER_SECONDS` instead of at once or in `fresh_for`.
fn date_for_retry(now: i64, fresh_for: i64) -> i64 {
    now - fresh_for + RETRY_AFTER_SECONDS
}

/// The Steam app id in a catalog id such as `steam:620`.
pub fn steam_app_id(catalog_id: &str) -> Option<u64> {
    catalog_id.strip_prefix("steam:")?.parse().ok()
}

/// When the store's lists were last read, in Unix seconds.
pub(crate) async fn store_read_at(pool: &SqlitePool) -> CommandResult<Option<i64>> {
    read_date(pool, SEARCH_CHECKED_KEY).await
}

async fn read_date(pool: &SqlitePool, key: &str) -> CommandResult<Option<i64>> {
    Ok(
        sqlx::query_scalar!("SELECT value FROM settings WHERE key = ?", key)
            .fetch_optional(pool)
            .await?
            .and_then(|value| value.parse().ok()),
    )
}

async fn save_date(pool: &SqlitePool, key: &str, date: i64) -> CommandResult<()> {
    let date = date.to_string();
    sqlx::query!(
        "INSERT INTO settings (key, value) VALUES (?, ?) ON CONFLICT (key) DO UPDATE SET value = excluded.value",
        key,
        date
    )
    .execute(pool)
    .await?;
    Ok(())
}

fn list_name(list: FeaturedList) -> &'static str {
    match list {
        FeaturedList::Specials => "specials",
        FeaturedList::ComingSoon => "coming_soon",
        FeaturedList::TopSellers => "top_sellers",
        FeaturedList::NewReleases => "new_releases",
    }
}

pub fn steam_id(app_id: &str) -> String {
    format!("steam:{app_id}")
}

/// A folder name for a catalog id: `steam:620` becomes `steam-620`.
pub(crate) fn image_folder(data_dir: &Path, id: &str) -> PathBuf {
    let safe: String = id
        .chars()
        .map(|character| {
            if character.is_ascii_alphanumeric() {
                character
            } else {
                '-'
            }
        })
        .collect();
    data_dir.join(CATALOG_FOLDER).join(safe)
}

/// Runs when Discover opens, and while it stays open; does nothing while
/// fresh. Discover hears of a real change only, and without being asked it
/// waits for the next visit: rows that reorder while someone reads them are
/// worse than rows an hour old. The very first catalog is the exception, as
/// there is nothing on screen to disturb.
pub async fn refresh(app: &AppHandle, is_forced: bool) -> CommandResult<()> {
    let state = app.state::<AppState>();
    let Some(is_first_fill) = refresh_fronts(app, &state, is_forced).await? else {
        return Ok(());
    };
    // Store pages take minutes, one by one. They have a lock of their own, so
    // asking for new lists meanwhile is not refused.
    let Ok(_guard) = state.store.details_lock.try_lock() else {
        return Ok(());
    };
    let shows_now = is_first_fill || is_forced;
    // Store pages left over from an interrupted run are read even while the
    // lists are fresh; with nothing pending this is one query.
    // Reviews come in a few batched calls and decide what Discover shows,
    // so they go before the slow page-by-page reads.
    let mut has_changed = refresh_reception(&state).await? > 0;
    has_changed |= refresh_details(app, is_first_fill).await? > 0;
    has_changed |= refresh_ai_disclosures(&state).await? > 0;
    forget_left_games(&state).await?;
    if has_changed {
        let _ = app.emit(CATALOG_CHANGED_EVENT, shows_now);
    }
    Ok(())
}

/// Reads the store's lists when they are old. Returns whether this is the
/// first time, or `None` when they are being read already.
async fn refresh_fronts(
    app: &AppHandle,
    state: &AppState,
    is_forced: bool,
) -> CommandResult<Option<bool>> {
    let Ok(_guard) = state.catalog_lock.try_lock() else {
        return Ok(None);
    };
    let is_fresh = |checked_at: Option<i64>| {
        checked_at.is_some_and(|at| now_seconds() - at < LISTS_FRESH_FOR_SECONDS)
    };
    let front_at = read_date(&state.pool, LISTS_CHECKED_KEY).await?;
    let is_first_fill = front_at.is_none();
    let mut has_changed = false;
    if is_forced || !is_fresh(front_at) {
        has_changed |= refresh_lists(state).await?;
    }
    // The longer lists have their own date, so they load once even while the
    // store front is fresh.
    if is_forced || !is_fresh(store_read_at(&state.pool).await?) {
        has_changed |= refresh_store_lists(state).await?;
    }
    // Also what an earlier visit could not read: with nothing left over both
    // are one query.
    match describe_new_games(state).await {
        Ok(count) => has_changed |= count > 0,
        Err(error) => tracing::warn!(?error, "could not read what new store games are"),
    }
    if has_limited_profile(&state.pool).await? {
        match rate_catalog(&background_reader(state)).await {
            Ok(count) => has_changed |= count > 0,
            Err(error) => tracing::warn!(?error, "could not read ratings of store games"),
        }
    }
    if has_changed {
        let _ = app.emit(CATALOG_CHANGED_EVENT, is_first_fill || is_forced);
    }
    Ok(Some(is_first_fill))
}

fn background_reader(state: &AppState) -> StoreReader<'_> {
    StoreReader {
        asker: Asker::Background,
        ..state.store_reader()
    }
}

/// Rates the catalog as soon as a profile gets a limit: until then Discover
/// leaves out every game whose rating is not known. A failure is made up for
/// by the next `refresh`.
pub async fn rate_for_limits(app: &AppHandle) -> CommandResult<()> {
    let state = app.state::<AppState>();
    let _guard = state.catalog_lock.lock().await;
    if !has_limited_profile(&state.pool).await? {
        return Ok(());
    }
    if rate_catalog(&background_reader(&state)).await? > 0 {
        let _ = app.emit(CATALOG_CHANGED_EVENT, false);
    }
    Ok(())
}

/// Asks every rating board about the games of the catalog that only the
/// American one was asked about. Returns how many it rated. A game the store
/// does not answer for stays unrated.
async fn rate_catalog(reader: &StoreReader<'_>) -> CommandResult<usize> {
    let unrated = sqlx::query_scalar!(
        r#"SELECT steam_app_id AS "steam_app_id!" FROM catalog_games
           WHERE steam_app_id IS NOT NULL AND is_game = 1 AND has_ratings = 0
           ORDER BY lists != '[]' DESC, seen_at DESC"#
    )
    .fetch_all(reader.pool)
    .await?;
    let ids: Vec<u64> = unrated.iter().filter_map(|id| id.parse().ok()).collect();
    let mut rated = 0;
    // Saved a batch at a time: what was read stays when a later one fails.
    for ids in ids.chunks(ITEMS_BATCH) {
        let mut games: Vec<Option<StoreGame>> = reader
            .items(ids, steam_store::PRICE_COUNTRY)
            .await?
            .into_values()
            .map(Some)
            .collect();
        reader.add_ratings(&mut games).await?;
        rated += games.len();
        save_ratings(reader.pool, &games).await?;
    }
    Ok(rated)
}

async fn save_ratings(pool: &SqlitePool, games: &[Option<StoreGame>]) -> CommandResult<()> {
    let mut transaction = pool.begin().await?;
    for game in games.iter().flatten() {
        upsert_store_game(&mut transaction, game, &BTreeSet::new(), true).await?;
    }
    transaction.commit().await?;
    Ok(())
}

/// The store front gives titles and prices only. What a game is, its rating
/// and its adult content come here, before a row shows it; the full store
/// pages take much longer. Returns how many games it looked at.
async fn describe_new_games(state: &AppState) -> CommandResult<usize> {
    let new = sqlx::query!(
        r#"SELECT id AS "id!", steam_app_id AS "steam_app_id!" FROM catalog_games
           WHERE steam_app_id IS NOT NULL AND is_game = 1 AND details_at IS NULL AND store_tags = '[]'
           ORDER BY seen_at DESC LIMIT ?"#,
        NEW_GAMES_PER_RUN
    )
    .fetch_all(&state.pool)
    .await?;
    if new.is_empty() {
        return Ok(0);
    }
    let ids: Vec<u64> = new
        .iter()
        .filter_map(|row| row.steam_app_id.parse().ok())
        .collect();
    let reader = background_reader(state);
    let mut found: Vec<Option<StoreGame>> = reader
        .items(&ids, steam_store::PRICE_COUNTRY)
        .await?
        .into_values()
        .map(Some)
        .collect();
    let has_ratings = has_limited_profile(&state.pool).await?;
    if has_ratings {
        reader.add_ratings(&mut found).await?;
    }
    let mut transaction = state.pool.begin().await?;
    let games: HashSet<u64> = found.iter().flatten().map(|game| game.app_id).collect();
    for game in found.iter().flatten() {
        upsert_store_game(&mut transaction, game, &BTreeSet::new(), has_ratings).await?;
    }
    for row in &new {
        let is_game = row
            .steam_app_id
            .parse()
            .is_ok_and(|app_id| games.contains(&app_id));
        if !is_game {
            // DLC, a demo, or a page nobody can open.
            sqlx::query!("UPDATE catalog_games SET is_game = 0 WHERE id = ?", row.id)
                .execute(&mut *transaction)
                .await?;
        }
    }
    transaction.commit().await?;
    Ok(new.len())
}

/// Reads store pages for Steam's AI-generated content disclosure, games on
/// the store front first. Returns how many games got another answer.
async fn refresh_ai_disclosures(state: &AppState) -> CommandResult<usize> {
    let stale_before = now_seconds() - AI_CHECK_FRESH_FOR_SECONDS;
    let pending = sqlx::query!(
        r#"SELECT id AS "id!", steam_app_id AS "steam_app_id!", has_ai_content AS "has_ai_content: bool"
           FROM catalog_games
           WHERE steam_app_id IS NOT NULL AND is_game = 1 AND (ai_checked_at IS NULL OR ai_checked_at < ?)
           ORDER BY lists != '[]' DESC, popular_rank IS NOT NULL DESC, seen_at DESC
           LIMIT ?"#,
        stale_before,
        AI_CHECKS_PER_RUN
    )
    .fetch_all(&state.pool)
    .await?;
    let mut changed = 0;
    let mut failures_in_a_row = 0;
    for row in &pending {
        tokio::time::sleep(PAUSE_BETWEEN_PAGES).await;
        state.store.gate.enter(Asker::Background).await?;
        let fetched = steam_store::fetch_store_page(&state.http, &row.steam_app_id).await;
        state.store.gate.note(&fetched);
        let (has_ai_content, now) = match fetched {
            Ok(page) => {
                failures_in_a_row = 0;
                (steam_store::has_ai_disclosure(&page), now_seconds())
            }
            Err(error) => {
                tracing::debug!(?error, "could not read a store page");
                failures_in_a_row += 1;
                let retry = date_for_retry(now_seconds(), AI_CHECK_FRESH_FOR_SECONDS);
                (row.has_ai_content, retry)
            }
        };
        changed += usize::from(has_ai_content != row.has_ai_content);
        sqlx::query!(
            "UPDATE catalog_games SET has_ai_content = ?, ai_checked_at = ? WHERE id = ?",
            has_ai_content,
            now,
            row.id
        )
        .execute(&state.pool)
        .await?;
        if failures_in_a_row >= MAX_FAILURES_IN_A_ROW {
            break;
        }
    }
    Ok(changed)
}

/// Reads Steam's user reviews and players now for games not checked today.
/// A failed call only costs those games' signals until the next run.
/// Returns how many games got an answer.
async fn refresh_reception(state: &AppState) -> CommandResult<usize> {
    let stale_before = now_seconds() - RECEPTION_FRESH_FOR_SECONDS;
    let pending = sqlx::query!(
        r#"SELECT id AS "id!", steam_app_id AS "steam_app_id!", is_coming_soon AS "is_coming_soon: bool"
           FROM catalog_games
           WHERE steam_app_id IS NOT NULL AND (reception_at IS NULL OR reception_at < ?)
           ORDER BY lists != '[]' DESC, seen_at DESC
           LIMIT ?"#,
        stale_before,
        RECEPTION_PER_RUN
    )
    .fetch_all(&state.pool)
    .await?;
    let app_ids: Vec<&str> = pending
        .iter()
        .map(|row| row.steam_app_id.as_str())
        .collect();
    let mut reviews = HashMap::new();
    let mut answered: HashSet<&str> = HashSet::new();
    let reader = background_reader(state);
    for batch in app_ids.chunks(steam_store::ASSETS_BATCH) {
        let parsed = reader
            .assets(batch)
            .await
            .and_then(|body| Ok(steam_store::parse_reviews(&body)?));
        match parsed {
            Ok(found) => {
                answered.extend(batch);
                reviews.extend(found);
            }
            Err(error) => tracing::debug!(?error, "could not read store reviews"),
        }
    }
    let mut updated = 0;
    let mut players_left = PLAYERS_PER_RUN;
    for row in &pending {
        let Some(summary) = reviews.get(&row.steam_app_id) else {
            // Steam answered and has no reviews of it: not asked again today.
            if answered.contains(row.steam_app_id.as_str()) {
                mark_reception_checked(state, &row.id).await?;
            }
            continue;
        };
        updated += 1;
        // Unreleased games have no players; skip the call.
        let players = if row.is_coming_soon || players_left == 0 {
            None
        } else {
            players_left -= 1;
            tokio::time::sleep(PAUSE_BETWEEN_PLAYER_CALLS).await;
            current_players(state, &row.steam_app_id).await
        };
        let now = now_seconds();
        let percent = summary.percent_positive.map(i64::from);
        let count = i64::from(summary.review_count);
        let players = players.map(i64::from);
        sqlx::query!(
            "UPDATE catalog_games SET percent_positive = ?, user_review_count = ?,
                 current_players = coalesce(?, current_players), reception_at = ?
             WHERE id = ?",
            percent,
            count,
            players,
            now,
            row.id
        )
        .execute(&state.pool)
        .await?;
    }
    Ok(updated)
}

async fn mark_reception_checked(state: &AppState, id: &str) -> CommandResult<()> {
    let now = now_seconds();
    sqlx::query!(
        "UPDATE catalog_games SET reception_at = ? WHERE id = ?",
        now,
        id
    )
    .execute(&state.pool)
    .await?;
    Ok(())
}

async fn current_players(state: &AppState, app_id: &str) -> Option<u32> {
    let read = async {
        let gate = &state.store.service_gate;
        gate.enter(Asker::Background).await?;
        let answer = steam_store::fetch_current_players(&state.http, app_id).await;
        gate.note(&answer);
        CommandResult::Ok(steam_store::parse_current_players(&answer?)?)
    };
    read.await
        .inspect_err(|error| tracing::debug!(?error, "could not read a player count"))
        .ok()
        .flatten()
}

/// Returns whether any list was read.
async fn refresh_lists(state: &AppState) -> CommandResult<bool> {
    let steam = refresh_steam_lists(state).await;
    if let Err(error) = &steam {
        tracing::warn!(?error, "could not read the Steam store front");
    }

    let free = refresh_free_games(state).await;
    if let Err(error) = &free {
        tracing::warn!(?error, "could not read Epic free games");
    }
    // Offline, the next open tries again instead of waiting for the lists to age.
    if steam.is_ok() {
        save_date(&state.pool, LISTS_CHECKED_KEY, now_seconds()).await?;
    }
    Ok(steam.is_ok() || free.is_ok())
}

/// A list Discover fills its rows from.
struct FeedList {
    /// Its name in `catalog_games.lists`.
    name: String,
    query: StoreQuery,
    /// First rows of the batches to read.
    starts: Vec<u32>,
}

/// What to read this time. The first rows of a list stay, others take turns
/// with `seed`, so each reading brings games the last one did not.
fn feed_lists(liked: &[(String, u32)], seed: i64) -> Vec<FeedList> {
    let turn = |name: &str| {
        let hash = blake3::hash(format!("{seed} {name}").as_bytes());
        u64::from_le_bytes(hash.as_bytes()[..8].try_into().expect("eight bytes"))
    };
    let first = |batches: u32| (0..batches).map(|batch| batch * BATCH_ROWS);
    let later = |name: &str| {
        let batch = 2 + u32::try_from(turn(name) % TURNS).unwrap_or(0);
        batch * BATCH_ROWS
    };
    let list = |list: StoreList| StoreQuery {
        list: Some(list),
        ..StoreQuery::default()
    };
    let feed = |name: &str, query: StoreQuery, batches: u32, has_turn: bool| FeedList {
        name: name.to_owned(),
        query,
        starts: first(batches)
            .chain(has_turn.then(|| later(name)))
            .collect(),
    };
    let mut lists = vec![
        feed("top_sellers", list(StoreList::TopSellers), 2, false),
        feed("deals", list(StoreList::Deals), 2, true),
        feed("popular_new", list(StoreList::PopularNew), 2, false),
        feed("most_played", list(StoreList::MostPlayed), 2, false),
        feed("top_rated", list(StoreList::TopRated), 1, true),
        feed("upcoming", list(StoreList::Upcoming), 2, false),
        feed("free", list(StoreList::Free), 1, true),
        feed(
            "under_price",
            StoreQuery {
                max_price_cents: Some(crate::discover::LOW_PRICE_CENTS),
                ..list(StoreList::TopSellers)
            },
            1,
            true,
        ),
    ];
    let mut genres: Vec<&(String, u32)> = liked.iter().take(LIKED_GENRES).collect();
    genres.sort_by_key(|(name, _)| turn(name));
    lists.extend(
        genres
            .into_iter()
            .take(GENRES_PER_READING)
            .map(|(name, tag)| {
                feed(
                    &format!("{}{name}", crate::discover::GENRE_LIST_PREFIX),
                    StoreQuery {
                        tags: vec![*tag],
                        ..list(StoreList::TopSellers)
                    },
                    1,
                    false,
                )
            }),
    );
    lists
}

/// Tags of the store that the profile likes, else its big genres.
async fn liked_tags(state: &AppState) -> CommandResult<Vec<(String, u32)>> {
    let tags = crate::browse::english_tags(&state.pool, &state.http).await?;
    let liked = crate::discover::liked_features(&state.pool, &state.profile_id()).await?;
    let found: Vec<(String, u32)> = liked
        .iter()
        .filter_map(|name| {
            let tag = tags
                .iter()
                .find(|tag| tag.name.eq_ignore_ascii_case(name))?;
            Some((tag.name.clone(), tag.id))
        })
        .collect();
    if found.len() >= GENRES_PER_READING {
        return Ok(found);
    }
    let mut all = found;
    for tag in crate::browse::big_genres(&tags) {
        if !all.iter().any(|(_, id)| *id == tag.id) {
            all.push((tag.name, tag.id));
        }
    }
    Ok(all)
}

/// Reads the store's longer lists into the catalog. A list that could not be
/// read keeps the games it had. Returns whether any list was read.
async fn refresh_store_lists(state: &AppState) -> CommandResult<bool> {
    let reader = background_reader(state);
    let read_at = now_seconds();
    let lists = feed_lists(&liked_tags(state).await?, read_at);
    let needs_ratings = has_limited_profile(&state.pool).await?;
    let mut read: Vec<(String, Vec<StoreGame>)> = Vec::new();
    let mut failures_in_a_row = 0;
    for list in lists {
        match read_feed_list(&reader, &list, needs_ratings).await {
            Ok(games) => {
                failures_in_a_row = 0;
                read.push((list.name, games));
            }
            Err(error) => {
                tracing::warn!(?error, list = list.name, "could not read a store list");
                failures_in_a_row += 1;
                if failures_in_a_row >= MAX_FAILURES_IN_A_ROW {
                    break;
                }
            }
        }
    }
    if read.is_empty() {
        return Ok(false);
    }
    save_feed_lists(&state.pool, &read, needs_ratings).await?;
    // Undated after a break, so that the next visit tries again.
    if failures_in_a_row < MAX_FAILURES_IN_A_ROW {
        save_date(&state.pool, SEARCH_CHECKED_KEY, read_at).await?;
    }
    Ok(true)
}

async fn has_limited_profile(pool: &SqlitePool) -> CommandResult<bool> {
    Ok(sqlx::query_scalar!(
        r#"SELECT EXISTS (SELECT 1 FROM profiles WHERE is_child = 1 OR age_limit IS NOT NULL) AS "is_limited!: bool""#
    )
    .fetch_one(pool)
    .await?)
}

async fn read_feed_list(
    reader: &StoreReader<'_>,
    list: &FeedList,
    needs_ratings: bool,
) -> CommandResult<Vec<StoreGame>> {
    let mut source = reader.source(&list.query, &[]).await?;
    let options = ReadOptions {
        is_forced: true,
        needs_ratings,
        ..ReadOptions::default()
    };
    let mut games = Vec::new();
    for (index, start) in list.starts.iter().enumerate() {
        let was_open = reader.is_query_open();
        let mut batch = reader.batch(&source, *start, options).await;
        if index == 0 && batch.is_err() && was_open && !reader.is_query_open() {
            source = reader.source(&list.query, &[]).await?;
            batch = reader.batch(&source, *start, options).await;
        }
        let batch = batch?;
        if batch.is_stale {
            return Err(CommandError::new(
                crate::error::ErrorCode::Network,
                "the store is out of reach",
            ));
        }
        games.extend(
            batch
                .games
                .into_iter()
                .flatten()
                .filter(|game| game.has_details && !game.is_software()),
        );
    }
    Ok(games)
}

async fn save_feed_lists(
    pool: &SqlitePool,
    read: &[(String, Vec<StoreGame>)],
    has_ratings: bool,
) -> CommandResult<()> {
    let mut games: HashMap<u64, (&StoreGame, BTreeSet<&str>)> = HashMap::new();
    for (name, listed) in read {
        for game in listed {
            games
                .entry(game.app_id)
                .or_insert_with(|| (game, BTreeSet::new()))
                .1
                .insert(name);
        }
    }
    let mut transaction = pool.begin().await?;
    let names: Vec<&str> = read.iter().map(|(name, _)| name.as_str()).collect();
    // Genres take turns, so last time's go whatever was read now.
    let genres = format!("{}%", crate::discover::GENRE_LIST_PREFIX);
    leave_lists(&mut transaction, &names, &genres).await?;
    if read.iter().any(|(name, _)| name == "upcoming") {
        sqlx::query!("UPDATE catalog_games SET popular_rank = NULL WHERE popular_rank IS NOT NULL")
            .execute(&mut *transaction)
            .await?;
    }
    for (game, names) in games.values() {
        upsert_store_game(&mut transaction, game, names, has_ratings).await?;
    }
    for (_, listed) in read.iter().filter(|(name, _)| name == "upcoming") {
        for (rank, game) in listed.iter().enumerate() {
            let id = steam_id(&game.app_id.to_string());
            let rank = i64::try_from(rank).unwrap_or(i64::MAX);
            sqlx::query!(
                "UPDATE catalog_games SET popular_rank = ? WHERE id = ?",
                rank,
                id
            )
            .execute(&mut *transaction)
            .await?;
        }
    }
    transaction.commit().await?;
    Ok(())
}

/// Takes every game off the lists named, and off those like `pattern`. A
/// game that left a list keeps its page.
async fn leave_lists(
    connection: &mut sqlx::SqliteConnection,
    names: &[&str],
    pattern: &str,
) -> CommandResult<()> {
    let names = serde_json::to_string(names).expect("strings serialize");
    sqlx::query!(
        "UPDATE catalog_games SET lists = (
             SELECT json_group_array(value) FROM json_each(catalog_games.lists)
             WHERE value NOT IN (SELECT value FROM json_each(?)) AND value NOT LIKE ?)
         WHERE lists <> '[]'",
        names,
        pattern
    )
    .execute(connection)
    .await?;
    Ok(())
}

/// Adds a game to the catalog, or brings it up to date, with what a list or
/// a batch of details says. The store page, read later, says more: what it
/// said before stays, except for what moves, such as prices and reviews.
/// `has_ratings`: every rating board was asked, not only the American one.
async fn upsert_store_game(
    connection: &mut sqlx::SqliteConnection,
    game: &StoreGame,
    lists: &BTreeSet<&str>,
    has_ratings: bool,
) -> CommandResult<()> {
    let app_id = game.app_id.to_string();
    let id = steam_id(&app_id);
    let store_url = steam_store::store_page_url(&app_id);
    let json = |list: &[String]| serde_json::to_string(list).expect("strings serialize");
    let (genres, tags) = (json(&game.genres()), json(&game.play_modes()));
    let store_tags = serde_json::to_string(&game.tag_ids).expect("numbers serialize");
    let lists = serde_json::to_string(lists).expect("strings serialize");
    let price = game.price.as_ref();
    let currency = price.map(|price| price.currency.as_str());
    let final_cents = price.map(|price| price.final_cents);
    let initial_cents = price.map(|price| price.initial_cents);
    let discount = price.map(|price| price.discount_percent);
    let is_adult = game.is_adult();
    let (release_year, original_year) = (game.release_year(), game.original_year());
    let age_rating = game.age_rating.map(i64::from);
    let percent = game.percent_positive.map(i64::from);
    let review_count = game.review_count.map(i64::from);
    let now = now_seconds();
    // Lists are added to the ones that were not read this time.
    sqlx::query!(
        "INSERT INTO catalog_games (id, title, platforms, genres, tags, store_tags, store_url, release_year, release_date,
             is_coming_soon, is_adult, age_rating, currency, price_cents, original_price_cents, discount_percent,
             discount_ends_at, is_free, percent_positive, user_review_count, lists, steam_app_id, seen_at,
             has_ratings, original_year)
         VALUES (?, ?, '[\"pc\"]', ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?)
         ON CONFLICT (id) DO UPDATE SET
             title = excluded.title,
             genres = CASE WHEN catalog_games.genres = '[]' THEN excluded.genres ELSE catalog_games.genres END,
             tags = CASE WHEN catalog_games.tags = '[]' THEN excluded.tags ELSE catalog_games.tags END,
             store_tags = excluded.store_tags,
             release_year = coalesce(excluded.release_year, catalog_games.release_year),
             release_date = coalesce(excluded.release_date, catalog_games.release_date),
             is_coming_soon = excluded.is_coming_soon,
             is_adult = max(catalog_games.is_adult, excluded.is_adult),
             age_rating = nullif(max(coalesce(catalog_games.age_rating, -1), coalesce(excluded.age_rating, -1)), -1),
             currency = coalesce(excluded.currency, catalog_games.currency),
             price_cents = coalesce(excluded.price_cents, catalog_games.price_cents),
             original_price_cents = coalesce(excluded.original_price_cents, catalog_games.original_price_cents),
             discount_percent = coalesce(excluded.discount_percent, catalog_games.discount_percent),
             discount_ends_at = excluded.discount_ends_at,
             is_free = excluded.is_free,
             percent_positive = excluded.percent_positive,
             user_review_count = coalesce(excluded.user_review_count, catalog_games.user_review_count),
             lists = (SELECT json_group_array(value) FROM (
                 SELECT value FROM json_each(catalog_games.lists) UNION SELECT value FROM json_each(excluded.lists))),
             has_ratings = max(catalog_games.has_ratings, excluded.has_ratings),
             original_year = coalesce(excluded.original_year, catalog_games.original_year),
             seen_at = excluded.seen_at",
        id,
        game.title,
        genres,
        tags,
        store_tags,
        store_url,
        release_year,
        game.release_date,
        game.is_coming_soon,
        is_adult,
        age_rating,
        currency,
        final_cents,
        initial_cents,
        discount,
        game.discount_ends_at,
        game.is_free,
        percent,
        review_count,
        lists,
        app_id,
        now,
        has_ratings,
        original_year
    )
    .execute(connection)
    .await?;
    Ok(())
}

/// Brings one Steam game into the catalog when it is not there: someone
/// opened it, wants it or judged it. Does nothing for other keys. A game that
/// is there is rated when a profile's limits need that.
pub async fn ensure_game(reader: &StoreReader<'_>, catalog_id: &str) -> CommandResult<()> {
    let Some(app_id) = steam_app_id(catalog_id) else {
        return Ok(());
    };
    let has_ratings = sqlx::query_scalar!(
        r#"SELECT has_ratings AS "has_ratings: bool" FROM catalog_games WHERE id = ?"#,
        catalog_id
    )
    .fetch_optional(reader.pool)
    .await?;
    let needs_ratings = has_limited_profile(reader.pool).await?;
    if let Some(has_ratings) = has_ratings {
        // Without them the game stays hidden from a limited profile, and the
        // others can open it all the same.
        if needs_ratings
            && !has_ratings
            && let Err(error) = rate_game(reader, app_id).await
        {
            tracing::warn!(?error, "could not read the ratings of a store game");
        }
        return Ok(());
    }
    // Games come from a page that was just read, so most need no call.
    let saved = reader
        .saved_game(app_id)
        .await?
        .filter(|game| game.has_details);
    let game = match saved {
        Some(game) => game,
        None => reader
            .items(&[app_id], steam_store::PRICE_COUNTRY)
            .await?
            .remove(&app_id)
            .ok_or_else(|| CommandError::not_found("store game"))?,
    };
    let mut game = [Some(game)];
    if needs_ratings {
        reader.add_ratings(&mut game).await?;
    }
    let mut connection = reader.pool.acquire().await?;
    for game in game.iter().flatten() {
        upsert_store_game(&mut connection, game, &BTreeSet::new(), needs_ratings).await?;
    }
    Ok(())
}

async fn rate_game(reader: &StoreReader<'_>, app_id: u64) -> CommandResult<()> {
    let mut game = [reader
        .items(&[app_id], steam_store::PRICE_COUNTRY)
        .await?
        .remove(&app_id)];
    reader.add_ratings(&mut game).await?;
    save_ratings(reader.pool, &game).await
}

/// Like `ensure_game`, and reads the store page of a game that has none yet,
/// for its description and art. What is known is enough when that fails.
pub async fn ensure_details(state: &AppState, catalog_id: &str) -> CommandResult<()> {
    ensure_game(&state.store_reader(), catalog_id).await?;
    let app_id = sqlx::query_scalar!(
        "SELECT steam_app_id FROM catalog_games WHERE id = ? AND details_at IS NULL",
        catalog_id
    )
    .fetch_optional(&state.pool)
    .await?
    .flatten();
    let Some(app_id) = app_id else {
        return Ok(());
    };
    if let Err(error) = read_details(state, catalog_id, &app_id).await {
        tracing::debug!(?error, "could not read the store page of an opened game");
    }
    Ok(())
}

async fn read_details(state: &AppState, id: &str, app_id: &str) -> CommandResult<()> {
    let ids = [app_id];
    let (listing, assets) = tokio::join!(
        fetch_listing(state, app_id, Asker::Person),
        fetch_assets(state, &ids, Asker::Person)
    );
    match listing? {
        Some(listing) => save_listing(state, id, app_id, &listing, assets.get(app_id)).await,
        None => mark_checked(state, id, now_seconds()).await,
    }
}

/// Removes store games that left every list weeks ago and that nobody
/// wishlisted, picked or judged, with their pictures.
async fn forget_left_games(state: &AppState) -> CommandResult<()> {
    let left_before = now_seconds() - KEPT_AFTER_LEAVING_SECONDS;
    let left = sqlx::query_scalar!(
        r#"DELETE FROM catalog_games WHERE id IN (
             SELECT id FROM catalog_games c
             WHERE c.id LIKE 'steam:%' AND c.lists = '[]' AND c.popular_rank IS NULL AND c.seen_at < ?
               AND NOT EXISTS (SELECT 1 FROM wishlist w WHERE w.catalog_id = c.id)
               AND NOT EXISTS (SELECT 1 FROM taste_seeds t WHERE t.catalog_id = c.id)
               AND NOT EXISTS (SELECT 1 FROM taste_feedback f WHERE f.item_key = c.id)
             LIMIT ?)
           RETURNING id AS "id!""#,
        left_before,
        FORGOTTEN_PER_RUN
    )
    .fetch_all(&state.pool)
    .await?;
    for id in left {
        let folder = image_folder(&state.paths.data_dir, &id);
        match tokio::fs::remove_dir_all(&folder).await {
            Err(error) if error.kind() != std::io::ErrorKind::NotFound => {
                tracing::debug!(%error, "could not remove a forgotten game's pictures");
            }
            _ => {}
        }
    }
    Ok(())
}

async fn refresh_steam_lists(state: &AppState) -> CommandResult<()> {
    state.store.gate.enter(Asker::Background).await?;
    let answer = steam_store::fetch_featured(&state.http).await;
    state.store.gate.note(&answer);
    let body = answer?;
    let games = steam_store::parse_featured(&body)?;
    let mut lists: HashMap<String, BTreeSet<&'static str>> = HashMap::new();
    for game in &games {
        lists
            .entry(game.app_id.clone())
            .or_default()
            .insert(list_name(game.list));
    }
    let now = now_seconds();
    let mut transaction = state.pool.begin().await?;
    let names = [
        FeaturedList::Specials,
        FeaturedList::ComingSoon,
        FeaturedList::TopSellers,
        FeaturedList::NewReleases,
    ]
    .map(list_name);
    leave_lists(&mut transaction, &names, "").await?;
    for game in &games {
        let id = steam_id(&game.app_id);
        let game_lists =
            serde_json::to_string(&lists.get(&game.app_id)).expect("strings serialize");
        let store_url = steam_store::store_page_url(&game.app_id);
        let (currency, final_cents, initial_cents, discount) = match &game.price {
            Some(price) => (
                Some(price.currency.clone()),
                Some(price.final_cents),
                Some(price.initial_cents),
                Some(price.discount_percent),
            ),
            None => (None, None, None, None),
        };
        let is_coming_soon = game.list == FeaturedList::ComingSoon;
        sqlx::query!(
            "INSERT INTO catalog_games (id, title, platforms, store_url, currency, price_cents, original_price_cents,
                 discount_percent, discount_ends_at, is_coming_soon, lists, steam_app_id, seen_at)
             VALUES (?, ?, '[\"pc\"]', ?, ?, ?, ?, ?, ?, ?, ?, ?, ?)
             ON CONFLICT (id) DO UPDATE SET
                 title = excluded.title,
                 currency = coalesce(excluded.currency, catalog_games.currency),
                 price_cents = coalesce(excluded.price_cents, catalog_games.price_cents),
                 original_price_cents = coalesce(excluded.original_price_cents, catalog_games.original_price_cents),
                 discount_percent = coalesce(excluded.discount_percent, catalog_games.discount_percent),
                 discount_ends_at = excluded.discount_ends_at,
                 is_coming_soon = max(catalog_games.is_coming_soon, excluded.is_coming_soon),
                 lists = (SELECT json_group_array(value) FROM (
                     SELECT value FROM json_each(catalog_games.lists) UNION SELECT value FROM json_each(excluded.lists))),
                 seen_at = excluded.seen_at",
            id,
            game.title,
            store_url,
            currency,
            final_cents,
            initial_cents,
            discount,
            game.discount_ends_at,
            is_coming_soon,
            game_lists,
            game.app_id,
            now
        )
        .execute(&mut *transaction)
        .await?;
    }
    transaction.commit().await?;
    Ok(())
}

/// Reads full store pages for catalog games that have none or an old one,
/// wishlisted games first so price drops and release dates stay current.
/// Returns how many store pages it read.
async fn refresh_details(app: &AppHandle, is_first_fill: bool) -> CommandResult<usize> {
    let state = app.state::<AppState>();
    let stale_before = now_seconds() - DETAILS_FRESH_FOR_SECONDS;
    let pending = sqlx::query!(
        r#"SELECT c.id AS "id!", c.steam_app_id AS "steam_app_id!"
           FROM catalog_games c
           WHERE c.steam_app_id IS NOT NULL AND (c.details_at IS NULL OR c.details_at < ?)
           ORDER BY (SELECT count(*) FROM wishlist w WHERE w.catalog_id = c.id) DESC, c.lists != '[]' DESC, c.seen_at DESC
           LIMIT ?"#,
        stale_before,
        DETAILS_PER_RUN
    )
    .fetch_all(&state.pool)
    .await?;
    let app_ids: Vec<&str> = pending
        .iter()
        .map(|row| row.steam_app_id.as_str())
        .collect();
    let assets = fetch_assets(&state, &app_ids, Asker::Background).await;
    let mut read = 0;
    let mut failures_in_a_row = 0;
    for (index, row) in pending.iter().enumerate() {
        match fetch_listing(&state, &row.steam_app_id, Asker::Background).await {
            Ok(Some(listing)) => {
                let art = assets.get(&row.steam_app_id);
                save_listing(&state, &row.id, &row.steam_app_id, &listing, art).await?;
                read += 1;
                failures_in_a_row = 0;
            }
            Ok(None) => {
                mark_checked(&state, &row.id, now_seconds()).await?;
                failures_in_a_row = 0;
            }
            Err(error) => {
                tracing::debug!(?error, "could not read a store page");
                let retry = date_for_retry(now_seconds(), DETAILS_FRESH_FOR_SECONDS);
                mark_checked(&state, &row.id, retry).await?;
                failures_in_a_row += 1;
                if failures_in_a_row >= MAX_FAILURES_IN_A_ROW {
                    break;
                }
            }
        }
        if is_first_fill && (index + 1) % FIRST_FILL_NOTIFY_EVERY == 0 {
            let _ = app.emit(CATALOG_CHANGED_EVENT, true);
        }
        tokio::time::sleep(PAUSE_BETWEEN_PAGES).await;
    }
    Ok(read)
}

/// Art paths for every pending app, a batch per call. A failed batch only
/// costs its covers: the fixed paths are tried instead.
async fn fetch_assets(
    state: &AppState,
    app_ids: &[&str],
    asker: Asker,
) -> HashMap<String, StoreAssets> {
    let reader = StoreReader {
        asker,
        ..state.store_reader()
    };
    let mut assets = HashMap::new();
    for batch in app_ids.chunks(steam_store::ASSETS_BATCH) {
        let parsed = reader
            .assets(batch)
            .await
            .and_then(|body| Ok(steam_store::parse_assets(&body)?));
        match parsed {
            Ok(found) => assets.extend(found),
            Err(error) => tracing::debug!(?error, "could not read store art paths"),
        }
    }
    assets
}

async fn fetch_listing(
    state: &AppState,
    app_id: &str,
    asker: Asker,
) -> CommandResult<Option<StoreListing>> {
    state.store.gate.enter(asker).await?;
    let answer = steam_store::fetch_details(&state.http, app_id, "english").await;
    state.store.gate.note(&answer);
    Ok(steam_store::parse_listing(app_id, &answer?)?)
}

async fn mark_checked(state: &AppState, id: &str, now: i64) -> CommandResult<()> {
    sqlx::query!(
        "UPDATE catalog_games SET details_at = ? WHERE id = ?",
        now,
        id
    )
    .execute(&state.pool)
    .await?;
    Ok(())
}

async fn save_listing(
    state: &AppState,
    id: &str,
    app_id: &str,
    listing: &StoreListing,
    art: Option<&StoreAssets>,
) -> CommandResult<()> {
    let folder = image_folder(&state.paths.data_dir, id);
    let cover_url = art
        .and_then(|art| art.cover_url.clone())
        .unwrap_or_else(|| steam_store::cover_url(app_id));
    let hero_url = art
        .and_then(|art| art.hero_url.clone())
        .unwrap_or_else(|| steam_store::hero_url(app_id));
    let header_url = listing
        .header_url
        .clone()
        .or_else(|| art.and_then(|art| art.header_url.clone()));
    let (cover, hero, header) = tokio::join!(
        download_image(state, &cover_url, &folder, "cover.jpg"),
        download_image(state, &hero_url, &folder, "hero.jpg"),
        async {
            let url = header_url.as_ref()?;
            download_image(state, url, &folder, "header.jpg").await
        }
    );
    let art = SavedArt {
        cover,
        hero,
        header,
    };
    write_listing(&state.pool, id, listing, &art).await
}

/// Paths of a store game's pictures, for those that could be saved.
#[derive(Default)]
struct SavedArt {
    cover: Option<String>,
    hero: Option<String>,
    header: Option<String>,
}

/// The page shows the ratings of one country and leaves some out, so what
/// was known before stays when it is stricter, as in `upsert_store_game`.
async fn write_listing(
    pool: &SqlitePool,
    id: &str,
    listing: &StoreListing,
    art: &SavedArt,
) -> CommandResult<()> {
    let metadata = &listing.metadata;
    let genres = serde_json::to_string(&metadata.genres).expect("strings serialize");
    let tags = serde_json::to_string(&metadata.tags).expect("strings serialize");
    let (currency, final_cents, initial_cents, discount) = match &listing.price {
        Some(price) => (
            Some(price.currency.clone()),
            Some(price.final_cents),
            Some(price.initial_cents),
            Some(price.discount_percent),
        ),
        None => (None, None, None, None),
    };
    let age_rating = metadata.age_rating.map(i64::from);
    let score = listing.score.map(i64::from);
    let review_count = listing.review_count.map(i64::from);
    let now = now_seconds();
    sqlx::query!(
        "UPDATE catalog_games SET
             title = CASE WHEN ? <> '' THEN ? ELSE title END,
             genres = ?, tags = ?, description = ?, developer = ?,
             release_year = ?, release_date = ?, is_coming_soon = ?, is_adult = max(is_adult, ?),
             age_rating = nullif(max(coalesce(age_rating, -1), coalesce(?, -1)), -1),
             score = ?, review_count = ?, is_free = ?,
             currency = coalesce(?, currency), price_cents = coalesce(?, price_cents),
             original_price_cents = coalesce(?, original_price_cents),
             discount_percent = coalesce(?, discount_percent),
             cover_path = coalesce(?, cover_path), hero_path = coalesce(?, hero_path),
             header_path = coalesce(?, header_path),
             is_game = ?,
             details_at = ?
         WHERE id = ?",
        listing.title,
        listing.title,
        genres,
        tags,
        metadata.description,
        metadata.developer,
        metadata.release_year,
        metadata.release_date,
        listing.is_coming_soon,
        metadata.is_adult,
        age_rating,
        score,
        review_count,
        listing.is_free,
        currency,
        final_cents,
        initial_cents,
        discount,
        art.cover,
        art.hero,
        art.header,
        listing.is_game,
        now,
        id
    )
    .execute(pool)
    .await?;
    Ok(())
}

async fn download_image(
    state: &AppState,
    url: &str,
    folder: &Path,
    file_name: &str,
) -> Option<String> {
    let target = folder.join(file_name);
    if target.is_file() {
        return Some(target.display().to_string());
    }
    match crate::http::download_to(&state.http, url, &target, MAX_IMAGE_BYTES, |_, _| {}).await {
        Ok(true) => Some(target.display().to_string()),
        Ok(false) => None,
        Err(error) => {
            tracing::debug!(?error, "could not download store art");
            None
        }
    }
}

async fn refresh_free_games(state: &AppState) -> CommandResult<()> {
    let body = epic::fetch_free_games(&state.http).await?;
    let games = epic::parse_free_games(&body)?;
    let now = now_seconds();
    let mut saved = Vec::new();
    for game in games {
        let id = format!("epic:{}", game.id);
        let cover = match &game.cover_url {
            Some(url) => {
                download_image(
                    state,
                    url,
                    &image_folder(&state.paths.data_dir, &id),
                    "cover.jpg",
                )
                .await
            }
            None => None,
        };
        saved.push((id, game, cover));
    }
    let mut transaction = state.pool.begin().await?;
    sqlx::query!("DELETE FROM free_games WHERE store = 'epic'")
        .execute(&mut *transaction)
        .await?;
    for (id, game, cover) in saved {
        sqlx::query!(
            "INSERT INTO free_games (id, store, title, store_url, cover_path, starts_at, ends_at, seen_at)
             VALUES (?, 'epic', ?, ?, ?, ?, ?, ?)",
            id,
            game.title,
            game.store_url,
            cover,
            game.starts_at,
            game.ends_at,
            now
        )
        .execute(&mut *transaction)
        .await?;
    }
    transaction.commit().await?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_failed_check_is_due_again_after_the_retry_time() {
        let now = 1_800_000_000;
        for fresh_for in [DETAILS_FRESH_FOR_SECONDS, AI_CHECK_FRESH_FOR_SECONDS] {
            let dated = date_for_retry(now, fresh_for);
            let is_due = |at: i64| dated < at - fresh_for;
            assert!(!is_due(now));
            assert!(!is_due(now + RETRY_AFTER_SECONDS));
            assert!(is_due(now + RETRY_AFTER_SECONDS + 1));
        }
    }

    use crate::db::{ensure_active_profile, test_pool};
    use crate::store_reader::StoreControl;

    fn game(app_id: u64) -> StoreGame {
        StoreGame {
            app_id,
            title: format!("Game {app_id}"),
            tag_ids: vec![19, 1667],
            percent_positive: Some(95),
            review_count: Some(2_000),
            has_details: true,
            ..StoreGame::default()
        }
    }

    async fn lists_of(pool: &SqlitePool, id: &str) -> Vec<String> {
        let lists: String = sqlx::query_scalar("SELECT lists FROM catalog_games WHERE id = ?")
            .bind(id)
            .fetch_one(pool)
            .await
            .expect("game");
        serde_json::from_str(&lists).expect("json")
    }

    #[tokio::test]
    async fn a_list_that_was_not_read_keeps_its_games() {
        let pool = test_pool().await;
        let read = |lists: &[(&str, &[u64])]| -> Vec<(String, Vec<StoreGame>)> {
            lists
                .iter()
                .map(|(name, ids)| ((*name).to_owned(), ids.iter().copied().map(game).collect()))
                .collect()
        };
        let first = read(&[
            ("deals", &[1, 2]),
            ("top_rated", &[2]),
            ("genre:Horror", &[1]),
            ("upcoming", &[3, 2]),
        ]);
        save_feed_lists(&pool, &first, false).await.expect("save");
        assert_eq!(
            lists_of(&pool, "steam:2").await,
            ["deals", "top_rated", "upcoming"]
        );
        // Offline for "top rated"; genres took turns.
        let second = read(&[("deals", &[1]), ("genre:Puzzle", &[2])]);
        save_feed_lists(&pool, &second, false).await.expect("save");
        assert_eq!(lists_of(&pool, "steam:1").await, ["deals"]);
        assert_eq!(
            lists_of(&pool, "steam:2").await,
            ["genre:Puzzle", "top_rated", "upcoming"]
        );
        let rank: Option<i64> =
            sqlx::query_scalar("SELECT popular_rank FROM catalog_games WHERE id = 'steam:2'")
                .fetch_one(&pool)
                .await
                .expect("rank");
        assert_eq!(rank, Some(1));
    }

    #[tokio::test]
    async fn the_catalog_keeps_the_stricter_rating() {
        let pool = test_pool().await;
        let mut connection = pool.acquire().await.expect("connection");
        let rated = |age_rating, descriptor_ids| StoreGame {
            age_rating,
            descriptor_ids,
            ..game(1)
        };
        for seen in [
            rated(Some(16), vec![3]),
            rated(Some(12), vec![]),
            rated(None, vec![]),
        ] {
            upsert_store_game(&mut connection, &seen, &BTreeSet::new(), false)
                .await
                .expect("upsert");
        }
        drop(connection);
        let known = || async {
            sqlx::query_as::<_, (Option<i64>, bool)>(
                "SELECT age_rating, is_adult FROM catalog_games",
            )
            .fetch_one(&pool)
            .await
            .expect("one game")
        };
        assert_eq!(known().await, (Some(16), true));
        // The store page, read later, has a milder rating or none, and one
        // page has a stricter one.
        for (on_page, kept) in [(Some(12), 16), (None, 16), (Some(18), 18)] {
            let listing = StoreListing {
                title: "Game 1".to_owned(),
                metadata: patina_metadata::FoundMetadata {
                    age_rating: on_page,
                    ..Default::default()
                },
                header_url: None,
                price: None,
                is_free: false,
                is_coming_soon: false,
                score: None,
                review_count: None,
                is_game: true,
            };
            write_listing(&pool, "steam:1", &listing, &SavedArt::default())
                .await
                .expect("page");
            assert_eq!(known().await, (Some(kept), true));
        }
    }

    #[tokio::test]
    async fn a_limit_hides_games_until_every_board_was_asked() {
        let pool = test_pool().await;
        let profile = ensure_active_profile(&pool).await.expect("profile");
        // As read while nobody had a limit: the American answer alone.
        let read = vec![("top_sellers".to_owned(), (1..=8).map(game).collect())];
        save_feed_lists(&pool, &read, false).await.expect("save");
        let shown = || async {
            let feed = crate::discover::feed(&pool, &profile, Default::default())
                .await
                .expect("feed");
            let mut keys: Vec<String> = feed
                .rows
                .into_iter()
                .flat_map(|row| row.items)
                .map(|item| item.key)
                .collect();
            keys.sort();
            keys.dedup();
            keys
        };
        let eight: Vec<String> = (1..=8).map(|id| format!("steam:{id}")).collect();
        assert_eq!(shown().await, eight);
        sqlx::query("UPDATE profiles SET age_limit = 12")
            .execute(&pool)
            .await
            .expect("limit");
        assert!(shown().await.is_empty(), "nobody asked PEGI yet");

        let rated = StoreGame {
            age_rating: Some(18),
            ..game(1)
        };
        let mut answers = vec![Some(rated)];
        answers.extend((2..=7).map(|id| Some(game(id))));
        save_ratings(&pool, &answers).await.expect("ratings");
        assert_eq!(shown().await, eight[1..7], "18 is too much, 8 is not rated");
        // A later reading without the ratings forgets nothing.
        save_feed_lists(&pool, &read, false).await.expect("save");
        assert_eq!(shown().await, eight[1..7]);
    }

    #[tokio::test]
    async fn a_game_from_a_page_can_be_wanted_without_a_connection() {
        let pool = test_pool().await;
        let profile = ensure_active_profile(&pool).await.expect("profile");
        let http = reqwest::Client::builder()
            .proxy(reqwest::Proxy::all("http://127.0.0.1:9").expect("proxy"))
            .build()
            .expect("client");
        let control = StoreControl::default();
        let reader = StoreReader {
            pool: &pool,
            http: &http,
            control: &control,
            asker: Asker::Person,
        };
        let query = StoreQuery::default();
        let source = reader.source(&query, &[]).await.expect("source");
        reader
            .keep(&source, 0, vec![Some(game(1)), None, Some(game(2))], None)
            .await;
        let count = || async {
            sqlx::query_scalar::<_, i64>("SELECT count(*) FROM catalog_games")
                .fetch_one(&pool)
                .await
                .expect("count")
        };
        assert_eq!(count().await, 0, "browsing alone adds nothing");

        ensure_game(&reader, "steam:2").await.expect("brought in");
        ensure_game(&reader, "steam:2")
            .await
            .expect("already there");
        ensure_game(&reader, "game:abc")
            .await
            .expect("nothing to do");
        crate::discover::set_wishlisted(&pool, &profile, "steam:2", true)
            .await
            .expect("wishlist");
        let wishlist = crate::discover::wishlist(&pool, &profile)
            .await
            .expect("wishlist");
        assert_eq!(wishlist[0].title, "Game 2");
        assert_eq!(count().await, 1);
        assert!(
            ensure_game(&reader, "steam:3").await.is_err(),
            "unknown and offline"
        );
    }

    #[test]
    fn each_reading_asks_about_other_genres_and_rows() {
        let liked: Vec<(String, u32)> = (0..20).map(|id| (format!("Tag {id}"), id)).collect();
        let asked = |seed| -> Vec<(String, Vec<u32>)> {
            feed_lists(&liked, seed)
                .into_iter()
                .map(|list| (list.name, list.starts))
                .collect()
        };
        assert_eq!(asked(1), asked(1));
        assert_ne!(asked(1), asked(2));
        for (_, starts) in asked(3) {
            assert_eq!(starts[0], 0, "the first rows are always read");
            assert!(starts.iter().all(|start| start % BATCH_ROWS == 0));
        }
    }

    /// Fills a catalog from the real store and prints the feed made of it:
    /// `cargo test -p patina-launcher live_feed -- --ignored --nocapture`.
    #[tokio::test]
    #[ignore = "uses the network"]
    async fn live_feed_has_many_full_rows() {
        let pool = test_pool().await;
        let profile = ensure_active_profile(&pool).await.expect("profile");
        let http = crate::state::http_client();
        let control = StoreControl::default();
        let reader = StoreReader {
            pool: &pool,
            http: &http,
            control: &control,
            asker: Asker::Background,
        };
        let tags = crate::browse::english_tags(&pool, &http)
            .await
            .expect("tags");
        let liked: Vec<(String, u32)> = crate::browse::big_genres(&tags)
            .into_iter()
            .map(|tag| (tag.name, tag.id))
            .collect();
        for seed in [1, 2] {
            let since = std::time::Instant::now();
            let mut read = Vec::new();
            for list in feed_lists(&liked, seed) {
                let games = read_feed_list(&reader, &list, false).await.expect("list");
                read.push((list.name, games));
            }
            save_feed_lists(&pool, &read, false).await.expect("save");
            save_date(&pool, SEARCH_CHECKED_KEY, seed)
                .await
                .expect("date");
            let took = since.elapsed();
            let since = std::time::Instant::now();
            let feed = crate::discover::feed(&pool, &profile, Default::default())
                .await
                .expect("feed");
            let games: i64 = sqlx::query_scalar("SELECT count(*) FROM catalog_games")
                .fetch_one(&pool)
                .await
                .expect("count");
            println!(
                "read in {took:?}, {games} games, feed in {:?}",
                since.elapsed()
            );
            let mut shown = HashSet::new();
            for row in &feed.rows {
                shown.extend(row.items.iter().map(|item| item.key.clone()));
                let first: Vec<&str> = row
                    .items
                    .iter()
                    .take(4)
                    .map(|item| item.title.as_str())
                    .collect();
                println!(
                    "{:?} {:?}: {} {first:?}",
                    row.kind,
                    row.subject,
                    row.items.len()
                );
            }
            println!(
                "{} different games in {} rows",
                shown.len(),
                feed.rows.len()
            );
            assert!(feed.rows.len() >= 10);
        }
    }
}
