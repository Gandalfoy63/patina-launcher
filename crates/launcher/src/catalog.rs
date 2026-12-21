//! The store catalog behind Discover: Steam's store front lists, their full
//! store pages, and Epic's free games. Keyless public endpoints only; images
//! are saved in the data folder because the webview loads local files only.

use std::collections::{BTreeSet, HashMap};
use std::path::{Path, PathBuf};
use std::time::Duration;

use patina_metadata::epic;
use patina_metadata::steam_store::{self, FeaturedList, StoreAssets, StoreListing};
use tauri::{AppHandle, Emitter, Manager};

use crate::db::now_seconds;
use crate::error::CommandResult;
use crate::state::AppState;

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
fn image_folder(data_dir: &Path, id: &str) -> PathBuf {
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

/// Runs when Discover opens and after scans; does nothing while fresh.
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
    if !is_fresh || is_forced {
        refresh_lists(app, &state).await?;
    }
    // Store pages left over from an interrupted run are read even while the
    // lists are fresh; with nothing pending this is one query.
    if refresh_details(app).await? > 0 {
        let _ = app.emit(CATALOG_CHANGED_EVENT, ());
    }
    Ok(())
}

async fn refresh_lists(app: &AppHandle, state: &AppState) -> CommandResult<()> {
    let steam = refresh_steam_lists(state).await;
    if let Err(error) = &steam {
        tracing::warn!(?error, "could not read the Steam store front");
    }
    if let Err(error) = refresh_free_games(state).await {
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
    let _ = app.emit(CATALOG_CHANGED_EVENT, ());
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
/// Returns how many store pages it went through.
async fn refresh_details(app: &AppHandle) -> CommandResult<usize> {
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
    for (index, row) in pending.iter().enumerate() {
        match fetch_listing(&state, &row.steam_app_id).await {
            Ok(Some(listing)) => {
                let art = assets.get(&row.steam_app_id);
                save_listing(&state, &row.id, &row.steam_app_id, &listing, art).await?;
            }
            Ok(None) => mark_checked(&state, &row.id).await?,
            Err(error) => tracing::debug!(?error, "could not read a store page"),
        }
        if index % 10 == 9 {
            let _ = app.emit(CATALOG_CHANGED_EVENT, ());
        }
        tokio::time::sleep(PAUSE_BETWEEN_PAGES).await;
    }
    Ok(pending.len())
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

async fn mark_checked(state: &AppState, id: &str) -> CommandResult<()> {
    let now = now_seconds();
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
