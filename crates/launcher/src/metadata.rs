//! Fills in missing details and artwork in the background, from the Steam
//! store (Steam games), IGDB and SteamGridDB (with the user's keys) and the
//! libretro thumbnails (verified ROMs). Each game is asked about at most once
//! a month, one game at a time, so the services are never hammered.

use std::time::Duration;

use patina_core::manifest::{COVER_FILE, HERO_FILE, LOGO_FILE};
use patina_core::platform::Platform;
use patina_metadata::{ArtworkUrls, FoundMetadata, igdb, libretro, steam_store, steamgriddb};
use tauri::{AppHandle, Emitter, Manager};

use crate::db::now_seconds;
use crate::error::CommandResult;
use crate::import::LIBRARY_CHANGED_EVENT;
use crate::library;
use crate::secrets::{self, MetadataKeys};
use crate::state::AppState;

const RECHECK_AFTER_SECONDS: i64 = 30 * 24 * 60 * 60;
const GAMES_PER_RUN: i64 = 200;
/// Steam allows about 200 store requests every five minutes.
const PAUSE_BETWEEN_GAMES: Duration = Duration::from_millis(1600);
const NOTIFY_EVERY: usize = 10;
const MAX_ARTWORK_BYTES: u64 = 20 * 1024 * 1024;
const HEADER_FILE: &str = "header.jpg";
/// SteamGridDB icons are PNG.
const ICON_FILE: &str = "icon.png";
const STORE_CACHE_SECONDS: i64 = 30 * 24 * 60 * 60;

struct GameRow {
    id: String,
    title: String,
    platform: String,
    cover_path: Option<String>,
    hero_path: Option<String>,
    logo_path: Option<String>,
    header_path: Option<String>,
    icon_path: Option<String>,
    steam_app_id: Option<String>,
    verified_name: Option<String>,
}

pub async fn refresh_all(app: &AppHandle) -> CommandResult<()> {
    let state = app.state::<AppState>();
    if !crate::db::load_settings(&state.pool).await?.fetch_metadata {
        return Ok(());
    }
    let stale_before = now_seconds() - RECHECK_AFTER_SECONDS;
    let games = sqlx::query_as!(
        GameRow,
        r#"SELECT g.id AS "id!", g.title, g.platform, g.cover_path, g.hero_path, g.logo_path, g.header_path, g.icon_path,
                  (SELECT s.external_id FROM game_sources s WHERE s.game_id = g.id AND s.store = 'steam' LIMIT 1) AS steam_app_id,
                  (SELECT s.verified_name FROM game_sources s WHERE s.game_id = g.id AND s.verified_name IS NOT NULL LIMIT 1) AS verified_name
           FROM games g
           WHERE g.metadata_checked_at IS NULL OR g.metadata_checked_at < ?
           ORDER BY g.added_at DESC
           LIMIT ?"#,
        stale_before,
        GAMES_PER_RUN
    )
    .fetch_all(&state.pool)
    .await?;
    if games.is_empty() {
        return Ok(());
    }

    let keys = tokio::task::spawn_blocking(secrets::metadata_keys).await?;
    let mut igdb_token: Option<String> = None;
    let providers =
        crate::plugins::load(&state, patina_plugins::PluginKind::MetadataProvider).await?;
    for (index, game) in games.iter().enumerate() {
        if let Err(error) = refresh_game(&state, &keys, &providers, &mut igdb_token, game).await {
            tracing::debug!(?error, "metadata refresh failed for one game");
        }
        if (index + 1) % NOTIFY_EVERY == 0 {
            let _ = app.emit(LIBRARY_CHANGED_EVENT, ());
        }
        tokio::time::sleep(PAUSE_BETWEEN_GAMES).await;
    }
    crate::import::reindex(&state).await?;
    let _ = app.emit(LIBRARY_CHANGED_EVENT, ());
    Ok(())
}

