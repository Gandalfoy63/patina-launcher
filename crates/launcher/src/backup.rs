//! Backup and export: the library, profiles, play history, collections,
//! metadata edits, themes and settings in one zip, importable on another
//! computer. Games are matched by their merge key, which is the same on
//! every computer.
//!
//! Never in the file: keys and tokens (they live in the keyring), PIN
//! hashes, Depot links, install paths and launch environment variables
//! (they can hold tokens). Importing adds and fills; it never deletes.

use std::collections::{BTreeMap, HashMap};
use std::io::{Read, Write};
use std::path::{Path, PathBuf};

use patina_core::game::Runner;
use patina_core::screenshots::ImageFormat;
use serde::{Deserialize, Serialize};
use sqlx::SqlitePool;
use ts_rs::TS;

use crate::collections::SmartFilter;
use crate::customize::EditedField;
use crate::db::now_seconds;
use crate::error::{CommandError, CommandResult, ErrorCode};
use crate::settings::Settings;
use crate::state::AppState;

const FORMAT_VERSION: u32 = 1;
const MANIFEST_NAME: &str = "backup.json";
const ART_FOLDER: &str = "art";
const MAX_MANIFEST_BYTES: u64 = 64 * 1024 * 1024;
const MAX_ART_BYTES: u64 = 25 * 1024 * 1024;
const MAX_ENTRIES: usize = 20_000;

#[derive(Debug, Serialize, Deserialize)]
struct Backup {
    format: u32,
    app_version: String,
    exported_at: i64,
    settings: Settings,
    themes: Vec<BackupTheme>,
    profiles: Vec<BackupProfile>,
    games: Vec<BackupGame>,
    sessions: Vec<BackupSession>,
    completion: Vec<BackupCompletion>,
    collections: Vec<BackupCollection>,
    achievements: Vec<BackupAchievement>,
    taste: Vec<BackupTaste>,
}

#[derive(Debug, Serialize, Deserialize)]
struct BackupTheme {
    id: String,
    name: String,
    tokens: BTreeMap<String, String>,
}

#[derive(Debug, Serialize, Deserialize)]
struct BackupProfile {
    id: String,
    name: String,
    age_limit: Option<i64>,
    is_child: bool,
    created_at: i64,
}

#[derive(Debug, Serialize, Deserialize)]
struct BackupGame {
    game_key: String,
    title: String,
    platform: String,
    description: Option<String>,
    developer: Option<String>,
    publisher: Option<String>,
    release_year: Option<i64>,
    genres: Vec<String>,
    tags: Vec<String>,
    added_at: i64,
    /// Fields the user changed, with the value they set.
    edits: Vec<BackupEdit>,
    arguments: Vec<String>,
    runner: Option<Runner>,
    emulator_id: Option<String>,
}

#[derive(Debug, Serialize, Deserialize)]
struct BackupEdit {
    field: EditedField,
    /// The text for a name or tags; for art, the picture's name in the zip.
    value: Option<String>,
}

#[derive(Debug, Serialize, Deserialize)]
struct BackupSession {
    profile_id: String,
    game_key: String,
    started_at: i64,
    ended_at: i64,
    duration_seconds: i64,
}

#[derive(Debug, Serialize, Deserialize)]
struct BackupCompletion {
    profile_id: String,
    game_key: String,
    status: String,
    updated_at: i64,
}

#[derive(Debug, Serialize, Deserialize)]
struct BackupCollection {
    profile_id: String,
    name: String,
    filter: Option<SmartFilter>,
    game_keys: Vec<String>,
}

#[derive(Debug, Serialize, Deserialize)]
struct BackupAchievement {
    profile_id: String,
    game_key: String,
    source: String,
    api_name: String,
    unlocked_at: i64,
}

#[derive(Debug, Serialize, Deserialize)]
struct BackupTaste {
    profile_id: String,
    kind: String,
    value: String,
    weight: f64,
}

/// What an import added, for the settings page.
#[derive(Debug, Clone, Default, Serialize, TS)]
#[ts(export)]
pub struct ImportSummary {
    pub profiles: u32,
    pub games: u32,
    pub sessions: u32,
    pub collections: u32,
    pub edits: u32,
}

fn invalid_backup(detail: &str) -> CommandError {
    CommandError::new(ErrorCode::WrongFile, detail.to_owned())
}

