//! The library: merging imported games, listing them, play sessions.

use std::collections::HashSet;
use std::path::Path;

use patina_core::game::Store;
use patina_core::platform::Platform;
use patina_importers::{ImportedGame, LaunchTarget};
use patina_search::SearchDocument;
use sqlx::SqlitePool;

use crate::content::ContentFilter;
use crate::customize::EditedField;
use crate::db::now_seconds;
use crate::error::{CommandError, CommandResult};
use crate::model::{GameDetail, GameSource, GameSummary, LaunchOptions, PlayStats, RelatedEntry};
use crate::sharp_art::ArtChoice;

const SECONDS_PER_MINUTE: i64 = 60;
/// Leading articles ignored when sorting by title.
const SORT_ARTICLES: &[&str] = &["the ", "a ", "an "];

pub use patina_core::platform::merge_key;

pub fn sort_title(title: &str) -> String {
    let lower = title.trim().to_lowercase();
    SORT_ARTICLES
        .iter()
        .find_map(|article| lower.strip_prefix(article))
        .map(str::to_owned)
        .unwrap_or(lower)
}

#[derive(Debug, Default, PartialEq, Eq)]
pub struct MergeOutcome {
    pub added: i32,
    pub updated: i32,
    /// Ids of every game touched, for artwork and indexing.
    pub game_ids: Vec<String>,
}

/// Which sources of a store one scan covers.
#[derive(Debug, Clone, Copy)]
pub enum Scope<'a> {
    /// Every source of the store.
    Store,
    /// Sources installed under a library folder.
    Folder(&'a Path),
    /// Sources from one plugin (`<plugin id>:` external ids).
    Plugin(&'a str),
}

impl Scope<'_> {
    fn covers(self, install_path: Option<&str>, external_id: &str) -> bool {
        match self {
            Self::Store => true,
            Self::Folder(folder) => {
                install_path.is_some_and(|path| Path::new(path).starts_with(folder))
            }
            Self::Plugin(plugin_id) => external_id
                .strip_prefix(plugin_id)
                .is_some_and(|rest| rest.starts_with(':')),
        }
    }
}

/// Merges one source's scan into the library. Sources of `store` in
/// `scope` that were not in this scan are marked as not installed.
pub async fn merge_scan(
    pool: &SqlitePool,
    store: Store,
    scope: Scope<'_>,
    games: &[ImportedGame],
) -> CommandResult<MergeOutcome> {
    let scan_started = now_seconds();
    let mut outcome = MergeOutcome::default();
    let mut transaction = pool.begin().await?;

    for game in games {
        let store_id = game.store.id();
        let existing = sqlx::query_scalar!(
            "SELECT game_id FROM game_sources WHERE store = ? AND external_id = ?",
            store_id,
            game.external_id
        )
        .fetch_optional(&mut *transaction)
        .await?;

        let game_id = match existing {
            Some(game_id) => {
                outcome.updated += 1;
                game_id
            }
            None => {
                let (game_id, is_new) =
                    find_or_create_game(&mut transaction, &game.title, game.platform, scan_started)
                        .await?;
                if is_new {
                    outcome.added += 1;
                } else {
                    outcome.updated += 1;
                }
                game_id
            }
        };

        let (launch_kind, launch_target, launch_arguments, launch_working_directory) =
            launch_columns(game.launch.as_ref());
        let install_path = game
            .install_path
            .as_ref()
            .map(|path| path.display().to_string());
        let size_bytes = game.size_bytes.and_then(|size| i64::try_from(size).ok());
        let playtime = i64::try_from(game.playtime_minutes).unwrap_or(i64::MAX);
        sqlx::query!(
            "INSERT INTO game_sources (game_id, store, external_id, is_installed, install_path, size_bytes,
                 launch_kind, launch_target, launch_arguments, launch_working_directory,
                 store_playtime_minutes, store_last_played, version, seen_at, file_format, serial)
             VALUES (?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?)
             ON CONFLICT (store, external_id) DO UPDATE SET
                 is_installed = excluded.is_installed,
                 install_path = excluded.install_path,
                 size_bytes = excluded.size_bytes,
                 launch_kind = excluded.launch_kind,
                 launch_target = excluded.launch_target,
                 launch_arguments = excluded.launch_arguments,
                 launch_working_directory = excluded.launch_working_directory,
                 store_playtime_minutes = max(game_sources.store_playtime_minutes, excluded.store_playtime_minutes),
                 store_last_played = coalesce(excluded.store_last_played, game_sources.store_last_played),
                 version = excluded.version,
                 seen_at = excluded.seen_at,
                 file_format = excluded.file_format,
                 serial = coalesce(excluded.serial, game_sources.serial)",
            game_id,
            store_id,
            game.external_id,
            game.is_installed,
            install_path,
            size_bytes,
            launch_kind,
            launch_target,
            launch_arguments,
            launch_working_directory,
            playtime,
            game.last_played,
            game.version,
            scan_started,
            game.file_format,
            game.serial
        )
        .execute(&mut *transaction)
        .await?;

        let genres = serde_json::to_string(&game.metadata.genres).expect("strings serialize");
        let tags = serde_json::to_string(&game.metadata.tags).expect("strings serialize");
        let has_genres = !game.metadata.genres.is_empty();
        let has_tags = !game.metadata.tags.is_empty();
        sqlx::query!(
            "UPDATE games SET
                 description = coalesce(description, ?),
                 developer = coalesce(developer, ?),
                 publisher = coalesce(publisher, ?),
                 release_year = coalesce(release_year, ?),
                 genres = CASE WHEN genres = '[]' AND ? THEN ? ELSE genres END,
                 tags = CASE WHEN tags = '[]' AND ? AND NOT EXISTS (SELECT 1 FROM game_edits e WHERE e.game_id = games.id AND e.field = 'tags') THEN ? ELSE tags END,
                 updated_at = ?
             WHERE id = ?",
            game.metadata.description,
            game.metadata.developer,
            game.metadata.publisher,
            game.metadata.release_year,
            has_genres,
            genres,
            has_tags,
            tags,
            scan_started,
            game_id
        )
        .execute(&mut *transaction)
        .await?;

        outcome.game_ids.push(game_id);
    }

    mark_missing_as_uninstalled(&mut transaction, store, scope, scan_started).await?;
    transaction.commit().await?;
    Ok(outcome)
}