async fn refresh_game(
    state: &AppState,
    keys: &MetadataKeys,
    providers: &[crate::plugins::Loaded],
    igdb_token: &mut Option<String>,
    game: &GameRow,
) -> CommandResult<()> {
    let platform = Platform::from_folder(&game.platform).unwrap_or(Platform::Pc);
    // Verified names are the most reliable title for retro games.
    let search_title = game
        .verified_name
        .as_deref()
        .map(patina_importers::rom_folder::clean_title)
        .unwrap_or_else(|| game.title.clone());

    let mut found = FoundMetadata::default();
    let mut artwork = ArtworkUrls::default();

    if let Some(app_id) = &game.steam_app_id {
        if let Some(store) = steam_details(state, app_id).await? {
            found = store;
        }
    } else if let Some((client_id, client_secret)) = &keys.igdb {
        if igdb_token.is_none() {
            *igdb_token = Some(
                igdb::fetch_token(&state.http, client_id, client_secret)
                    .await?
                    .access_token,
            );
        }
        let token = igdb_token.as_deref().unwrap_or_default();
        let body = igdb::search(
            &state.http,
            client_id,
            token,
            &igdb::search_query(&search_title, platform),
        )
        .await?;
        if let Some((metadata, urls)) = igdb::parse_games(&body, &search_title)? {
            found = metadata;
            artwork = urls;
        }
    }

    // Plugins fill in what Patina's own sources did not find.
    if found.description.is_none()
        && !providers.is_empty()
        && let Some(extra) =
            crate::plugins::lookup(state, providers, &search_title, &game.platform).await?
    {
        found.description = extra.description;
        found.developer = found.developer.or(extra.developer);
        found.publisher = found.publisher.or(extra.publisher);
        found.release_year = found.release_year.or(extra.release_year);
        if found.genres.is_empty() {
            found.genres = extra.genres;
        }
        artwork.cover = artwork.cover.or(extra.cover_url);
        artwork.hero = artwork.hero.or(extra.hero_url);
    }

    let needs_art = game.cover_path.is_none()
        || game.hero_path.is_none()
        || game.logo_path.is_none()
        || game.icon_path.is_none();
    if needs_art && let Some(key) = &keys.steamgriddb {
        let reference = match &game.steam_app_id {
            Some(app_id) => steamgriddb::GameRef::Steam(app_id),
            None => steamgriddb::GameRef::Title(&search_title),
        };
        let grid = steamgriddb::find_artwork(&state.http, key, reference).await?;
        // SteamGridDB art is made for launchers: prefer it over IGDB's.
        artwork = ArtworkUrls {
            cover: grid.cover.or(artwork.cover),
            hero: grid.hero.or(artwork.hero),
            logo: grid.logo.or(artwork.logo),
            header: grid.header.or(artwork.header),
            icon: grid.icon.or(artwork.icon),
        };
    }
    if game.cover_path.is_none() && artwork.cover.is_none() {
        artwork.cover = game
            .verified_name
            .as_deref()
            .and_then(|name| libretro::boxart_url(platform, name));
    }

    save_artwork(state, game, &artwork).await?;
    save_metadata(state, &game.id, &found).await
}

/// Steam store details, cached for a month in `http_cache`.
async fn steam_details(state: &AppState, app_id: &str) -> CommandResult<Option<FoundMetadata>> {
    let url = steam_store::details_url(app_id, "english");
    let fresh_after = now_seconds() - STORE_CACHE_SECONDS;
    let cached = sqlx::query_scalar!(
        "SELECT body FROM http_cache WHERE url = ? AND fetched_at > ?",
        url,
        fresh_after
    )
    .fetch_optional(&state.pool)
    .await?;
    let body = match cached {
        Some(body) => body,
        None => {
            let body = steam_store::fetch_details(&state.http, app_id, "english").await?;
            let now = now_seconds();
            sqlx::query!(
                "INSERT INTO http_cache (url, body, fetched_at) VALUES (?, ?, ?)
                 ON CONFLICT (url) DO UPDATE SET body = excluded.body, fetched_at = excluded.fetched_at",
                url,
                body,
                now
            )
            .execute(&state.pool)
            .await?;
            body
        }
    };
    Ok(steam_store::parse_details(app_id, &body)?)
}

