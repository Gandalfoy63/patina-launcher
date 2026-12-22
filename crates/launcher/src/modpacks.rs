//! Modpacks on the Depot (`patina_core::modpacks`): sharing the active mod
//! profile, and installing someone's modpack as a new profile. Mods come
//! from their source with this person's own accounts; mods added from a
//! file cannot be shared, and Nexus mods need Premium to download without
//! the website, so the others open on Nexus for "Mod manager download".

use std::path::{Path, PathBuf};

use patina_core::modpacks::{
    MAX_CONFIG_FILE_BYTES, MAX_CONFIG_FILES, ModSource, ModpackConfigFile, ModpackMod,
    ModpackSummary, NewModpack, is_valid_config_path, is_valid_modpack,
};
use patina_core::social::PresenceGame;
use serde::{Deserialize, Serialize};
use ts_rs::TS;

use crate::error::{CommandError, CommandResult, ErrorCode};
use crate::mods::{ModContent, ModOrigin};
use crate::state::AppState;

const MAX_PROFILE_NAME_CHARACTERS: usize = 60;

/// What sharing the active profile would publish.
#[derive(Debug, Clone, Serialize, TS)]
#[ts(export)]
pub struct ModpackDraft {
    pub mods: Vec<ModpackMod>,
    /// Mods that cannot be shared: added from a file, or from a game no
    /// longer linked to its source.
    pub left_out: Vec<String>,
    /// Where config files are picked from.
    pub game_folder: Option<String>,
}

#[derive(Debug, Clone, Deserialize, TS)]
#[ts(export)]
pub struct PublishModpack {
    pub name: String,
    pub description: String,
    /// Files in the game folder to include, as picked.
    pub config_paths: Vec<String>,
    /// One of the person's own modpacks to replace.
    #[ts(type = "number | null")]
    pub replaces: Option<i64>,
}

/// A mod the person downloads on the website.
#[derive(Debug, Clone, Serialize, TS)]
#[ts(export)]
pub struct ManualMod {
    pub name: String,
    pub url: String,
}

#[derive(Debug, Clone, Serialize, TS)]
#[ts(export)]
pub struct FailedMod {
    pub name: String,
    pub reason: String,
}

#[derive(Debug, Clone, Serialize, TS)]
#[ts(export)]
pub struct ModpackInstall {
    pub profile_name: String,
    pub installed: u32,
    pub to_open: Vec<ManualMod>,
    pub failed: Vec<FailedMod>,
}

struct ProfileRow {
    name: String,
    version: Option<String>,
    source: String,
    source_mod_id: Option<String>,
    source_file_id: Option<String>,
    is_enabled: bool,
}

async fn game_ref(
    state: &AppState,
    game_id: &str,
) -> CommandResult<(PresenceGame, Option<String>)> {
    let row = sqlx::query!(
        "SELECT merge_key, title, platform,
                (SELECT version FROM game_sources WHERE game_id = games.id AND is_installed = 1
                 ORDER BY store LIMIT 1) AS version
         FROM games WHERE id = ?",
        game_id
    )
    .fetch_optional(&state.pool)
    .await?
    .ok_or_else(|| CommandError::not_found("game"))?;
    Ok((
        PresenceGame {
            game_key: row.merge_key,
            title: row.title,
            platform: row.platform,
        },
        row.version,
    ))
}

async fn game_folder(state: &AppState, game_id: &str) -> CommandResult<Option<PathBuf>> {
    let folder = sqlx::query_scalar!(
        "SELECT install_path FROM game_sources
         WHERE game_id = ? AND is_installed = 1 AND install_path IS NOT NULL AND launch_kind != 'rom'
         ORDER BY store LIMIT 1",
        game_id
    )
    .fetch_optional(&state.pool)
    .await?
    .flatten();
    Ok(folder.map(PathBuf::from).filter(|folder| folder.is_dir()))
}