/// The game with this title and platform, created when there is none.
/// Returns its id and whether it is new.
async fn find_or_create_game(
    transaction: &mut sqlx::Transaction<'_, sqlx::Sqlite>,
    title: &str,
    platform: Platform,
    now: i64,
) -> CommandResult<(String, bool)> {
    let key = merge_key(title, platform);
    let by_key = sqlx::query_scalar!("SELECT id FROM games WHERE merge_key = ?", key)
        .fetch_optional(&mut **transaction)
        .await?;
    if let Some(game_id) = by_key {
        return Ok((game_id, false));
    }
    let game_id = uuid::Uuid::new_v4().to_string();
    let platform = platform.info().folder;
    let sort = sort_title(title);
    sqlx::query!(
        "INSERT INTO games (id, title, sort_title, platform, merge_key, added_at, updated_at)
         VALUES (?, ?, ?, ?, ?, ?, ?)",
        game_id,
        title,
        sort,
        platform,
        key,
        now,
        now
    )
    .execute(&mut **transaction)
    .await?;
    Ok((game_id, true))
}

/// Lists a game a store or Depot offers but that is not installed. An
/// existing source keeps its install state: a library scan owns that.
pub async fn add_remote_game(
    pool: &SqlitePool,
    store: Store,
    external_id: &str,
    title: &str,
    platform: Platform,
    size_bytes: Option<i64>,
    version: Option<&str>,
) -> CommandResult<String> {
    let store_id = store.id();
    let now = now_seconds();
    let mut transaction = pool.begin().await?;
    let existing = sqlx::query_scalar!(
        "SELECT game_id FROM game_sources WHERE store = ? AND external_id = ?",
        store_id,
        external_id
    )
    .fetch_optional(&mut *transaction)
    .await?;
    let game_id = match existing {
        Some(game_id) => {
            sqlx::query!(
                "UPDATE game_sources SET size_bytes = coalesce(?, size_bytes), seen_at = ?
                 WHERE store = ? AND external_id = ? AND is_installed = 0",
                size_bytes,
                now,
                store_id,
                external_id
            )
            .execute(&mut *transaction)
            .await?;
            game_id
        }
        None => {
            let (game_id, _) = find_or_create_game(&mut transaction, title, platform, now).await?;
            sqlx::query!(
                "INSERT INTO game_sources (game_id, store, external_id, is_installed, size_bytes, version, seen_at)
                 VALUES (?, ?, ?, 0, ?, ?, ?)",
                game_id,
                store_id,
                external_id,
                size_bytes,
                version,
                now
            )
            .execute(&mut *transaction)
            .await?;
            game_id
        }
    };
    transaction.commit().await?;
    Ok(game_id)
}