fn is_edited_art(field: EditedField) -> bool {
    matches!(
        field,
        EditedField::Cover | EditedField::Hero | EditedField::Logo
    )
}

fn field_name(field: EditedField) -> &'static str {
    match field {
        EditedField::Title => "title",
        EditedField::Tags => "tags",
        EditedField::Cover => "cover",
        EditedField::Hero => "hero",
        EditedField::Logo => "logo",
    }
}

async fn collect(pool: &SqlitePool) -> CommandResult<(Backup, Vec<(String, PathBuf)>)> {
    let settings = crate::db::load_settings(pool).await?;
    let themes = crate::themes::list(pool)
        .await?
        .into_iter()
        .map(|theme| BackupTheme {
            id: theme.id,
            name: theme.name,
            tokens: theme.tokens,
        })
        .collect();
    let profiles = sqlx::query!(
        r#"SELECT id AS "id!", name, age_limit, is_child AS "is_child: bool", created_at FROM profiles"#
    )
    .fetch_all(pool)
    .await?
    .into_iter()
    .map(|row| BackupProfile {
        id: row.id,
        name: row.name,
        age_limit: row.age_limit,
        is_child: row.is_child,
        created_at: row.created_at,
    })
    .collect();

    let edits = sqlx::query!("SELECT game_id, field FROM game_edits")
        .fetch_all(pool)
        .await?;
    let options =
        sqlx::query!("SELECT game_id, arguments, runner, emulator_id FROM launch_options")
            .fetch_all(pool)
            .await?;
    let rows = sqlx::query!(
        r#"SELECT id AS "id!", merge_key, title, platform, description, developer, publisher,
                  release_year, genres, tags, cover_path, hero_path, logo_path, added_at
           FROM games ORDER BY sort_title"#
    )
    .fetch_all(pool)
    .await?;
    let mut keys: HashMap<String, String> = HashMap::new();
    let mut art: Vec<(String, PathBuf)> = Vec::new();
    let mut games = Vec::with_capacity(rows.len());
    for (index, row) in rows.into_iter().enumerate() {
        let mut game_edits = Vec::new();
        for edit in edits.iter().filter(|edit| edit.game_id == row.id) {
            let Some(field) = parse_field(&edit.field) else {
                continue;
            };
            let value = match field {
                EditedField::Title => Some(row.title.clone()),
                EditedField::Tags => Some(row.tags.clone()),
                EditedField::Cover | EditedField::Hero | EditedField::Logo => {
                    let path = match field {
                        EditedField::Cover => row.cover_path.as_deref(),
                        EditedField::Hero => row.hero_path.as_deref(),
                        _ => row.logo_path.as_deref(),
                    };
                    path.map(PathBuf::from).and_then(|path| {
                        let extension = path.extension()?.to_str()?.to_owned();
                        ImageFormat::from_extension(&extension)?;
                        let name =
                            format!("{ART_FOLDER}/{index}-{}.{extension}", field_name(field));
                        art.push((name.clone(), path));
                        Some(name)
                    })
                }
            };
            game_edits.push(BackupEdit { field, value });
        }
        let launch = options.iter().find(|option| option.game_id == row.id);
        keys.insert(row.id.clone(), row.merge_key.clone());
        games.push(BackupGame {
            game_key: row.merge_key,
            title: row.title,
            platform: row.platform,
            description: row.description,
            developer: row.developer,
            publisher: row.publisher,
            release_year: row.release_year,
            genres: serde_json::from_str(&row.genres).unwrap_or_default(),
            tags: serde_json::from_str(&row.tags).unwrap_or_default(),
            added_at: row.added_at,
            edits: game_edits,
            arguments: launch
                .and_then(|launch| serde_json::from_str(&launch.arguments).ok())
                .unwrap_or_default(),
            runner: launch
                .and_then(|launch| launch.runner.as_deref())
                .and_then(|runner| serde_json::from_str(runner).ok()),
            emulator_id: launch.and_then(|launch| launch.emulator_id.clone()),
        });
    }
    let key_of = |game_id: &str| keys.get(game_id).cloned();

    let sessions = sqlx::query!(
        "SELECT game_id, profile_id, started_at, ended_at, duration_seconds FROM play_sessions"
    )
    .fetch_all(pool)
    .await?
    .into_iter()
    .filter_map(|row| {
        Some(BackupSession {
            game_key: key_of(&row.game_id)?,
            profile_id: row.profile_id,
            started_at: row.started_at,
            ended_at: row.ended_at,
            duration_seconds: row.duration_seconds,
        })
    })
    .collect();
    let completion = sqlx::query!("SELECT profile_id, game_id, status, updated_at FROM completion")
        .fetch_all(pool)
        .await?
        .into_iter()
        .filter_map(|row| {
            Some(BackupCompletion {
                game_key: key_of(&row.game_id)?,
                profile_id: row.profile_id,
                status: row.status,
                updated_at: row.updated_at,
            })
        })
        .collect();
    let members =
        sqlx::query!("SELECT collection_id, game_id FROM collection_games ORDER BY added_at")
            .fetch_all(pool)
            .await?;
    let collections =
        sqlx::query!(r#"SELECT id AS "id!", profile_id, name, filter FROM collections"#)
            .fetch_all(pool)
            .await?
            .into_iter()
            .map(|row| BackupCollection {
                game_keys: members
                    .iter()
                    .filter(|member| member.collection_id == row.id)
                    .filter_map(|member| key_of(&member.game_id))
                    .collect(),
                filter: row
                    .filter
                    .as_deref()
                    .and_then(|filter| serde_json::from_str(filter).ok()),
                profile_id: row.profile_id,
                name: row.name,
            })
            .collect();
    let achievements = sqlx::query!(
        "SELECT profile_id, game_id, source, api_name, unlocked_at FROM self_reported_achievements"
    )
    .fetch_all(pool)
    .await?
    .into_iter()
    .filter_map(|row| {
        Some(BackupAchievement {
            game_key: key_of(&row.game_id)?,
            profile_id: row.profile_id,
            source: row.source,
            api_name: row.api_name,
            unlocked_at: row.unlocked_at,
        })
    })
    .collect();
    let taste = sqlx::query!("SELECT profile_id, kind, value, weight FROM taste_adjustments")
        .fetch_all(pool)
        .await?
        .into_iter()
        .map(|row| BackupTaste {
            profile_id: row.profile_id,
            kind: row.kind,
            value: row.value,
            weight: row.weight,
        })
        .collect();

    let backup = Backup {
        format: FORMAT_VERSION,
        app_version: env!("CARGO_PKG_VERSION").to_owned(),
        exported_at: now_seconds(),
        settings,
        themes,
        profiles,
        games,
        sessions,
        completion,
        collections,
        achievements,
        taste,
    };
    Ok((backup, art))
}

fn parse_field(text: &str) -> Option<EditedField> {
    [
        EditedField::Title,
        EditedField::Tags,
        EditedField::Cover,
        EditedField::Hero,
        EditedField::Logo,
    ]
    .into_iter()
    .find(|field| field_name(*field) == text)
}

/// Writes the zip next to `destination`, then moves it in place. Blocking.
fn write_zip(destination: &Path, backup: &Backup, art: &[(String, PathBuf)]) -> CommandResult<()> {
    let partial = destination.with_extension("part");
    let file = std::fs::File::create(&partial)?;
    let mut writer = zip::ZipWriter::new(file);
    let options = zip::write::SimpleFileOptions::default();
    let written = (|| -> CommandResult<()> {
        writer
            .start_file(MANIFEST_NAME, options)
            .map_err(zip_error)?;
        serde_json::to_writer_pretty(&mut writer, backup)
            .map_err(|error| CommandError::new(ErrorCode::Internal, error.to_string()))?;
        for (name, path) in art {
            // A custom picture removed since its edit: the edit keeps its name, the zip skips it.
            let Ok(bytes) = std::fs::read(path) else {
                continue;
            };
            writer.start_file(name, options).map_err(zip_error)?;
            writer.write_all(&bytes)?;
        }
        writer.finish().map_err(zip_error)?;
        Ok(())
    })();
    if let Err(error) = written {
        let _ = std::fs::remove_file(&partial);
        return Err(error);
    }
    std::fs::rename(&partial, destination)?;
    Ok(())
}

fn zip_error(error: zip::result::ZipError) -> CommandError {
    CommandError::new(ErrorCode::Internal, error.to_string())
}

pub async fn export(state: &AppState, destination: PathBuf) -> CommandResult<()> {
    let (backup, art) = collect(&state.pool).await?;
    tokio::task::spawn_blocking(move || write_zip(&destination, &backup, &art)).await?
}

/// The manifest and the art pictures it names, read with every size capped
/// and only the names the manifest gives, so nothing else in the zip is
/// ever extracted. Blocking.
fn read_zip(source: &Path) -> CommandResult<(Backup, HashMap<String, Vec<u8>>)> {
    let file = std::fs::File::open(source)?;
    let mut archive = zip::ZipArchive::new(file)
        .map_err(|_| invalid_backup("the file is not a Patina backup"))?;
    if archive.len() > MAX_ENTRIES {
        return Err(invalid_backup("the backup has too many files"));
    }
    let manifest = read_entry(&mut archive, MANIFEST_NAME, MAX_MANIFEST_BYTES)?
        .ok_or_else(|| invalid_backup("the file is not a Patina backup"))?;
    let backup: Backup =
        serde_json::from_slice(&manifest).map_err(|_| invalid_backup("the backup is damaged"))?;
    if backup.format != FORMAT_VERSION {
        return Err(invalid_backup(
            "the backup comes from another Patina version",
        ));
    }
    let mut art = HashMap::new();
    for game in &backup.games {
        for edit in game.edits.iter().filter(|edit| is_edited_art(edit.field)) {
            let Some(name) = edit.value.as_deref() else {
                continue;
            };
            if !name.starts_with("art/") || name.contains("..") || art.contains_key(name) {
                continue;
            }
            if let Some(bytes) = read_entry(&mut archive, name, MAX_ART_BYTES)?
                && ImageFormat::sniff(&bytes[..bytes.len().min(12)]).is_some()
            {
                art.insert(name.to_owned(), bytes);
            }
        }
    }
    Ok((backup, art))
}

fn read_entry(
    archive: &mut zip::ZipArchive<std::fs::File>,
    name: &str,
    limit: u64,
) -> CommandResult<Option<Vec<u8>>> {
    let entry = match archive.by_name(name) {
        Ok(entry) => entry,
        Err(zip::result::ZipError::FileNotFound) => return Ok(None),
        Err(_) => return Err(invalid_backup("the backup is damaged")),
    };
    if entry.size() > limit {
        return Err(invalid_backup("a file in the backup is too large"));
    }
    let mut bytes = Vec::new();
    // The declared size can lie: the read stops at the limit either way.
    entry.take(limit + 1).read_to_end(&mut bytes)?;
    if bytes.len() as u64 > limit {
        return Err(invalid_backup("a file in the backup is too large"));
    }
    Ok(Some(bytes))
}

pub async fn import(state: &AppState, source: PathBuf) -> CommandResult<ImportSummary> {
    let (backup, art) = tokio::task::spawn_blocking(move || read_zip(&source)).await??;
    let summary = import_into(&state.pool, &state.paths.data_dir, backup, &art).await?;
    crate::import::reindex(state).await?;
    Ok(summary)
}

async fn import_into(
    pool: &SqlitePool,
    data_dir: &Path,
    backup: Backup,
    art: &HashMap<String, Vec<u8>>,
) -> CommandResult<ImportSummary> {
    let mut summary = ImportSummary::default();

    let local_profiles: Vec<String> = sqlx::query_scalar!(r#"SELECT id AS "id!" FROM profiles"#)
        .fetch_all(pool)
        .await?;
    for profile in &backup.profiles {
        if uuid::Uuid::try_parse(&profile.id).is_err() || local_profiles.contains(&profile.id) {
            continue;
        }
        let name: String = profile.name.trim().chars().take(40).collect();
        if name.is_empty() {
            continue;
        }
        sqlx::query!(
            "INSERT INTO profiles (id, name, age_limit, is_child, created_at) VALUES (?, ?, ?, ?, ?)",
            profile.id,
            name,
            profile.age_limit,
            profile.is_child,
            profile.created_at
        )
        .execute(pool)
        .await?;
        summary.profiles += 1;
    }
    let profiles: Vec<String> = sqlx::query_scalar!(r#"SELECT id AS "id!" FROM profiles"#)
        .fetch_all(pool)
        .await?;

    let mut game_ids: HashMap<String, String> = HashMap::new();
    for game in &backup.games {
        let (game_id, is_new) = import_game(pool, game).await?;
        summary.games += u32::from(is_new);
        summary.edits += import_edits(pool, data_dir, &game_id, game, art).await?;
        game_ids.insert(game.game_key.clone(), game_id);
    }
    let id_of = |key: &str| game_ids.get(key).cloned();
    let has_profile = |id: &str| profiles.iter().any(|profile| profile == id);

    for session in backup
        .sessions
        .iter()
        .filter(|session| has_profile(&session.profile_id))
    {
        let Some(game_id) = id_of(&session.game_key) else {
            continue;
        };
        let inserted = sqlx::query!(
            "INSERT INTO play_sessions (game_id, profile_id, started_at, ended_at, duration_seconds)
             SELECT ?1, ?2, ?3, ?4, ?5 WHERE NOT EXISTS (
                 SELECT 1 FROM play_sessions WHERE game_id = ?1 AND profile_id = ?2 AND started_at = ?3)",
            game_id,
            session.profile_id,
            session.started_at,
            session.ended_at,
            session.duration_seconds
        )
        .execute(pool)
        .await?;
        summary.sessions += u32::try_from(inserted.rows_affected()).unwrap_or(0);
    }
    for entry in backup
        .completion
        .iter()
        .filter(|entry| has_profile(&entry.profile_id))
    {
        let Some(game_id) = id_of(&entry.game_key) else {
            continue;
        };
        if !matches!(
            entry.status.as_str(),
            "backlog" | "playing" | "beaten" | "abandoned"
        ) {
            continue;
        }
        sqlx::query!(
            "INSERT INTO completion (profile_id, game_id, status, updated_at) VALUES (?, ?, ?, ?)
             ON CONFLICT (profile_id, game_id) DO UPDATE SET status = excluded.status, updated_at = excluded.updated_at
             WHERE excluded.updated_at > completion.updated_at",
            entry.profile_id,
            game_id,
            entry.status,
            entry.updated_at
        )
        .execute(pool)
        .await?;
    }
    for collection in backup
        .collections
        .iter()
        .filter(|entry| has_profile(&entry.profile_id))
    {
        summary.collections += import_collection(pool, collection, &id_of).await?;
    }
    for achievement in backup
        .achievements
        .iter()
        .filter(|entry| has_profile(&entry.profile_id))
    {
        let Some(game_id) = id_of(&achievement.game_key) else {
            continue;
        };
        sqlx::query!(
            "INSERT INTO self_reported_achievements (profile_id, game_id, source, api_name, unlocked_at)
             VALUES (?, ?, ?, ?, ?) ON CONFLICT DO NOTHING",
            achievement.profile_id,
            game_id,
            achievement.source,
            achievement.api_name,
            achievement.unlocked_at
        )
        .execute(pool)
        .await?;
    }
    for taste in backup
        .taste
        .iter()
        .filter(|entry| has_profile(&entry.profile_id))
    {
        if !matches!(taste.kind.as_str(), "genre" | "tag" | "platform" | "era")
            || !(-1.0..=1.0).contains(&taste.weight)
        {
            continue;
        }
        sqlx::query!(
            "INSERT INTO taste_adjustments (profile_id, kind, value, weight) VALUES (?, ?, ?, ?)
             ON CONFLICT (profile_id, kind, value) DO UPDATE SET weight = excluded.weight",
            taste.profile_id,
            taste.kind,
            taste.value,
            taste.weight
        )
        .execute(pool)
        .await?;
    }

    let theme_ids = import_themes(pool, &backup.themes).await?;
    import_settings(pool, backup.settings, &theme_ids).await?;
    Ok(summary)
}

/// Finds the game by its key, or adds it without sources: a store scan or
/// a ROM folder on this computer attaches them later.
async fn import_game(pool: &SqlitePool, game: &BackupGame) -> CommandResult<(String, bool)> {
    if let Some(id) = sqlx::query_scalar!("SELECT id FROM games WHERE merge_key = ?", game.game_key)
        .fetch_optional(pool)
        .await?
    {
        return Ok((id, false));
    }
    let title = game.title.trim();
    if title.is_empty()
        || game.game_key.is_empty()
        || patina_core::platform::Platform::from_folder(&game.platform).is_none()
    {
        return Err(invalid_backup(
            "the backup has a game without a name or platform",
        ));
    }
    let id = uuid::Uuid::new_v4().to_string();
    let sort = crate::library::sort_title(title);
    let genres = serde_json::to_string(&game.genres).expect("strings serialize");
    let tags = serde_json::to_string(&game.tags).expect("strings serialize");
    let now = now_seconds();
    sqlx::query!(
        "INSERT INTO games (id, title, sort_title, platform, merge_key, description, developer, publisher,
             release_year, genres, tags, added_at, updated_at)
         VALUES (?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?)",
        id,
        title,
        sort,
        game.platform,
        game.game_key,
        game.description,
        game.developer,
        game.publisher,
        game.release_year,
        genres,
        tags,
        game.added_at,
        now
    )
    .execute(pool)
    .await?;
    let has_options =
        !game.arguments.is_empty() || game.runner.is_some() || game.emulator_id.is_some();
    if has_options {
        let options = crate::model::LaunchOptions {
            arguments: game.arguments.clone(),
            runner: game.runner.clone(),
            emulator_id: game.emulator_id.clone(),
            ..crate::model::LaunchOptions::default()
        };
        crate::library::save_launch_options(pool, &id, &options).await?;
    }
    Ok((id, true))
}

async fn import_edits(
    pool: &SqlitePool,
    data_dir: &Path,
    game_id: &str,
    game: &BackupGame,
    art: &HashMap<String, Vec<u8>>,
) -> CommandResult<u32> {
    use crate::customize::{clean_tags, clean_title, set_field};
    let mut count = 0;
    for edit in &game.edits {
        let Some(value) = edit.value.as_deref() else {
            continue;
        };
        match edit.field {
            EditedField::Title => {
                let Ok(title) = clean_title(value) else {
                    continue;
                };
                set_field(pool, game_id, EditedField::Title, Some(&title)).await?;
            }
            EditedField::Tags => {
                let tags: Vec<String> = serde_json::from_str(value).unwrap_or_default();
                let Ok(tags) = clean_tags(&tags) else {
                    continue;
                };
                let tags = serde_json::to_string(&tags).expect("strings serialize");
                set_field(pool, game_id, EditedField::Tags, Some(&tags)).await?;
            }
            field @ (EditedField::Cover | EditedField::Hero | EditedField::Logo) => {
                let Some(bytes) = art.get(value) else {
                    continue;
                };
                let data_dir = data_dir.to_path_buf();
                let (id, bytes) = (game_id.to_owned(), bytes.clone());
                let copied = tokio::task::spawn_blocking(move || -> CommandResult<PathBuf> {
                    // copy_art checks a file like a picked one, so the picture goes through a file.
                    let staged = data_dir.join(format!(".backup-art-{}", uuid::Uuid::new_v4()));
                    std::fs::write(&staged, &bytes)?;
                    let copied = crate::customize::copy_art(&data_dir, &id, field, &staged);
                    let _ = std::fs::remove_file(&staged);
                    copied
                })
                .await??;
                let text = copied.to_string_lossy().into_owned();
                set_field(pool, game_id, field, Some(&text)).await?;
            }
        }
        count += 1;
    }
    Ok(count)
}

async fn import_collection(
    pool: &SqlitePool,
    collection: &BackupCollection,
    id_of: &impl Fn(&str) -> Option<String>,
) -> CommandResult<u32> {
    let existing = sqlx::query_scalar!(
        "SELECT id FROM collections WHERE profile_id = ? AND name = ?",
        collection.profile_id,
        collection.name
    )
    .fetch_optional(pool)
    .await?;
    let (id, is_new) = match existing {
        Some(id) => (id, false),
        None => match crate::collections::create(
            pool,
            &collection.profile_id,
            &collection.name,
            collection.filter.as_ref(),
        )
        .await
        {
            Ok(id) => (id, true),
            // A name or filter this version refuses: the rest still imports.
            Err(error) if error.code == ErrorCode::InvalidInput => return Ok(0),
            Err(error) => return Err(error),
        },
    };
    if collection.filter.is_none() {
        for key in &collection.game_keys {
            if let Some(game_id) = id_of(key) {
                crate::collections::set_member(pool, &collection.profile_id, &id, &game_id, true)
                    .await?;
            }
        }
    }
    Ok(u32::from(is_new))
}

/// Adds themes this computer does not have; returns backup id to local id.
async fn import_themes(
    pool: &SqlitePool,
    themes: &[BackupTheme],
) -> CommandResult<HashMap<String, String>> {
    let local = crate::themes::list(pool).await?;
    let mut ids = HashMap::new();
    for theme in themes {
        let tokens: BTreeMap<String, String> = theme
            .tokens
            .iter()
            .filter(|(name, value)| {
                crate::themes::THEME_TOKENS.contains(&name.as_str())
                    && crate::themes::is_color(value)
            })
            .map(|(name, value)| (name.clone(), value.clone()))
            .collect();
        if tokens.is_empty() {
            continue;
        }
        if let Some(same) = local
            .iter()
            .find(|local| local.name == theme.name && local.tokens == tokens)
        {
            ids.insert(theme.id.clone(), same.id.clone());
            continue;
        }
        let id = uuid::Uuid::new_v4().to_string();
        let name: String = theme.name.trim().chars().take(60).collect();
        let stored = serde_json::to_string(&tokens).expect("tokens serialize");
        let now = now_seconds();
        sqlx::query!(
            "INSERT INTO themes (id, name, tokens, imported_at) VALUES (?, ?, ?, ?)",
            id,
            name,
            stored,
            now
        )
        .execute(pool)
        .await?;
        ids.insert(theme.id.clone(), id);
    }
    Ok(ids)
}

/// Takes the backup's settings, keeping what belongs to this computer:
/// onboarding and start with the system.
async fn import_settings(
    pool: &SqlitePool,
    mut settings: Settings,
    theme_ids: &HashMap<String, String>,
) -> CommandResult<()> {
    let local = crate::db::load_settings(pool).await?;
    settings.is_onboarded = local.is_onboarded;
    settings.start_with_os = local.start_with_os;
    settings.custom_theme_id = settings
        .custom_theme_id
        .as_ref()
        .and_then(|id| theme_ids.get(id).cloned());
    crate::db::save_settings(pool, &settings).await?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn empty_backup() -> Backup {
        Backup {
            format: FORMAT_VERSION,
            app_version: "0.1.0".to_owned(),
            exported_at: 0,
            settings: Settings::default(),
            themes: Vec::new(),
            profiles: Vec::new(),
            games: Vec::new(),
            sessions: Vec::new(),
            completion: Vec::new(),
            collections: Vec::new(),
            achievements: Vec::new(),
            taste: Vec::new(),
        }
    }

    #[test]
    fn a_written_backup_reads_back_with_its_art() {
        let folder = tempfile::tempdir().unwrap();
        let cover = folder.path().join("cover.png");
        std::fs::write(&cover, b"\x89PNG\r\n\x1a\ncover").unwrap();
        let mut backup = empty_backup();
        backup.games.push(BackupGame {
            game_key: "celeste|pc".to_owned(),
            title: "Celeste".to_owned(),
            platform: "pc".to_owned(),
            description: None,
            developer: None,
            publisher: None,
            release_year: Some(2018),
            genres: vec!["Platformer".to_owned()],
            tags: Vec::new(),
            added_at: 1,
            edits: vec![BackupEdit {
                field: EditedField::Cover,
                value: Some("art/0-cover.png".to_owned()),
            }],
            arguments: Vec::new(),
            runner: None,
            emulator_id: None,
        });
        let file = folder.path().join("backup.zip");
        write_zip(&file, &backup, &[("art/0-cover.png".to_owned(), cover)]).unwrap();
        let (read, art) = read_zip(&file).unwrap();
        assert_eq!(read.games.len(), 1);
        assert_eq!(art["art/0-cover.png"], b"\x89PNG\r\n\x1a\ncover");
    }

    #[test]
    fn refuses_foreign_or_unsafe_zips() {
        let folder = tempfile::tempdir().unwrap();
        let file = folder.path().join("other.zip");
        let mut writer = zip::ZipWriter::new(std::fs::File::create(&file).unwrap());
        writer
            .start_file("notes.txt", zip::write::SimpleFileOptions::default())
            .unwrap();
        writer.write_all(b"hello").unwrap();
        writer.finish().unwrap();
        assert!(read_zip(&file).is_err(), "no manifest");

        // Art named outside art/ is never read, whatever the manifest says.
        let mut backup = empty_backup();
        backup.games.push(BackupGame {
            game_key: "celeste|pc".to_owned(),
            title: "Celeste".to_owned(),
            platform: "pc".to_owned(),
            description: None,
            developer: None,
            publisher: None,
            release_year: None,
            genres: Vec::new(),
            tags: Vec::new(),
            added_at: 1,
            edits: vec![BackupEdit {
                field: EditedField::Logo,
                value: Some("../../etc/passwd".to_owned()),
            }],
            arguments: Vec::new(),
            runner: None,
            emulator_id: None,
        });
        let file = folder.path().join("sneaky.zip");
        write_zip(&file, &backup, &[]).unwrap();
        let (_, art) = read_zip(&file).unwrap();
        assert!(art.is_empty());
    }

    #[tokio::test]
    async fn a_backup_moves_history_collections_and_edits_to_another_computer() {
        let source = crate::db::test_pool().await;
        let profile = crate::db::ensure_active_profile(&source).await.unwrap();
        let game_id = uuid::Uuid::new_v4().to_string();
        sqlx::query(
            "INSERT INTO games (id, title, sort_title, platform, merge_key, added_at, updated_at)
             VALUES (?, 'Celeste', 'celeste', 'pc', 'celeste|pc', 5, 5)",
        )
        .bind(&game_id)
        .execute(&source)
        .await
        .unwrap();
        sqlx::query(
            "INSERT INTO play_sessions (game_id, profile_id, started_at, ended_at, duration_seconds)
             VALUES (?, ?, 100, 700, 600)",
        )
        .bind(&game_id)
        .bind(&profile)
        .execute(&source)
        .await
        .unwrap();
        crate::customize::set_field(
            &source,
            &game_id,
            EditedField::Title,
            Some("Celeste Classic"),
        )
        .await
        .unwrap();
        let collection = crate::collections::create(&source, &profile, "Hard", None)
            .await
            .unwrap();
        crate::collections::set_member(&source, &profile, &collection, &game_id, true)
            .await
            .unwrap();
        let mut settings = Settings::default();
        settings.accent = crate::settings::Accent::Rose;
        crate::db::save_settings(&source, &settings).await.unwrap();
        let (backup, art) = collect(&source).await.unwrap();
        let folder = tempfile::tempdir().unwrap();
        let file = folder.path().join("backup.zip");
        write_zip(&file, &backup, &art).unwrap();

        let target = crate::db::test_pool().await;
        let (read, art) = read_zip(&file).unwrap();
        let summary = import_into(&target, folder.path(), read, &art)
            .await
            .unwrap();
        assert_eq!(
            (summary.profiles, summary.games, summary.sessions),
            (1, 1, 1)
        );
        assert_eq!((summary.collections, summary.edits), (1, 1));
        let title = sqlx::query_scalar!("SELECT title FROM games WHERE merge_key = 'celeste|pc'")
            .fetch_one(&target)
            .await
            .unwrap();
        assert_eq!(title, "Celeste Classic");
        assert_eq!(
            crate::collections::list(&target, &profile).await.unwrap()[0]
                .game_ids
                .len(),
            1
        );
        assert_eq!(
            crate::db::load_settings(&target).await.unwrap().accent,
            crate::settings::Accent::Rose
        );

        // Importing twice adds nothing.
        let (read, art) = read_zip(&file).unwrap();
        let again = import_into(&target, folder.path(), read, &art)
            .await
            .unwrap();
        assert_eq!(
            (
                again.profiles,
                again.games,
                again.sessions,
                again.collections
            ),
            (0, 0, 0, 0)
        );
    }

    #[tokio::test]
    async fn the_manifest_holds_no_pin_or_depot_link() {
        let pool = crate::db::test_pool().await;
        let profile = crate::db::ensure_active_profile(&pool).await.unwrap();
        sqlx::query("UPDATE profiles SET pin_hash = 'secret-pin-hash' WHERE id = ?")
            .bind(&profile)
            .execute(&pool)
            .await
            .unwrap();
        sqlx::query(
            "INSERT INTO depot_links (profile_id, url, username, display_name, depot_name, linked_at)
             VALUES (?, 'https://depot.example', 'sam', 'Sam', 'Home', 0)",
        )
        .bind(&profile)
        .execute(&pool)
        .await
        .unwrap();
        let (backup, _) = collect(&pool).await.unwrap();
        let text = serde_json::to_string(&backup).unwrap();
        assert!(!text.contains("secret-pin-hash"));
        assert!(!text.contains("depot.example"));
        assert_eq!(backup.profiles.len(), 1);
    }
}
