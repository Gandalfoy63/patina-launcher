//! mod.io (https://docs.mod.io): finding a game's mods and installing them,
//! with the person's own read-only API key from the system keyring. The
//! game on mod.io is matched by name once, and the person confirms it when
//! the name is not an exact match.

use serde::{Deserialize, Serialize};
use ts_rs::TS;

use crate::error::{CommandError, CommandResult, ErrorCode};
use crate::mods::{ExpectedFile, ModOrigin, archive_extension};
use crate::secrets::{self, Secret};
use crate::state::AppState;

const API: &str = "https://api.mod.io/v1";
const SOURCE: &str = "modio";
const RESULTS_PER_PAGE: u32 = 20;
const MAX_QUERY_LENGTH: usize = 100;

#[derive(Debug, Clone, Deserialize)]
struct Page<T> {
    data: Vec<T>,
}

#[derive(Debug, Clone, Deserialize)]
struct Game {
    id: i64,
    name: String,
}

#[derive(Debug, Clone, Deserialize)]
struct Mod {
    id: i64,
    name: String,
    #[serde(default)]
    summary: String,
    profile_url: String,
    modfile: Option<ModFile>,
    stats: Option<Stats>,
}

#[derive(Debug, Clone, Deserialize)]
struct Stats {
    #[serde(default)]
    downloads_total: i64,
}

#[derive(Debug, Clone, Deserialize)]
struct ModFile {
    id: i64,
    filesize: u64,
    filehash: FileHash,
    filename: String,
    version: Option<String>,
    /// 1 when the virus scan found something.
    #[serde(default)]
    virus_positive: i64,
    download: Download,
}

#[derive(Debug, Clone, Deserialize)]
struct FileHash {
    md5: String,
}

#[derive(Debug, Clone, Deserialize)]
struct Download {
    binary_url: String,
}

#[derive(Debug, Deserialize)]
struct ErrorBody {
    error: ErrorDetail,
}

#[derive(Debug, Deserialize)]
struct ErrorDetail {
    message: String,
}

/// A game on mod.io.
#[derive(Debug, Clone, Serialize, TS)]
#[ts(export)]
pub struct ModioGame {
    #[ts(type = "number")]
    pub id: i64,
    pub name: String,
}

/// What the mod.io panel of a game shows first.
#[derive(Debug, Clone, Serialize, TS)]
#[ts(export)]
pub struct ModioStatus {
    pub has_key: bool,
    /// The game on mod.io this game's mods come from.
    pub game: Option<ModioGame>,
    /// Games whose name matches, when none is linked yet.
    pub candidates: Vec<ModioGame>,
}

#[derive(Debug, Clone, Serialize, TS)]
#[ts(export)]
pub struct ModioMod {
    #[ts(type = "number")]
    pub id: i64,
    pub name: String,
    pub summary: String,
    pub profile_url: String,
    pub version: Option<String>,
    #[ts(type = "number | null")]
    pub size_bytes: Option<u64>,
    #[ts(type = "number")]
    pub downloads_total: i64,
    pub is_installed: bool,
    /// Installed, and mod.io has a newer file.
    pub has_update: bool,
}

async fn api_key() -> CommandResult<String> {
    tokio::task::spawn_blocking(|| secrets::get(Secret::ModioApiKey))
        .await??
        .ok_or_else(|| {
            CommandError::new(
                ErrorCode::Unauthorized,
                "add your mod.io API key in Settings",
            )
        })
}

async fn get<T: serde::de::DeserializeOwned>(
    state: &AppState,
    key: &str,
    path: &str,
    query: &[(&str, String)],
) -> CommandResult<T> {
    let response = state
        .http
        .get(format!("{API}{path}"))
        .query(&[("api_key", key)])
        .query(query)
        .send()
        .await
        .map_err(|error| error.without_url())?;
    let status = response.status();
    if status.is_success() {
        return response.json().await.map_err(|error| {
            CommandError::new(ErrorCode::Network, error.without_url().to_string())
        });
    }
    let message = response
        .json::<ErrorBody>()
        .await
        .map(|body| body.error.message)
        .unwrap_or_else(|_| status.to_string());
    let code = match status.as_u16() {
        401 | 403 => ErrorCode::Unauthorized,
        404 => ErrorCode::NotFound,
        _ => ErrorCode::Network,
    };
    Err(CommandError::new(code, format!("mod.io: {message}")))
}

async fn game_title(state: &AppState, game_id: &str) -> CommandResult<String> {
    sqlx::query_scalar!("SELECT title FROM games WHERE id = ?", game_id)
        .fetch_optional(&state.pool)
        .await?
        .ok_or_else(|| CommandError::not_found("game"))
}