pub async fn draft(state: &AppState, game_id: &str) -> CommandResult<ModpackDraft> {
    let rows = sqlx::query_as!(
        ProfileRow,
        r#"SELECT mods.name, mods.version, mods.source, mods.source_mod_id,
                  mods.source_file_id, entries.is_enabled AS "is_enabled: bool"
           FROM mod_profile_entries entries
           JOIN mod_profiles profiles ON profiles.id = entries.profile_id
           JOIN mods ON mods.id = entries.mod_id
           WHERE profiles.game_id = ? AND profiles.is_active = 1
           ORDER BY entries.position, mods.id"#,
        game_id
    )
    .fetch_all(&state.pool)
    .await?;
    let modio_game = sqlx::query_scalar!(
        "SELECT modio_game_id FROM mod_game_links WHERE game_id = ?",
        game_id
    )
    .fetch_optional(&state.pool)
    .await?;
    let nexus_domain = sqlx::query_scalar!(
        "SELECT domain FROM nexus_game_links WHERE game_id = ?",
        game_id
    )
    .fetch_optional(&state.pool)
    .await?;
    let mut draft = ModpackDraft {
        mods: Vec::new(),
        left_out: Vec::new(),
        game_folder: game_folder(state, game_id)
            .await?
            .map(|folder| folder.display().to_string()),
    };
    for row in rows {
        let source = match (row.source.as_str(), modio_game, &nexus_domain) {
            ("modio", Some(game), _) => Some((ModSource::Modio, game.to_string())),
            ("nexus", _, Some(domain)) => Some((ModSource::Nexus, domain.clone())),
            _ => None,
        };
        match (source, row.source_mod_id) {
            (Some((source, source_game)), Some(mod_id)) => draft.mods.push(ModpackMod {
                source,
                source_game,
                mod_id,
                file_id: row.source_file_id,
                name: row.name,
                version: row.version,
                is_enabled: row.is_enabled,
            }),
            _ => draft.left_out.push(row.name),
        }
    }
    Ok(draft)
}

/// Reads the picked config files: inside the game folder, text, and small. Blocking.
fn read_config_files(folder: &Path, picked: &[String]) -> CommandResult<Vec<ModpackConfigFile>> {
    if picked.len() > MAX_CONFIG_FILES {
        return Err(CommandError::new(
            ErrorCode::InvalidInput,
            "pick at most 50 config files",
        ));
    }
    let folder = folder.canonicalize()?;
    picked
        .iter()
        .map(|path| {
            let path = Path::new(path).canonicalize()?;
            let relative = path
                .strip_prefix(&folder)
                .map_err(|_| {
                    CommandError::new(
                        ErrorCode::WrongFile,
                        "config files come from the game folder",
                    )
                })?
                .components()
                .map(|component| component.as_os_str().to_string_lossy().into_owned())
                .collect::<Vec<_>>()
                .join("/");
            if !is_valid_config_path(&relative) {
                return Err(CommandError::new(
                    ErrorCode::WrongFile,
                    "this config file's path cannot be shared",
                ));
            }
            if std::fs::metadata(&path)?.len() > MAX_CONFIG_FILE_BYTES as u64 {
                return Err(CommandError::new(
                    ErrorCode::WrongFile,
                    "config files are at most 256 KB",
                ));
            }
            let content = String::from_utf8(std::fs::read(&path)?).map_err(|_| {
                CommandError::new(ErrorCode::WrongFile, "config files must be text")
            })?;
            Ok(ModpackConfigFile {
                path: relative,
                content,
            })
        })
        .collect()
}

pub async fn publish(
    state: &AppState,
    game_id: &str,
    request: PublishModpack,
) -> CommandResult<ModpackSummary> {
    let draft = draft(state, game_id).await?;
    if draft.mods.is_empty() {
        return Err(CommandError::new(
            ErrorCode::InvalidInput,
            "this profile has no mods from mod.io or Nexus Mods to share",
        ));
    }
    let config_files = match (
        request.config_paths.is_empty(),
        game_folder(state, game_id).await?,
    ) {
        (true, _) => Vec::new(),
        (false, Some(folder)) => {
            let picked = request.config_paths.clone();
            tokio::task::spawn_blocking(move || read_config_files(&folder, &picked)).await??
        }
        (false, None) => {
            return Err(CommandError::new(
                ErrorCode::NotInstalled,
                "install the game to share its config files",
            ));
        }
    };
    let (game, game_version) = game_ref(state, game_id).await?;
    let modpack = NewModpack {
        game,
        name: request.name.trim().to_owned(),
        description: request.description.trim().to_owned(),
        game_version,
        mods: draft.mods,
        config_files,
    };
    if !is_valid_modpack(&modpack) {
        return Err(CommandError::new(
            ErrorCode::InvalidInput,
            "the modpack's name, description or files are not valid",
        ));
    }
    crate::depot::client(state)
        .await?
        .publish_modpack(&modpack, request.replaces)
        .await
}

/// The mod already installed from the same source page, and its file.
async fn installed(
    state: &AppState,
    game_id: &str,
    source: &str,
    mod_id: &str,
) -> CommandResult<Option<(i64, Option<String>)>> {
    let row = sqlx::query!(
        r#"SELECT id AS "id!", source_file_id FROM mods WHERE game_id = ? AND source = ? AND source_mod_id = ?"#,
        game_id,
        source,
        mod_id
    )
    .fetch_optional(&state.pool)
    .await?;
    Ok(row.map(|row| (row.id, row.source_file_id)))
}

fn parse_id<T: std::str::FromStr>(value: &str) -> CommandResult<T> {
    value.parse().map_err(|_| {
        CommandError::new(
            ErrorCode::InvalidInput,
            "the modpack names a mod Patina cannot read",
        )
    })
}

enum Outcome {
    Installed(i64),
    ToOpen(String),
}