async fn save_artwork(
    state: &AppState,
    game: &GameRow,
    artwork: &ArtworkUrls,
) -> CommandResult<()> {
    let folder = state.paths.game_metadata_dir(&game.id);
    let fetch = async |url: &Option<String>,
                       existing: &Option<String>,
                       file_name: &str|
           -> Option<String> {
        if existing.is_some() {
            return None;
        }
        let url = url.as_ref()?;
        let target = folder.join(file_name);
        match crate::http::download_to(&state.http, url, &target, MAX_ARTWORK_BYTES, |_, _| {})
            .await
        {
            Ok(true) => Some(target.display().to_string()),
            Ok(false) => None,
            Err(error) => {
                tracing::debug!(?error, "artwork download failed");
                None
            }
        }
    };
    let cover = fetch(&artwork.cover, &game.cover_path, COVER_FILE).await;
    let hero = fetch(&artwork.hero, &game.hero_path, HERO_FILE).await;
    let logo = fetch(&artwork.logo, &game.logo_path, LOGO_FILE).await;
    let header = fetch(&artwork.header, &game.header_path, HEADER_FILE).await;
    let icon = fetch(&artwork.icon, &game.icon_path, ICON_FILE).await;
    library::fill_artwork(&state.pool, &game.id, cover, hero, logo, header).await?;
    library::fill_icon(&state.pool, &game.id, icon).await
}

/// Fills empty fields only: details the user or a store gave are kept.
async fn save_metadata(
    state: &AppState,
    game_id: &str,
    found: &FoundMetadata,
) -> CommandResult<()> {
    let genres = serde_json::to_string(&found.genres).expect("strings serialize");
    let tags = serde_json::to_string(&found.tags).expect("strings serialize");
    let has_genres = !found.genres.is_empty();
    let has_tags = !found.tags.is_empty();
    let age_rating = found.age_rating.map(i64::from);
    let multiplayer = found
        .multiplayer
        .map(|modes| serde_json::to_string(&modes).expect("modes serialize"));
    let series = serde_json::to_string(&found.series).expect("strings serialize");
    let has_series = !found.series.is_empty();
    let related = serde_json::to_string(&found.related).expect("titles serialize");
    let has_related = !found.related.is_empty();
    let now = now_seconds();
    sqlx::query!(
        "UPDATE games SET
             description = coalesce(description, ?),
             developer = coalesce(developer, ?),
             publisher = coalesce(publisher, ?),
             release_year = coalesce(release_year, ?),
             genres = CASE WHEN genres = '[]' AND ? THEN ? ELSE genres END,
             tags = CASE WHEN tags = '[]' AND ? AND NOT EXISTS (SELECT 1 FROM game_edits e WHERE e.game_id = games.id AND e.field = 'tags') THEN ? ELSE tags END,
             is_adult = max(is_adult, ?),
             age_rating = coalesce(age_rating, ?),
             release_date = coalesce(release_date, ?),
             multiplayer = coalesce(multiplayer, ?),
             series = CASE WHEN series = '[]' AND ? THEN ? ELSE series END,
             related = CASE WHEN related = '[]' AND ? THEN ? ELSE related END,
             metadata_checked_at = ?
         WHERE id = ?",
        found.description,
        found.developer,
        found.publisher,
        found.release_year,
        has_genres,
        genres,
        has_tags,
        tags,
        found.is_adult,
        age_rating,
        found.release_date,
        multiplayer,
        has_series,
        series,
        has_related,
        related,
        now,
        game_id
    )
    .execute(&state.pool)
    .await?;
    Ok(())
}