async fn linked_game(state: &AppState, game_id: &str) -> CommandResult<Option<ModioGame>> {
    let row = sqlx::query!(
        "SELECT modio_game_id, modio_game_name FROM mod_game_links WHERE game_id = ?",
        game_id
    )
    .fetch_optional(&state.pool)
    .await?;
    Ok(row.map(|row| ModioGame {
        id: row.modio_game_id,
        name: row.modio_game_name,
    }))
}

async fn save_link(state: &AppState, game_id: &str, game: &ModioGame) -> CommandResult<()> {
    sqlx::query!(
        "INSERT INTO mod_game_links (game_id, modio_game_id, modio_game_name) VALUES (?, ?, ?)
         ON CONFLICT (game_id) DO UPDATE SET modio_game_id = excluded.modio_game_id,
             modio_game_name = excluded.modio_game_name",
        game_id,
        game.id,
        game.name
    )
    .execute(&state.pool)
    .await?;
    Ok(())
}

/// Folds case and punctuation, so "DOOM: Eternal" matches "Doom Eternal".
fn comparable(name: &str) -> String {
    name.chars()
        .filter(|character| character.is_alphanumeric())
        .flat_map(char::to_lowercase)
        .collect()
}

/// The candidate whose name is the game's title, if exactly one is.
fn exact_match<'a>(title: &str, candidates: &'a [ModioGame]) -> Option<&'a ModioGame> {
    let wanted = comparable(title);
    let mut matches = candidates
        .iter()
        .filter(|game| comparable(&game.name) == wanted);
    let first = matches.next()?;
    matches.next().is_none().then_some(first)
}

pub async fn status(state: &AppState, game_id: &str) -> CommandResult<ModioStatus> {
    let Ok(key) = api_key().await else {
        return Ok(ModioStatus {
            has_key: false,
            game: None,
            candidates: Vec::new(),
        });
    };
    if let Some(game) = linked_game(state, game_id).await? {
        return Ok(ModioStatus {
            has_key: true,
            game: Some(game),
            candidates: Vec::new(),
        });
    }
    let title = game_title(state, game_id).await?;
    let query: String = title.chars().take(MAX_QUERY_LENGTH).collect();
    let page: Page<Game> = get(
        state,
        &key,
        "/games",
        &[("_q", query), ("_limit", RESULTS_PER_PAGE.to_string())],
    )
    .await?;
    let candidates: Vec<ModioGame> = page
        .data
        .into_iter()
        .map(|game| ModioGame {
            id: game.id,
            name: game.name,
        })
        .collect();
    if let Some(game) = exact_match(&title, &candidates).cloned() {
        save_link(state, game_id, &game).await?;
        return Ok(ModioStatus {
            has_key: true,
            game: Some(game),
            candidates: Vec::new(),
        });
    }
    Ok(ModioStatus {
        has_key: true,
        game: None,
        candidates,
    })
}

/// Links the game to the mod.io game the person picked.
pub async fn link(state: &AppState, game_id: &str, modio_game_id: i64) -> CommandResult<()> {
    let key = api_key().await?;
    let game: Game = get(state, &key, &format!("/games/{modio_game_id}"), &[]).await?;
    save_link(
        state,
        game_id,
        &ModioGame {
            id: game.id,
            name: game.name,
        },
    )
    .await
}

async fn require_link(state: &AppState, game_id: &str) -> CommandResult<ModioGame> {
    linked_game(state, game_id)
        .await?
        .ok_or_else(|| CommandError::new(ErrorCode::InvalidInput, "pick the game on mod.io first"))
}

/// The game's most downloaded mods, or those matching `query`.
pub async fn search(state: &AppState, game_id: &str, query: &str) -> CommandResult<Vec<ModioMod>> {
    let key = api_key().await?;
    let game = require_link(state, game_id).await?;
    let mut parameters = vec![
        ("_sort", "-downloads_total".to_owned()),
        ("_limit", RESULTS_PER_PAGE.to_string()),
    ];
    let query = query.trim();
    if !query.is_empty() {
        parameters.push(("_q", query.chars().take(MAX_QUERY_LENGTH).collect()));
    }
    let page: Page<Mod> = get(
        state,
        &key,
        &format!("/games/{}/mods", game.id),
        &parameters,
    )
    .await?;
    let installed = sqlx::query!(
        "SELECT source_mod_id, source_file_id FROM mods WHERE game_id = ? AND source = ?",
        game_id,
        SOURCE
    )
    .fetch_all(&state.pool)
    .await?;
    Ok(page
        .data
        .into_iter()
        .map(|found| {
            let installed_file = installed
                .iter()
                .find(|row| row.source_mod_id.as_deref() == Some(found.id.to_string().as_str()))
                .map(|row| row.source_file_id.clone());
            let current_file = found.modfile.as_ref().map(|file| file.id.to_string());
            ModioMod {
                id: found.id,
                summary: found.summary,
                profile_url: found.profile_url,
                version: found.modfile.as_ref().and_then(|file| file.version.clone()),
                size_bytes: found.modfile.as_ref().map(|file| file.filesize),
                downloads_total: found.stats.map(|stats| stats.downloads_total).unwrap_or(0),
                is_installed: installed_file.is_some(),
                has_update: installed_file.is_some_and(|file| file != current_file),
                name: found.name,
            }
        })
        .collect())
}