async fn install_mod(
    state: &AppState,
    game_id: &str,
    entry: &ModpackMod,
    is_premium: bool,
) -> CommandResult<Outcome> {
    let source = match entry.source {
        ModSource::Modio => "modio",
        ModSource::Nexus => "nexus",
    };
    if let Some((mod_id, file_id)) = installed(state, game_id, source, &entry.mod_id).await?
        && (entry.file_id.is_none() || entry.file_id == file_id)
    {
        return Ok(Outcome::Installed(mod_id));
    }
    match entry.source {
        ModSource::Modio => {
            let modio_game: i64 = parse_id(&entry.source_game)?;
            let file_id = entry.file_id.as_deref().map(parse_id).transpose()?;
            let mod_id = crate::modio::install_from(
                state,
                game_id,
                modio_game,
                parse_id(&entry.mod_id)?,
                file_id,
            )
            .await?;
            Ok(Outcome::Installed(mod_id))
        }
        ModSource::Nexus => {
            let page = crate::nexus::file_page(
                &entry.source_game,
                &entry.mod_id,
                entry.file_id.as_deref(),
            );
            let Some(file_id) = entry.file_id.as_deref().filter(|_| is_premium) else {
                return Ok(Outcome::ToOpen(page));
            };
            let link = crate::nexus::ModLink {
                domain: entry.source_game.clone(),
                mod_id: parse_id(&entry.mod_id)?,
                file_id: parse_id(file_id)?,
                key: None,
                expires: None,
            };
            crate::nexus::install_file(state, game_id, &link).await?;
            installed(state, game_id, source, &entry.mod_id)
                .await?
                .map(|(mod_id, _)| Outcome::Installed(mod_id))
                .ok_or_else(|| CommandError::new(ErrorCode::Internal, "the mod was not recorded"))
        }
    }
}

/// Installs a modpack's mods and config files and switches to a new
/// profile with its load order.
pub async fn install(
    state: &AppState,
    game_id: &str,
    modpack_id: i64,
) -> CommandResult<ModpackInstall> {
    let modpack = crate::depot::client(state)
        .await?
        .modpack(modpack_id)
        .await?;
    let is_premium = modpack
        .mods
        .iter()
        .any(|entry| entry.source == ModSource::Nexus)
        && crate::nexus::is_premium(state).await;
    let mut order: Vec<(i64, bool)> = Vec::new();
    let mut report = ModpackInstall {
        profile_name: String::new(),
        installed: 0,
        to_open: Vec::new(),
        failed: Vec::new(),
    };
    for entry in &modpack.mods {
        match install_mod(state, game_id, entry, is_premium).await {
            Ok(Outcome::Installed(mod_id)) => {
                report.installed += 1;
                order.push((mod_id, entry.is_enabled));
            }
            Ok(Outcome::ToOpen(url)) => report.to_open.push(ManualMod {
                name: entry.name.clone(),
                url,
            }),
            Err(error) => report.failed.push(FailedMod {
                name: entry.name.clone(),
                reason: error.detail,
            }),
        }
    }
    let name: String = modpack
        .summary
        .name
        .chars()
        .take(MAX_PROFILE_NAME_CHARACTERS)
        .collect();
    if !modpack.config_files.is_empty() {
        let files = modpack
            .config_files
            .iter()
            .map(|file| (file.path.clone(), file.content.clone()))
            .collect();
        let origin = ModOrigin {
            source: "file",
            source_mod_id: None,
            source_file_id: None,
            name: format!("{name}: config"),
            version: None,
        };
        let mod_id =
            crate::mods::install_content(state, game_id, ModContent::Files(files), None, origin)
                .await?;
        order.push((mod_id, true));
    }
    report.profile_name = crate::mods::create_profile_with(state, game_id, &name, &order).await?;
    Ok(report)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn config_files_must_be_text_inside_the_game_folder() {
        let temp = tempfile::tempdir().unwrap();
        let game = temp.path().join("game");
        std::fs::create_dir_all(game.join("Data")).unwrap();
        std::fs::write(game.join("Data/settings.ini"), "a=1\n").unwrap();
        std::fs::write(game.join("binary.dat"), [0xff, 0xfe, 0x00]).unwrap();
        std::fs::write(temp.path().join("outside.ini"), "x").unwrap();
        let path = |relative: &str| temp.path().join(relative).display().to_string();

        let files = read_config_files(&game, &[path("game/Data/settings.ini")]).unwrap();
        assert_eq!(files[0].path, "Data/settings.ini");
        assert_eq!(files[0].content, "a=1\n");
        assert!(read_config_files(&game, &[path("outside.ini")]).is_err());
        assert!(read_config_files(&game, &[path("game/../outside.ini")]).is_err());
        assert!(read_config_files(&game, &[path("game/binary.dat")]).is_err());
    }
}