/// Removes one source. The game goes too when nothing else offers it and
/// it was never played, so play history is never lost.
pub async fn remove_source(pool: &SqlitePool, source_id: i64, game_id: &str) -> CommandResult<()> {
    let mut transaction = pool.begin().await?;
    sqlx::query!("DELETE FROM game_sources WHERE id = ?", source_id)
        .execute(&mut *transaction)
        .await?;
    sqlx::query!(
        "DELETE FROM games WHERE id = ?
           AND NOT EXISTS (SELECT 1 FROM game_sources WHERE game_id = ?)
           AND NOT EXISTS (SELECT 1 FROM play_sessions WHERE game_id = ?)",
        game_id,
        game_id,
        game_id
    )
    .execute(&mut *transaction)
    .await?;
    transaction.commit().await?;
    Ok(())
}

async fn mark_missing_as_uninstalled(
    transaction: &mut sqlx::Transaction<'_, sqlx::Sqlite>,
    store: Store,
    scope: Scope<'_>,
    scan_started: i64,
) -> CommandResult<()> {
    // Library folders also hold games downloaded from a Depot.
    let also = if store == Store::Manual {
        Store::Depot.id()
    } else {
        store.id()
    };
    let store_id = store.id();
    let stale = sqlx::query!(
        "SELECT id, install_path, external_id FROM game_sources WHERE store IN (?, ?) AND seen_at < ? AND is_installed = 1",
        store_id,
        also,
        scan_started
    )
    .fetch_all(&mut **transaction)
    .await?;
    for source in stale {
        if scope.covers(source.install_path.as_deref(), &source.external_id) {
            sqlx::query!(
                "UPDATE game_sources SET is_installed = 0 WHERE id = ?",
                source.id
            )
            .execute(&mut **transaction)
            .await?;
        }
    }
    Ok(())
}

