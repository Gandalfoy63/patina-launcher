//! The store catalog behind Discover: Steam's store front lists, their full
//! store pages, and Epic's free games. Keyless public endpoints only; images
//! are saved in the data folder because the webview loads local files only.

use std::collections::{BTreeSet, HashMap, HashSet};
use std::path::{Path, PathBuf};
use std::time::Duration;

use patina_metadata::epic;
use patina_metadata::steam_store::{self, FeaturedList, SearchList, StoreAssets, StoreListing};
use tauri::{AppHandle, Emitter, Manager};

use crate::db::now_seconds;
use crate::error::CommandResult;
use crate::state::AppState;

/// Carries whether an open Discover should show the change now: someone asked
/// for it, or it was still empty. Otherwise it waits for the next visit.
pub const CATALOG_CHANGED_EVENT: &str = "catalog-changed";
/// Store front lists change through the day; free games weekly.
const LISTS_FRESH_FOR_SECONDS: i64 = 6 * 60 * 60;
const DETAILS_FRESH_FOR_SECONDS: i64 = 7 * 24 * 60 * 60;
const DETAILS_PER_RUN: i64 = 80;
/// Steam allows about 200 store requests every five minutes.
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

/// The date to give a row whose check failed, so that it is due again in
/// `RETRY_AFTER_SECONDS` instead of at once or in `fresh_for`.
fn date_for_retry(now: i64, fresh_for: i64) -> i64 {
    now - fresh_for + RETRY_AFTER_SECONDS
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

/// Runs when Discover opens; does nothing while fresh. Discover hears of the
/// result once, at the end, and only of a real change: rows that reorder
/// while someone reads them are worse than rows an hour old. The very first
/// catalog is the exception, as there is nothing on screen to disturb.
pub async fn refresh(app: &AppHandle, is_forced: bool) -> CommandResult<()> {
    let state = app.state::<AppState>();
    let Ok(_guard) = state.catalog_lock.try_lock() else {
        return Ok(());
    };
    let checked_at = sqlx::query_scalar!(
        "SELECT value FROM settings WHERE key = ?",
        LISTS_CHECKED_KEY
    )
    .fetch_optional(&state.pool)
    .await?
    .and_then(|value| value.parse::<i64>().ok());
    let is_fresh = checked_at.is_some_and(|at| now_seconds() - at < LISTS_FRESH_FOR_SECONDS);
    let is_first_fill = checked_at.is_none();
    let mut has_changed = false;
    if !is_fresh || is_forced {
        has_changed |= refresh_lists(&state).await?;
    }
    // The search lists have their own date, so they load once even while the
    // store front is fresh.
    if is_forced || !is_setting_fresh(&state, SEARCH_CHECKED_KEY).await? {
        has_changed |= refresh_search_lists(&state).await?;
    }
    let shows_now = is_first_fill || is_forced;
    if has_changed && shows_now {
        let _ = app.emit(CATALOG_CHANGED_EVENT, true);
    }
    // Store pages left over from an interrupted run are read even while the
    // lists are fresh; with nothing pending this is one query.
    // Reviews come in a few batched calls and decide what Discover shows,
    // so they go before the slow page-by-page reads.
    has_changed |= refresh_reception(&state).await? > 0;
    has_changed |= refresh_details(app, is_first_fill).await? > 0;
    has_changed |= refresh_ai_disclosures(&state).await? > 0;
    if has_changed {
        let _ = app.emit(CATALOG_CHANGED_EVENT, shows_now);
    }
    Ok(())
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
        let fetched = steam_store::fetch_store_page(&state.http, &row.steam_app_id).await;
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
    for batch in app_ids.chunks(steam_store::ASSETS_BATCH) {
        let parsed = match steam_store::fetch_assets(&state.http, batch).await {
            Ok(body) => steam_store::parse_reviews(&body),
            Err(error) => Err(error),
        };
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
    let parsed = match steam_store::fetch_current_players(&state.http, app_id).await {
        Ok(body) => steam_store::parse_current_players(&body),
        Err(error) => Err(error),
    };
    parsed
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
        let now = now_seconds().to_string();
        sqlx::query!(
            "INSERT INTO settings (key, value) VALUES (?, ?) ON CONFLICT (key) DO UPDATE SET value = excluded.value",
            LISTS_CHECKED_KEY,
            now
        )
        .execute(&state.pool)
        .await?;
    }
    Ok(steam.is_ok() || free.is_ok())
}

async fn is_setting_fresh(state: &AppState, key: &str) -> CommandResult<bool> {
    let checked_at = sqlx::query_scalar!("SELECT value FROM settings WHERE key = ?", key)
        .fetch_optional(&state.pool)
        .await?
        .and_then(|value| value.parse::<i64>().ok());
    Ok(checked_at.is_some_and(|at| now_seconds() - at < LISTS_FRESH_FOR_SECONDS))
}

/// Popular upcoming, top sellers and top rated from Steam's search. Offline,
/// nothing is dated, so the next open tries again. Returns whether any
/// list was read.
async fn refresh_search_lists(state: &AppState) -> CommandResult<bool> {
    let mut has_failed = false;
    let mut has_read = false;
    if let Err(error) = refresh_popular_upcoming(state).await {
        tracing::warn!(?error, "could not read Steam's popular upcoming games");
        has_failed = true;
    } else {
        has_read = true;
    }
    for list in [SearchList::TopSellers, SearchList::TopRated] {
        if let Err(error) = add_search_list(state, list).await {
            tracing::warn!(?error, ?list, "could not read a Steam search list");
            has_failed = true;
        } else {
            has_read = true;
        }
    }
    if !has_failed {
        let now = now_seconds().to_string();
        sqlx::query!(
            "INSERT INTO settings (key, value) VALUES (?, ?) ON CONFLICT (key) DO UPDATE SET value = excluded.value",
            SEARCH_CHECKED_KEY,
            now
        )
        .execute(&state.pool)
        .await?;
    }
    Ok(has_read)
}

/// Steam's most wishlisted upcoming games, in order. Coming soon shows
/// these, so it lists games people know rather than every new page.
async fn refresh_popular_upcoming(state: &AppState) -> CommandResult<()> {
    let body = steam_store::fetch_search(&state.http, SearchList::PopularUpcoming).await?;
    let games = steam_store::parse_search_results(&body)?;
    let now = now_seconds();
    let mut transaction = state.pool.begin().await?;
    sqlx::query!("UPDATE catalog_games SET popular_rank = NULL WHERE popular_rank IS NOT NULL")
        .execute(&mut *transaction)
        .await?;
    for (rank, (app_id, title)) in games.iter().enumerate() {
        let id = steam_id(app_id);
        let store_url = steam_store::store_page_url(app_id);
        let rank = i64::try_from(rank).unwrap_or(i64::MAX);
        sqlx::query!(
            "INSERT INTO catalog_games (id, title, platforms, store_url, is_coming_soon, lists, steam_app_id, seen_at, popular_rank)
             VALUES (?, ?, '[\"pc\"]', ?, 1, '[]', ?, ?, ?)
             ON CONFLICT (id) DO UPDATE SET
                 is_coming_soon = 1,
                 popular_rank = excluded.popular_rank,
                 seen_at = excluded.seen_at",
            id,
            title,
            store_url,
            app_id,
            now,
            rank
        )
        .execute(&mut *transaction)
        .await?;
    }
    transaction.commit().await?;
    Ok(())
}

/// Adds known, well-sold and well-reviewed games to the pool Discover picks
/// from, so it is not only this week's store front. Their pages are read
/// by the details pass like any new game.
async fn add_search_list(state: &AppState, list: SearchList) -> CommandResult<()> {
    let body = steam_store::fetch_search(&state.http, list).await?;
    let games = steam_store::parse_search_results(&body)?;
    let now = now_seconds();
    let mut transaction = state.pool.begin().await?;
    for (app_id, title) in &games {
        let id = steam_id(app_id);
        let store_url = steam_store::store_page_url(app_id);
        sqlx::query!(
            "INSERT INTO catalog_games (id, title, platforms, store_url, lists, steam_app_id, seen_at)
             VALUES (?, ?, '[\"pc\"]', ?, '[]', ?, ?)
             ON CONFLICT (id) DO UPDATE SET seen_at = excluded.seen_at",
            id,
            title,
            store_url,
            app_id,
            now
        )
        .execute(&mut *transaction)
        .await?;
    }
    transaction.commit().await?;
    Ok(())
}

async fn refresh_steam_lists(state: &AppState) -> CommandResult<()> {
    let body = steam_store::fetch_featured(&state.http).await?;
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
    // A game that left the store front keeps its page, but not its lists.
    sqlx::query!("UPDATE catalog_games SET lists = '[]' WHERE id LIKE 'steam:%'")
        .execute(&mut *transaction)
        .await?;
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
                 lists = excluded.lists,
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
           ORDER BY (SELECT count(*) FROM wishlist w WHERE w.catalog_id = c.id) DESC, c.seen_at DESC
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
    let assets = fetch_assets(&state, &app_ids).await;
    let mut read = 0;
    let mut failures_in_a_row = 0;
    for (index, row) in pending.iter().enumerate() {
        match fetch_listing(&state, &row.steam_app_id).await {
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
async fn fetch_assets(state: &AppState, app_ids: &[&str]) -> HashMap<String, StoreAssets> {
    let mut assets = HashMap::new();
    for batch in app_ids.chunks(steam_store::ASSETS_BATCH) {
        let parsed = match steam_store::fetch_assets(&state.http, batch).await {
            Ok(body) => steam_store::parse_assets(&body),
            Err(error) => Err(error),
        };
        match parsed {
            Ok(found) => assets.extend(found),
            Err(error) => tracing::debug!(?error, "could not read store art paths"),
        }
    }
    assets
}

async fn fetch_listing(state: &AppState, app_id: &str) -> CommandResult<Option<StoreListing>> {
    let body = steam_store::fetch_details(&state.http, app_id, "english").await?;
    Ok(steam_store::parse_listing(app_id, &body)?)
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
    let cover = download_image(state, &cover_url, &folder, "cover.jpg").await;
    let hero = download_image(state, &hero_url, &folder, "hero.jpg").await;
    let header = match &header_url {
        Some(url) => download_image(state, url, &folder, "header.jpg").await,
        None => None,
    };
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
             release_year = ?, release_date = ?, is_coming_soon = ?, is_adult = ?, age_rating = ?,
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
        cover,
        hero,
        header,
        listing.is_game,
        now,
        id
    )
    .execute(&state.pool)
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
}