/// Installs a mod's current file, or updates the installed copy.
pub async fn install(state: &AppState, game_id: &str, modio_mod_id: i64) -> CommandResult<i64> {
    let game = require_link(state, game_id).await?;
    install_from(state, game_id, game.id, modio_mod_id, None).await
}

/// Installs a mod of `modio_game_id` into a library game: `file_id`, or
/// the mod's current file.
pub(crate) async fn install_from(
    state: &AppState,
    game_id: &str,
    modio_game_id: i64,
    modio_mod_id: i64,
    file_id: Option<i64>,
) -> CommandResult<i64> {
    let key = api_key().await?;
    let base = format!("/games/{modio_game_id}/mods/{modio_mod_id}");
    let found: Mod = get(state, &key, &base, &[]).await?;
    let file = match file_id {
        Some(file_id) => get(state, &key, &format!("{base}/files/{file_id}"), &[]).await?,
        None => found.modfile.clone().ok_or_else(|| {
            CommandError::new(ErrorCode::NotFound, "this mod has no file to download")
        })?,
    };
    if file.virus_positive != 0 {
        return Err(CommandError::new(
            ErrorCode::WrongFile,
            "mod.io flagged this file in its virus scan",
        ));
    }
    let extension = archive_extension(&file.filename).ok_or_else(|| {
        CommandError::new(
            ErrorCode::WrongFile,
            "this mod is not a .zip or .7z archive",
        )
    })?;
    let origin = ModOrigin {
        source: SOURCE,
        source_mod_id: Some(found.id.to_string()),
        source_file_id: Some(file.id.to_string()),
        name: found.name.clone(),
        version: file.version.clone(),
    };
    let expected = ExpectedFile {
        size: Some(file.filesize),
        md5: Some(file.filehash.md5.trim()),
    };
    crate::mods::install_download(
        state,
        game_id,
        &file.download.binary_url,
        &format!("modio-{}.{extension}", file.id),
        &expected,
        origin,
    )
    .await
}

#[cfg(test)]
mod tests {
    use super::*;

    const MODS_PAGE: &str = r#"{
        "data": [{
            "id": 2, "game_id": 1, "name": "HD Pack", "name_id": "hd-pack",
            "summary": "Sharper textures.", "profile_url": "https://mod.io/g/game/m/hd-pack",
            "stats": {"downloads_total": 1200},
            "modfile": {
                "id": 7, "mod_id": 2, "filesize": 3, "filename": "hd-pack.zip", "version": "1.1",
                "virus_positive": 0, "filehash": {"md5": "900150983cd24fb0d6963f7d28e17f72"},
                "download": {"binary_url": "https://api.mod.io/v1/games/1/mods/2/files/7/download", "date_expires": 1}
            }
        }],
        "result_count": 1, "result_offset": 0, "result_limit": 20, "result_total": 1
    }"#;

    #[test]
    fn reads_the_fields_patina_uses() {
        let page: Page<Mod> = serde_json::from_str(MODS_PAGE).unwrap();
        let found = &page.data[0];
        let file = found.modfile.as_ref().unwrap();
        assert_eq!(found.name, "HD Pack");
        assert_eq!(file.filesize, 3);
        assert_eq!(file.filehash.md5, "900150983cd24fb0d6963f7d28e17f72");
        assert_eq!(archive_extension(&file.filename), Some("zip"));
        assert_eq!(archive_extension("mod.rar"), None);
    }

    #[test]
    fn games_link_only_on_one_exact_name() {
        let games = |names: &[&str]| -> Vec<ModioGame> {
            names
                .iter()
                .enumerate()
                .map(|(index, name)| ModioGame {
                    id: index as i64,
                    name: (*name).to_owned(),
                })
                .collect()
        };
        let candidates = games(&["DOOM: Eternal", "Doom 3"]);
        assert_eq!(
            exact_match("Doom Eternal", &candidates).map(|game| game.id),
            Some(0)
        );
        assert!(exact_match("Doom", &candidates).is_none());
        assert!(exact_match("Doom Eternal", &games(&["Doom Eternal", "DOOM Eternal"])).is_none());
    }
}