type LaunchColumns = (Option<&'static str>, Option<String>, String, Option<String>);

fn launch_columns(target: Option<&LaunchTarget>) -> LaunchColumns {
    let empty = || "[]".to_owned();
    match target {
        None => (None, None, empty(), None),
        Some(LaunchTarget::Uri(uri)) => (Some("uri"), Some(uri.clone()), empty(), None),
        Some(LaunchTarget::Rom { path }) => {
            (Some("rom"), Some(path.display().to_string()), empty(), None)
        }
        Some(LaunchTarget::Executable {
            path,
            arguments,
            working_directory,
        }) => (
            Some("executable"),
            Some(path.display().to_string()),
            serde_json::to_string(arguments).expect("strings serialize"),
            working_directory
                .as_ref()
                .map(|dir| dir.display().to_string()),
        ),
    }
}

/// Sets artwork paths that are still empty. Never overwrites a choice.
pub async fn fill_artwork(
    pool: &SqlitePool,
    game_id: &str,
    cover: Option<String>,
    hero: Option<String>,
    logo: Option<String>,
    header: Option<String>,
) -> CommandResult<()> {
    sqlx::query!(
        "UPDATE games SET
             cover_path = coalesce(cover_path, ?),
             hero_path = coalesce(hero_path, ?),
             logo_path = coalesce(logo_path, ?),
             header_path = coalesce(header_path, ?)
         WHERE id = ?",
        cover,
        hero,
        logo,
        header,
        game_id
    )
    .execute(pool)
    .await?;
    Ok(())
}

/// Keeps a larger list icon beside the store's small one.
pub async fn set_sharp_icon(
    pool: &SqlitePool,
    game_id: &str,
    icon: Option<String>,
) -> CommandResult<()> {
    if icon.is_none() {
        return Ok(());
    }
    sqlx::query!(
        "UPDATE games SET sharp_icon_path = ? WHERE id = ?",
        icon,
        game_id
    )
    .execute(pool)
    .await?;
    Ok(())
}

/// Sets the game's list icon when it has none.
pub async fn fill_icon(
    pool: &SqlitePool,
    game_id: &str,
    icon: Option<String>,
) -> CommandResult<()> {
    if icon.is_none() {
        return Ok(());
    }
    sqlx::query!(
        "UPDATE games SET icon_path = coalesce(icon_path, ?) WHERE id = ?",
        icon,
        game_id
    )
    .execute(pool)
    .await?;
    Ok(())
}

pub async fn list_summaries(
    pool: &SqlitePool,
    profile_id: &str,
) -> CommandResult<Vec<GameSummary>> {
    read_summaries(pool, profile_id, None).await
}

/// Every game the profile may see, or only `game_id`.
async fn read_summaries(
    pool: &SqlitePool,
    profile_id: &str,
    game_id: Option<&str>,
) -> CommandResult<Vec<GameSummary>> {
    let rows = sqlx::query!(
        r#"SELECT
             g.id AS "id!", g.merge_key, g.title, g.sort_title, g.platform, g.cover_path, g.hero_path, g.header_path, g.icon_path, g.added_at,
             g.genres, g.release_year AS "release_year: i32", g.is_adult AS "is_adult: bool", g.age_rating,
             g.multiplayer, g.series, g.sharp_cover_path, g.sharp_hero_path, g.sharp_icon_path,
             (SELECT group_concat(DISTINCT s.store) FROM game_sources s WHERE s.game_id = g.id) AS "stores: String",
             (SELECT max(s.is_installed) FROM game_sources s WHERE s.game_id = g.id) AS "is_installed: bool",
             (SELECT max(s.store_playtime_minutes) FROM game_sources s WHERE s.game_id = g.id) AS "store_minutes: i64",
             (SELECT max(s.store_last_played) FROM game_sources s WHERE s.game_id = g.id) AS "store_last_played: i64",
             (SELECT sum(s.size_bytes) FROM game_sources s WHERE s.game_id = g.id AND s.is_installed = 1) AS "size_bytes: i64",
             (SELECT sum(p.duration_seconds) FROM play_sessions p WHERE p.game_id = g.id AND p.profile_id = ?1) AS "session_seconds: i64",
             (SELECT max(p.ended_at) FROM play_sessions p WHERE p.game_id = g.id AND p.profile_id = ?1) AS "session_last_played: i64"
           FROM games g
           WHERE ?2 IS NULL OR g.id = ?2
           ORDER BY g.sort_title"#,
        profile_id,
        game_id
    )
    .fetch_all(pool)
    .await?;
    let filter = ContentFilter::for_profile(pool, profile_id).await?;
    let averages = crate::picker::average_session_minutes(pool, profile_id).await?;
    let art = ArtChoice::load(pool).await?;

    Ok(rows
        .into_iter()
        .filter(|row| filter.allows_owned(row.is_adult, row.age_rating))
        .map(|row| GameSummary {
            average_session_minutes: averages.get(&row.id).copied(),
            game_key: row.merge_key,
            playtime_minutes: combined_minutes(row.store_minutes, row.session_seconds),
            last_played: row.store_last_played.max(row.session_last_played),
            stores: parse_stores(row.stores.as_deref()),
            platform: Platform::from_folder(&row.platform).unwrap_or(Platform::Pc),
            is_installed: row.is_installed.unwrap_or(false),
            genres: serde_json::from_str(&row.genres).unwrap_or_default(),
            multiplayer: row
                .multiplayer
                .as_deref()
                .and_then(|text| serde_json::from_str(text).ok()),
            series: serde_json::from_str(&row.series).unwrap_or_default(),
            cover_path: art
                .large(&row.id, EditedField::Cover, row.sharp_cover_path)
                .or(row.cover_path),
            large_hero_path: art.large(&row.id, EditedField::Hero, row.sharp_hero_path),
            icon_path: art.large_icon(row.sharp_icon_path).or(row.icon_path),
            id: row.id,
            title: row.title,
            sort_title: row.sort_title,
            hero_path: row.hero_path,
            header_path: row.header_path,
            age_rating: row.age_rating.and_then(|age| i32::try_from(age).ok()),
            added_at: row.added_at,
            size_bytes: row.size_bytes,
            release_year: row.release_year,
        })
        .collect())
}

/// Stored tags without Steam's store-service categories ("Steam Cloud",
/// "Family Sharing"), which older metadata kept and which say nothing about a game.
pub fn parse_tags(text: &str) -> Vec<String> {
    let tags: Vec<String> = serde_json::from_str(text).unwrap_or_default();
    tags.into_iter()
        .filter(|tag| !patina_metadata::steam_store::is_service_category(tag))
        .collect()
}

/// Store playtime already counts sessions launched through Patina, so the
/// larger of the two is the honest total.
fn combined_minutes(store_minutes: Option<i64>, session_seconds: Option<i64>) -> i32 {
    let store = store_minutes.unwrap_or(0);
    let sessions = session_seconds.unwrap_or(0) / SECONDS_PER_MINUTE;
    i32::try_from(store.max(sessions)).unwrap_or(i32::MAX)
}

fn parse_stores(joined: Option<&str>) -> Vec<Store> {
    let mut stores: Vec<Store> = joined
        .unwrap_or_default()
        .split(',')
        .filter_map(Store::from_id)
        .collect::<HashSet<_>>()
        .into_iter()
        .collect();
    stores.sort();
    stores
}

/// Lowercase letters and digits only, so "Halo: Anniversary" matches
/// "HALO Anniversary".
fn title_key(title: &str) -> String {
    title
        .chars()
        .filter(|character| character.is_alphanumeric())
        .flat_map(char::to_lowercase)
        .collect()
}

/// Other releases, each linked to the library game of the same title.
fn link_related(text: &str, library: &[GameSummary], game_id: &str) -> Vec<RelatedEntry> {
    let related: Vec<patina_core::multiplayer::RelatedGame> =
        serde_json::from_str(text).unwrap_or_default();
    related
        .into_iter()
        .map(|game| {
            let key = title_key(&game.title);
            let library_id = library
                .iter()
                .find(|owned| owned.id != game_id && title_key(&owned.title) == key)
                .map(|owned| owned.id.clone());
            RelatedEntry { game, library_id }
        })
        .collect()
}

pub async fn get_detail(
    pool: &SqlitePool,
    profile_id: &str,
    game_id: &str,
    is_running: bool,
) -> CommandResult<GameDetail> {
    let summary = read_summaries(pool, profile_id, Some(game_id))
        .await?
        .pop()
        .ok_or_else(|| CommandError::not_found("game"))?;

    let game = sqlx::query!(
        "SELECT description, developer, publisher, tags, related, logo_path, sharp_logo_path FROM games WHERE id = ?",
        game_id
    )
    .fetch_one(pool)
    .await?;

    // The whole library is only read for the few games with other releases.
    let library = if game.related == "[]" {
        Vec::new()
    } else {
        list_summaries(pool, profile_id).await?
    };

    let sources = sqlx::query!(
        r#"SELECT id AS "id!", store, external_id, is_installed AS "is_installed: bool", install_path, size_bytes, version, launch_kind,
                  file_format, serial, verified_name
           FROM game_sources WHERE game_id = ? ORDER BY is_installed DESC, store"#,
        game_id
    )
    .fetch_all(pool)
    .await?
    .into_iter()
    .filter_map(|row| {
        Some(GameSource {
            store: Store::from_id(&row.store)?,
            id: row.id,
            external_id: row.external_id,
            is_installed: row.is_installed,
            install_path: row.install_path,
            size_bytes: row.size_bytes,
            version: row.version,
            launch_kind: row.launch_kind,
            file_format: row.file_format,
            serial: row.serial,
            verified_name: row.verified_name,
        })
    })
    .collect();

    let stats = sqlx::query!(
        r#"SELECT count(*) AS "count!: i64", sum(duration_seconds) AS "seconds: i64", min(started_at) AS "first: i64"
           FROM play_sessions WHERE game_id = ? AND profile_id = ?"#,
        game_id,
        profile_id
    )
    .fetch_one(pool)
    .await?;
    let session_minutes = stats.seconds.unwrap_or(0) / SECONDS_PER_MINUTE;

    Ok(GameDetail {
        stats: PlayStats {
            session_count: i32::try_from(stats.count).unwrap_or(i32::MAX),
            total_minutes: summary.playtime_minutes,
            average_session_minutes: if stats.count == 0 {
                0
            } else {
                i32::try_from(session_minutes / stats.count).unwrap_or(i32::MAX)
            },
            first_played: stats.first,
        },
        summary,
        description: game.description,
        developer: game.developer,
        publisher: game.publisher,
        tags: parse_tags(&game.tags),
        related: link_related(&game.related, &library, game_id),
        logo_path: ArtChoice::load(pool)
            .await?
            .large(game_id, EditedField::Logo, game.sharp_logo_path)
            .or(game.logo_path),
        sources,
        launch_options: load_launch_options(pool, game_id).await?,
        is_running,
        depot_update: crate::updates::for_game(pool, profile_id, game_id).await?,
        edited: crate::customize::edited_fields(pool, game_id).await?,
    })
}

pub async fn load_launch_options(pool: &SqlitePool, game_id: &str) -> CommandResult<LaunchOptions> {
    let row = sqlx::query!(
        "SELECT arguments, environment, runner, working_directory, emulator_id, preferred_source_id
         FROM launch_options WHERE game_id = ?",
        game_id
    )
    .fetch_optional(pool)
    .await?;
    Ok(row
        .map(|row| LaunchOptions {
            arguments: serde_json::from_str(&row.arguments).unwrap_or_default(),
            environment: serde_json::from_str(&row.environment).unwrap_or_default(),
            runner: row
                .runner
                .and_then(|runner| serde_json::from_str(&runner).ok()),
            working_directory: row.working_directory,
            emulator_id: row.emulator_id,
            preferred_source_id: row.preferred_source_id,
        })
        .unwrap_or_default())
}

pub async fn save_launch_options(
    pool: &SqlitePool,
    game_id: &str,
    options: &LaunchOptions,
) -> CommandResult<()> {
    let arguments = serde_json::to_string(&options.arguments).expect("strings serialize");
    let environment = serde_json::to_string(&options.environment).expect("map serializes");
    let runner = options
        .runner
        .as_ref()
        .map(|runner| serde_json::to_string(runner).expect("runner serializes"));
    sqlx::query!(
        "INSERT INTO launch_options (game_id, arguments, environment, runner, working_directory, emulator_id, preferred_source_id)
         VALUES (?, ?, ?, ?, ?, ?, ?)
         ON CONFLICT (game_id) DO UPDATE SET
             arguments = excluded.arguments, environment = excluded.environment, runner = excluded.runner,
             working_directory = excluded.working_directory, emulator_id = excluded.emulator_id,
             preferred_source_id = excluded.preferred_source_id",
        game_id,
        arguments,
        environment,
        runner,
        options.working_directory,
        options.emulator_id,
        options.preferred_source_id
    )
    .execute(pool)
    .await?;
    Ok(())
}

pub async fn record_session(
    pool: &SqlitePool,
    game_id: &str,
    profile_id: &str,
    started_at: i64,
    ended_at: i64,
    has_cheats: bool,
) -> CommandResult<()> {
    let duration = (ended_at - started_at).max(0);
    sqlx::query!(
        "INSERT INTO play_sessions (game_id, profile_id, started_at, ended_at, duration_seconds, has_cheats) VALUES (?, ?, ?, ?, ?, ?)",
        game_id,
        profile_id,
        started_at,
        ended_at,
        duration,
        has_cheats
    )
    .execute(pool)
    .await?;
    Ok(())
}

pub async fn search_documents(pool: &SqlitePool) -> CommandResult<Vec<SearchDocument>> {
    let rows = sqlx::query!(
        r#"SELECT g.id AS "id!", g.title, g.platform, g.genres, g.tags, g.developer,
             (SELECT group_concat(DISTINCT s.store) FROM game_sources s WHERE s.game_id = g.id) AS "stores: String"
           FROM games g"#
    )
    .fetch_all(pool)
    .await?;
    Ok(rows
        .into_iter()
        .map(|row| {
            let platform = Platform::from_folder(&row.platform).map(|platform| platform.info());
            let genres: Vec<String> = serde_json::from_str(&row.genres).unwrap_or_default();
            let tags = parse_tags(&row.tags);
            let keywords = [
                platform
                    .map(|info| format!("{} {}", info.name, info.short_name))
                    .unwrap_or_default(),
                row.stores.unwrap_or_default().replace(',', " "),
                genres.join(" "),
                tags.join(" "),
                row.developer.unwrap_or_default(),
            ]
            .join(" ");
            SearchDocument {
                id: row.id,
                title: row.title,
                keywords,
            }
        })
        .collect())
}

#[cfg(test)]
mod tests {
    use std::path::PathBuf;

    use patina_importers::Artwork;

    use super::*;
    use crate::db::{ensure_active_profile, test_pool};

    fn imported(store: Store, external_id: &str, title: &str) -> ImportedGame {
        ImportedGame {
            store,
            external_id: external_id.to_owned(),
            title: title.to_owned(),
            platform: Platform::Pc,
            is_installed: true,
            install_path: Some(PathBuf::from(format!("/games/{external_id}"))),
            size_bytes: Some(1024),
            playtime_minutes: 90,
            last_played: Some(1_700_000_000),
            launch: Some(LaunchTarget::Uri(format!(
                "steam://rungameid/{external_id}"
            ))),
            artwork: Artwork::default(),
            metadata: Default::default(),
            version: None,
            file_format: None,
            serial: None,
        }
    }

    #[test]
    fn sort_title_skips_leading_articles() {
        assert_eq!(sort_title("The Witcher 3"), "witcher 3");
        assert_eq!(sort_title("A Short Hike"), "short hike");
        assert_eq!(sort_title("Theme Hospital"), "theme hospital");
    }

    #[tokio::test]
    async fn merges_copies_from_two_stores_into_one_game() {
        let pool = test_pool().await;
        let steam = merge_scan(
            &pool,
            Store::Steam,
            Scope::Store,
            &[imported(Store::Steam, "620", "Portal 2")],
        )
        .await
        .expect("steam");
        let gog = merge_scan(
            &pool,
            Store::Gog,
            Scope::Store,
            &[imported(Store::Gog, "gog-1", "PORTAL 2")],
        )
        .await
        .expect("gog");

        assert_eq!(steam.added, 1);
        assert_eq!(gog.added, 0);
        assert_eq!(gog.updated, 1);
        let profile = ensure_active_profile(&pool).await.expect("profile");
        let games = list_summaries(&pool, &profile).await.expect("list");
        assert_eq!(games.len(), 1);
        assert_eq!(games[0].stores, vec![Store::Steam, Store::Gog]);
    }

    #[tokio::test]
    async fn other_releases_link_to_the_library_game_of_that_title() {
        let pool = test_pool().await;
        merge_scan(
            &pool,
            Store::Steam,
            Scope::Store,
            &[
                imported(Store::Steam, "1", "Halo"),
                imported(Store::Steam, "2", "HALO Anniversary"),
            ],
        )
        .await
        .expect("scan");
        let profile = ensure_active_profile(&pool).await.expect("profile");
        let library = list_summaries(&pool, &profile).await.expect("list");
        let halo = library
            .iter()
            .find(|game| game.title == "Halo")
            .expect("halo");
        let remaster = library
            .iter()
            .find(|game| game.title != "Halo")
            .expect("remaster");
        let related = link_related(
            r#"[{"title":"Halo: Anniversary","kind":"remaster"},{"title":"Halo 2","kind":"port"}]"#,
            &library,
            &halo.id,
        );
        assert_eq!(related[0].library_id.as_deref(), Some(remaster.id.as_str()));
        assert_eq!(related[1].library_id, None);
        assert!(link_related("not json", &library, &halo.id).is_empty());
    }

    #[tokio::test]
    async fn rescans_update_instead_of_duplicating() {
        let pool = test_pool().await;
        let game = imported(Store::Steam, "620", "Portal 2");
        merge_scan(
            &pool,
            Store::Steam,
            Scope::Store,
            std::slice::from_ref(&game),
        )
        .await
        .expect("first");
        let second = merge_scan(&pool, Store::Steam, Scope::Store, &[game])
            .await
            .expect("second");
        assert_eq!((second.added, second.updated), (0, 1));
    }

    #[tokio::test]
    async fn games_missing_from_a_scan_become_uninstalled_but_stay() {
        let pool = test_pool().await;
        merge_scan(
            &pool,
            Store::Steam,
            Scope::Store,
            &[
                imported(Store::Steam, "620", "Portal 2"),
                imported(Store::Steam, "400", "Portal"),
            ],
        )
        .await
        .expect("first");
        tokio::time::sleep(std::time::Duration::from_millis(1100)).await;
        merge_scan(
            &pool,
            Store::Steam,
            Scope::Store,
            &[imported(Store::Steam, "620", "Portal 2")],
        )
        .await
        .expect("second");

        let profile = ensure_active_profile(&pool).await.expect("profile");
        let games = list_summaries(&pool, &profile).await.expect("list");
        let portal = games
            .iter()
            .find(|game| game.title == "Portal")
            .expect("still listed");
        assert!(!portal.is_installed);
    }

    #[test]
    fn plugin_scopes_cover_only_their_plugin() {
        assert!(Scope::Plugin("demo").covers(None, "demo:42"));
        assert!(!Scope::Plugin("demo").covers(None, "demo-two:42"));
        assert!(!Scope::Plugin("demo").covers(None, "other:42"));
        assert!(!Scope::Plugin("demo").covers(None, "demo"));
    }

    #[tokio::test]
    async fn scoped_scans_only_touch_their_folder() {
        let pool = test_pool().await;
        let mut inside = imported(Store::Manual, "a", "Inside Game");
        inside.install_path = Some(PathBuf::from("/library-a/pc/native/inside"));
        let mut outside = imported(Store::Manual, "b", "Outside Game");
        outside.install_path = Some(PathBuf::from("/library-b/pc/native/outside"));
        merge_scan(&pool, Store::Manual, Scope::Store, &[inside, outside])
            .await
            .expect("first");
        tokio::time::sleep(std::time::Duration::from_millis(1100)).await;

        merge_scan(
            &pool,
            Store::Manual,
            Scope::Folder(Path::new("/library-a")),
            &[],
        )
        .await
        .expect("scoped");

        let profile = ensure_active_profile(&pool).await.expect("profile");
        let games = list_summaries(&pool, &profile).await.expect("list");
        let installed: Vec<&str> = games
            .iter()
            .filter(|game| game.is_installed)
            .map(|game| game.title.as_str())
            .collect();
        assert_eq!(installed, vec!["Outside Game"]);
    }

    #[tokio::test]
    async fn playtime_is_the_larger_of_store_and_sessions() {
        let pool = test_pool().await;
        let outcome = merge_scan(
            &pool,
            Store::Steam,
            Scope::Store,
            &[imported(Store::Steam, "620", "Portal 2")],
        )
        .await
        .expect("merge");
        let profile = ensure_active_profile(&pool).await.expect("profile");
        let game_id = &outcome.game_ids[0];

        record_session(&pool, game_id, &profile, 1_000, 1_000 + 30 * 60, false)
            .await
            .expect("session");
        let games = list_summaries(&pool, &profile).await.expect("list");
        assert_eq!(
            games[0].playtime_minutes, 90,
            "store playtime already counts the session"
        );

        record_session(&pool, game_id, &profile, 5_000, 5_000 + 120 * 60, false)
            .await
            .expect("session");
        let detail = get_detail(&pool, &profile, game_id, false)
            .await
            .expect("detail");
        assert_eq!(detail.summary.playtime_minutes, 150);
        assert_eq!(detail.stats.session_count, 2);
        assert_eq!(detail.stats.average_session_minutes, 75);
    }

    #[tokio::test]
    async fn launch_options_round_trip() {
        let pool = test_pool().await;
        let outcome = merge_scan(
            &pool,
            Store::Steam,
            Scope::Store,
            &[imported(Store::Steam, "620", "Portal 2")],
        )
        .await
        .expect("merge");
        let game_id = &outcome.game_ids[0];
        assert_eq!(
            load_launch_options(&pool, game_id).await.expect("load"),
            LaunchOptions::default()
        );

        let options = LaunchOptions {
            arguments: vec!["-novid".to_owned()],
            environment: [("DXVK_HUD".to_owned(), "fps".to_owned())].into(),
            runner: Some(patina_core::game::Runner::Proton {
                version: "GE-Proton10-4".to_owned(),
            }),
            ..LaunchOptions::default()
        };
        save_launch_options(&pool, game_id, &options)
            .await
            .expect("save");
        assert_eq!(
            load_launch_options(&pool, game_id).await.expect("load"),
            options
        );
    }
}
