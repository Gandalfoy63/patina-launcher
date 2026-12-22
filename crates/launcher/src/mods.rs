//! Mods of a game (`crates/mods`): installing them from an archive, mod
//! profiles with their load order, and the overlay plan Patina applies when
//! it starts the game. The game folder itself is never changed.

use std::path::{Path, PathBuf};
use std::sync::OnceLock;
use std::time::Duration;

use futures_util::StreamExt;
use md5::{Digest, Md5};
use tokio::io::AsyncWriteExt;

use patina_core::game::Store;
use patina_core::platform::Platform;
use patina_mods::plan::Plan;
use serde::Serialize;
use ts_rs::TS;

use crate::db::now_seconds;
use crate::error::{CommandError, CommandResult, ErrorCode};
use crate::state::AppState;

const MODS_DIR: &str = "mods";
const STAGED_DIR: &str = "staged";
const WRITES_DIR: &str = "writes";
const WORK_DIR: &str = "work";
const PLAN_FILE: &str = "plan.json";
const MAX_PROFILE_NAME_LENGTH: usize = 60;
const MAX_MOD_NAME_LENGTH: usize = 200;
const DOWNLOADS_DIR: &str = "mod-downloads";
/// Mod archives can be large; the shared client's short timeout is for API calls.
const DOWNLOAD_TIMEOUT: Duration = Duration::from_secs(60 * 60);
const MAX_DOWNLOAD_BYTES: u64 = 32 * 1024 * 1024 * 1024;
const ARCHIVE_EXTENSIONS: [&str; 2] = ["zip", "7z"];

/// Whether mods can apply to a game on this device, and if not, why.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, TS)]
#[serde(rename_all = "snake_case")]
#[ts(export)]
pub enum ModSupport {
    Ready,
    /// No installed copy with a game folder.
    NotInstalled,
    /// Emulated games get their mods through the emulator.
    Emulated,
    /// Another store's app starts the game, so Patina cannot apply mods.
    StoreClient,
    /// Changing the files of a game with anti-cheat can get an account banned.
    AntiCheat,
    /// This system cannot show mods to a game (no overlay support).
    Unsupported,
}

#[derive(Debug, Clone, Serialize, TS)]
#[ts(export)]
pub struct ModProfile {
    #[ts(type = "number")]
    pub id: i64,
    pub name: String,
    pub is_active: bool,
}

/// A mod as the active profile uses it.
#[derive(Debug, Clone, Serialize, TS)]
#[ts(export)]
pub struct InstalledMod {
    #[ts(type = "number")]
    pub id: i64,
    pub name: String,
    pub version: Option<String>,
    #[ts(type = "\"file\" | \"modio\" | \"nexus\"")]
    pub source: String,
    #[ts(type = "number")]
    pub size_bytes: i64,
    pub file_count: usize,
    pub is_enabled: bool,
    /// Holds Switch cheats: off by default, never used in netplay.
    pub is_cheat: bool,
}

/// A file several enabled mods provide; the winner's copy is used.
#[derive(Debug, Clone, Serialize, TS)]
#[ts(export)]
pub struct ModConflict {
    pub path: String,
    #[ts(type = "number")]
    pub winner: i64,
    #[ts(type = "number[]")]
    pub hidden: Vec<i64>,
}

#[derive(Debug, Clone, Serialize, TS)]
#[ts(export)]
pub struct GameMods {
    pub support: ModSupport,
    pub profiles: Vec<ModProfile>,
    /// The active profile's mods, in load order: later ones win.
    pub mods: Vec<InstalledMod>,
    pub conflicts: Vec<ModConflict>,
    /// Mods go through the emulator's mod folder.
    pub is_emulated: bool,
    /// For Steam games: the launch option that applies the mods when Steam
    /// starts the game.
    pub steam_launch_option: Option<String>,
}

struct GameFolder {
    path: PathBuf,
    store: String,
    launch_kind: String,
    /// A Switch title id or a disc serial, for emulated games.
    serial: Option<String>,
}

impl GameFolder {
    fn is_emulated(&self) -> bool {
        self.launch_kind == "rom"
    }
}

/// Where an emulator loads a game's mods from, below its data folder.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum EmulatorLayout {
    /// Eden and Citron: `load/<TITLE ID>/<mod>/`.
    SwitchLoad,
    /// Ryubing: `mods/contents/<title id>/<mod>/`, cheats on through
    /// `cheats/enabled.txt` there.
    SwitchContents,
    /// PCSX2: `textures/<serial>/replacements/`.
    Pcsx2Textures,
}

fn emulator_layout(emulator_id: &str) -> Option<EmulatorLayout> {
    match emulator_id {
        "eden" | "citron" => Some(EmulatorLayout::SwitchLoad),
        "ryubing" => Some(EmulatorLayout::SwitchContents),
        "pcsx2" => Some(EmulatorLayout::Pcsx2Textures),
        _ => None,
    }
}

/// The single mod folder Patina fills, as the emulator lists it.
const EMULATOR_MOD_FOLDER: &str = "Patina";

/// A Switch title id: 16 hex digits.
fn is_title_id(serial: &str) -> bool {
    serial.len() == 16
        && serial
            .chars()
            .all(|character| character.is_ascii_hexdigit())
}

/// A disc serial such as SLUS-20312, safe as a folder name.
fn is_disc_serial(serial: &str) -> bool {
    !serial.is_empty()
        && serial.len() <= 16
        && serial
            .chars()
            .all(|character| character.is_ascii_alphanumeric() || character == '-')
}

fn game_dir(state: &AppState, game_id: &str) -> PathBuf {
    state.paths.data_dir.join(MODS_DIR).join(game_id)
}

fn staged_dir(state: &AppState, game_id: &str) -> PathBuf {
    game_dir(state, game_id).join(STAGED_DIR)
}

pub fn plan_path(state: &AppState, game_id: &str) -> PathBuf {
    game_dir(state, game_id).join(PLAN_FILE)
}

/// The installed copy mods apply to: the first one with a folder.
async fn game_folder(state: &AppState, game_id: &str) -> CommandResult<Option<GameFolder>> {
    let rows = sqlx::query!(
        r#"SELECT store, install_path AS "install_path!", launch_kind, serial FROM game_sources
           WHERE game_id = ? AND is_installed = 1 AND install_path IS NOT NULL
           ORDER BY store"#,
        game_id
    )
    .fetch_all(&state.pool)
    .await?;
    Ok(rows
        .into_iter()
        .map(|row| GameFolder {
            path: PathBuf::from(row.install_path),
            store: row.store,
            launch_kind: row.launch_kind.unwrap_or_default(),
            serial: row.serial,
        })
        .find(|folder| folder.path.is_dir()))
}

/// Whether the overlay works here, checked once per run. Blocking.
fn is_overlay_supported(data_dir: &Path) -> bool {
    static SUPPORTED: OnceLock<bool> = OnceLock::new();
    *SUPPORTED.get_or_init(|| overlay_probe(&data_dir.join(MODS_DIR)))
}

#[cfg(target_os = "linux")]
fn overlay_probe(scratch: &Path) -> bool {
    if std::fs::create_dir_all(scratch).is_err() {
        return false;
    }
    let is_supported = patina_mods::linux::is_supported(scratch);
    if !is_supported {
        tracing::warn!(
            "this system does not let Patina show mods to games (user namespaces or overlays are off)"
        );
    }
    is_supported
}

/// Where usvfs ships on Windows: `usvfs/` next to Patina, where the
/// installer puts resources. `patina --with-mods` finds it there too.
#[cfg(windows)]
pub fn usvfs_dir() -> std::io::Result<PathBuf> {
    let executable = std::env::current_exe()?;
    let folder = executable
        .parent()
        .ok_or_else(|| std::io::Error::other("Patina's own folder is unknown"))?;
    Ok(folder.join(USVFS_DIR))
}

#[cfg(windows)]
const USVFS_DIR: &str = "usvfs";

#[cfg(windows)]
fn overlay_probe(_scratch: &Path) -> bool {
    let is_supported = usvfs_dir().is_ok_and(|folder| patina_mods::windows::is_supported(&folder));
    if !is_supported {
        tracing::warn!("usvfs is not next to Patina, so mods cannot be shown to games");
    }
    is_supported
}

#[cfg(not(any(target_os = "linux", windows)))]
fn overlay_probe(_scratch: &Path) -> bool {
    false
}

/// On Windows, the game starts through `patina --with-mods`, which holds
/// usvfs's virtual folder until the game and its helpers end. The plan
/// file is rewritten first so it matches the profile.
#[cfg(windows)]
pub(crate) async fn through_usvfs(
    state: &AppState,
    game_id: &str,
    command: std::process::Command,
) -> CommandResult<std::process::Command> {
    write_plan(state, game_id).await?;
    let mut wrapped = std::process::Command::new(crate::session::patina_executable()?);
    wrapped
        .arg(patina_mods::WITH_MODS_FLAG)
        .arg(plan_path(state, game_id))
        .arg("--")
        .arg(command.get_program())
        .args(command.get_args());
    for (name, value) in command.get_envs() {
        match value {
            Some(value) => wrapped.env(name, value),
            None => wrapped.env_remove(name),
        };
    }
    if let Some(folder) = command.get_current_dir() {
        wrapped.current_dir(folder);
    }
    Ok(wrapped)
}

async fn support_for(
    state: &AppState,
    game_id: &str,
    folder: Option<&GameFolder>,
) -> CommandResult<ModSupport> {
    let Some(folder) = folder else {
        return Ok(ModSupport::NotInstalled);
    };
    if folder.is_emulated() {
        return emulated_support(state, game_id, folder).await;
    }
    let is_steam = folder.store == Store::Steam.id();
    if folder.launch_kind == "uri" && !is_steam {
        return Ok(ModSupport::StoreClient);
    }
    if crate::overlay::anti_cheat_for(state, game_id)
        .await?
        .is_some()
    {
        return Ok(ModSupport::AntiCheat);
    }
    let data_dir = state.paths.data_dir.clone();
    let checked = tokio::task::spawn_blocking(move || is_overlay_supported(&data_dir)).await?;
    Ok(if checked {
        ModSupport::Ready
    } else {
        ModSupport::Unsupported
    })
}

/// Emulated Switch games with a title id and PS2 games with a serial get
/// mods through their emulator's mod folder.
async fn emulated_support(
    state: &AppState,
    game_id: &str,
    folder: &GameFolder,
) -> CommandResult<ModSupport> {
    let platform = crate::launch::game_platform(state, game_id).await?;
    let serial = folder.serial.as_deref().unwrap_or_default();
    let is_supported = match platform {
        Platform::Switch => is_title_id(serial),
        Platform::Ps2 => is_disc_serial(serial),
        _ => false,
    };
    Ok(if is_supported {
        ModSupport::Ready
    } else {
        ModSupport::Emulated
    })
}

async fn ensure_ready(state: &AppState, game_id: &str) -> CommandResult<GameFolder> {
    let folder = game_folder(state, game_id).await?;
    let support = support_for(state, game_id, folder.as_ref()).await?;
    match (support, folder) {
        (ModSupport::Ready, Some(folder)) => Ok(folder),
        _ => Err(CommandError::new(
            ErrorCode::InvalidInput,
            "mods cannot apply to this game here",
        )),
    }
}

/// The active profile, created (empty, named in the person's language)
/// when the game has none yet.
async fn active_profile(state: &AppState, game_id: &str) -> CommandResult<i64> {
    let active = sqlx::query_scalar!(
        "SELECT id FROM mod_profiles WHERE game_id = ? AND is_active = 1",
        game_id
    )
    .fetch_optional(&state.pool)
    .await?;
    if let Some(id) = active {
        return Ok(id);
    }
    let settings = crate::db::load_settings(&state.pool).await?;
    let name = crate::i18n::translate(settings.resolved_language(), "mods-default-profile");
    let now = now_seconds();
    let id = sqlx::query_scalar!(
        "INSERT INTO mod_profiles (game_id, name, is_active, created_at) VALUES (?, ?, 1, ?)
         ON CONFLICT (game_id, name) DO UPDATE SET is_active = 1
         RETURNING id",
        game_id,
        name,
        now
    )
    .fetch_one(&state.pool)
    .await?;
    Ok(id)
}

struct EntryRow {
    id: i64,
    name: String,
    version: Option<String>,
    source: String,
    files: String,
    size_bytes: i64,
    is_enabled: bool,
}

async fn profile_entries(state: &AppState, profile_id: i64) -> CommandResult<Vec<EntryRow>> {
    Ok(sqlx::query_as!(
        EntryRow,
        r#"SELECT mods.id, mods.name, mods.version, mods.source, mods.files, mods.size_bytes,
                  entries.is_enabled AS "is_enabled: bool"
           FROM mod_profile_entries entries JOIN mods ON mods.id = entries.mod_id
           WHERE entries.profile_id = ?
           ORDER BY entries.position, mods.id"#,
        profile_id
    )
    .fetch_all(&state.pool)
    .await?)
}

fn files_of(row: &EntryRow) -> Vec<String> {
    serde_json::from_str(&row.files).unwrap_or_default()
}

/// The steam launch option that starts the game through Patina's overlay.
fn steam_launch_option(state: &AppState, game_id: &str) -> CommandResult<String> {
    let executable = crate::session::patina_executable()?;
    Ok(format!(
        "\"{}\" {} \"{}\" -- %command%",
        executable.display(),
        patina_mods::WITH_MODS_FLAG,
        plan_path(state, game_id).display()
    ))
}

pub async fn list(state: &AppState, game_id: &str) -> CommandResult<GameMods> {
    let folder = game_folder(state, game_id).await?;
    let support = support_for(state, game_id, folder.as_ref()).await?;
    let active_id = active_profile(state, game_id).await?;
    let profiles = sqlx::query!(
        r#"SELECT id AS "id!", name, is_active AS "is_active: bool" FROM mod_profiles
           WHERE game_id = ? ORDER BY created_at, id"#,
        game_id
    )
    .fetch_all(&state.pool)
    .await?
    .into_iter()
    .map(|row| ModProfile {
        id: row.id,
        name: row.name,
        is_active: row.is_active,
    })
    .collect();
    let entries = profile_entries(state, active_id).await?;
    let enabled: Vec<(i64, Vec<String>)> = entries
        .iter()
        .filter(|entry| entry.is_enabled)
        .map(|entry| (entry.id, files_of(entry)))
        .collect();
    let conflicts = patina_mods::conflicts::find(&enabled)
        .into_iter()
        .map(|conflict| ModConflict {
            path: conflict.path,
            winner: conflict.winner,
            hidden: conflict.hidden,
        })
        .collect();
    let mods = entries
        .iter()
        .map(|entry| InstalledMod {
            id: entry.id,
            name: entry.name.clone(),
            version: entry.version.clone(),
            source: entry.source.clone(),
            size_bytes: entry.size_bytes,
            file_count: files_of(entry).len(),
            is_enabled: entry.is_enabled,
            is_cheat: files_of(entry)
                .iter()
                .any(|file| patina_mods::cheats::is_cheat(file)),
        })
        .collect();
    let is_steam = folder
        .as_ref()
        .is_some_and(|folder| folder.store == Store::Steam.id());
    let steam_launch_option = if is_steam && support == ModSupport::Ready {
        Some(steam_launch_option(state, game_id)?)
    } else {
        None
    };
    Ok(GameMods {
        support,
        profiles,
        mods,
        conflicts,
        is_emulated: folder.as_ref().is_some_and(GameFolder::is_emulated),
        steam_launch_option,
    })
}

/// The overlay for the active profile, or `None` when no mod is enabled.
pub async fn current_plan(state: &AppState, game_id: &str) -> CommandResult<Option<Plan>> {
    let Some(folder) = game_folder(state, game_id)
        .await?
        .filter(|folder| !folder.is_emulated())
    else {
        return Ok(None);
    };
    let Some(profile_id) = sqlx::query_scalar!(
        "SELECT id FROM mod_profiles WHERE game_id = ? AND is_active = 1",
        game_id
    )
    .fetch_optional(&state.pool)
    .await?
    else {
        return Ok(None);
    };
    let layers: Vec<String> = profile_entries(state, profile_id)
        .await?
        .into_iter()
        .filter(|entry| entry.is_enabled)
        .map(|entry| entry.id.to_string())
        .collect();
    if layers.is_empty() {
        return Ok(None);
    }
    let root = game_dir(state, game_id);
    let profile = profile_id.to_string();
    Ok(Some(Plan::new(
        folder.path,
        root.join(STAGED_DIR),
        &layers,
        root.join(WRITES_DIR).join(&profile),
        root.join(WORK_DIR).join(&profile),
    )))
}

/// The overlay to apply when Patina starts the game, checked against
/// anti-cheat again: a game update may have added it.
pub async fn plan_for_launch(state: &AppState, game_id: &str) -> CommandResult<Option<Plan>> {
    let Some(plan) = current_plan(state, game_id).await? else {
        return Ok(None);
    };
    if let Some(anti_cheat) = crate::overlay::anti_cheat_for(state, game_id).await? {
        tracing::warn!(?anti_cheat, "mods left off: the game now has anti-cheat");
        return Ok(None);
    }
    Ok(Some(plan))
}

/// Rewrites the plan file the Steam launch option reads; removes it when
/// no mod is enabled, so the game starts as is.
async fn write_plan(state: &AppState, game_id: &str) -> CommandResult<()> {
    let path = plan_path(state, game_id);
    let plan = current_plan(state, game_id).await?;
    tokio::task::spawn_blocking(move || -> std::io::Result<()> {
        let Some(plan) = plan else {
            return match std::fs::remove_file(&path) {
                Err(error) if error.kind() != std::io::ErrorKind::NotFound => Err(error),
                _ => Ok(()),
            };
        };
        if let Some(parent) = path.parent() {
            std::fs::create_dir_all(parent)?;
        }
        let partial = path.with_extension("json.partial");
        let text = serde_json::to_vec_pretty(&plan).map_err(std::io::Error::other)?;
        std::fs::write(&partial, text)?;
        std::fs::rename(&partial, &path)
    })
    .await??;
    Ok(())
}

fn ensure_not_running(state: &AppState, game_id: &str) -> CommandResult<()> {
    if state.is_running(game_id) {
        return Err(CommandError::new(
            ErrorCode::AlreadyRunning,
            "close the game before changing its mods",
        ));
    }
    Ok(())
}

fn mod_name(archive: &Path) -> String {
    let stem = archive
        .file_stem()
        .map(|stem| stem.to_string_lossy().trim().to_owned())
        .unwrap_or_default();
    stem.chars().take(MAX_MOD_NAME_LENGTH).collect()
}

/// Where an installed mod came from.
pub(crate) struct ModOrigin {
    pub source: &'static str,
    pub source_mod_id: Option<String>,
    pub source_file_id: Option<String>,
    pub name: String,
    pub version: Option<String>,
}

/// Unpacks a mod archive the person picked and adds it at the end of every
/// profile, enabled in the active one.
pub async fn install_file(
    state: &AppState,
    game_id: &str,
    archive: &Path,
    subfolder: Option<&str>,
) -> CommandResult<i64> {
    let origin = ModOrigin {
        source: "file",
        source_mod_id: None,
        source_file_id: None,
        name: mod_name(archive),
        version: None,
    };
    install_archive(state, game_id, archive, subfolder, origin).await
}

/// The mod already installed from the same source page, for updates.
async fn installed_from(
    state: &AppState,
    game_id: &str,
    origin: &ModOrigin,
) -> CommandResult<Option<(i64, Option<String>)>> {
    let Some(source_mod_id) = origin.source_mod_id.as_deref() else {
        return Ok(None);
    };
    let row = sqlx::query!(
        r#"SELECT id AS "id!", subfolder FROM mods
           WHERE game_id = ? AND source = ? AND source_mod_id = ?"#,
        game_id,
        origin.source,
        source_mod_id
    )
    .fetch_optional(&state.pool)
    .await?;
    Ok(row.map(|row| (row.id, row.subfolder)))
}

/// What a new mod is made of.
pub(crate) enum ModContent {
    Archive(PathBuf),
    /// Text files by relative path, such as a modpack's config files.
    Files(Vec<(String, String)>),
}

/// Unpacks `archive` as a new mod, or over the mod installed from the same
/// source page, which keeps its place and state in every profile.
pub(crate) async fn install_archive(
    state: &AppState,
    game_id: &str,
    archive: &Path,
    subfolder: Option<&str>,
    origin: ModOrigin,
) -> CommandResult<i64> {
    if !archive.is_file() {
        return Err(CommandError::new(
            ErrorCode::WrongFile,
            "pick a .zip or .7z file",
        ));
    }
    install_content(
        state,
        game_id,
        ModContent::Archive(archive.to_path_buf()),
        subfolder,
        origin,
    )
    .await
}

pub(crate) async fn install_content(
    state: &AppState,
    game_id: &str,
    content: ModContent,
    subfolder: Option<&str>,
    origin: ModOrigin,
) -> CommandResult<i64> {
    ensure_ready(state, game_id).await?;
    ensure_not_running(state, game_id)?;
    let existing = installed_from(state, game_id, &origin).await?;
    let subfolder = subfolder
        .map(str::trim)
        .filter(|subfolder| !subfolder.is_empty())
        .map(str::to_owned)
        .or_else(|| {
            existing
                .as_ref()
                .and_then(|(_, subfolder)| subfolder.clone())
        });
    let active_id = active_profile(state, game_id).await?;
    let now = now_seconds();
    let mod_id = match &existing {
        Some((id, _)) => *id,
        None => {
            sqlx::query_scalar!(
                "INSERT INTO mods (game_id, name, source, source_mod_id, subfolder, installed_at)
                 VALUES (?, ?, ?, ?, ?, ?) RETURNING id AS \"id!\"",
                game_id,
                origin.name,
                origin.source,
                origin.source_mod_id,
                subfolder,
                now
            )
            .fetch_one(&state.pool)
            .await?
        }
    };

    let staging_root = staged_dir(state, game_id);
    let staged_subfolder = subfolder.clone();
    let staged = tokio::task::spawn_blocking(move || {
        std::fs::create_dir_all(&staging_root)?;
        let name = mod_id.to_string();
        match content {
            ModContent::Archive(archive) => patina_mods::staging::stage(
                &archive,
                &staging_root,
                &name,
                staged_subfolder.as_deref().map(Path::new),
            ),
            ModContent::Files(files) => {
                patina_mods::staging::stage_files(&staging_root, &name, &files)
            }
        }
        .map_err(std::io::Error::other)
    })
    .await?;
    let staged = match staged {
        Ok(staged) => staged,
        Err(error) => {
            if existing.is_none() {
                sqlx::query!("DELETE FROM mods WHERE id = ?", mod_id)
                    .execute(&state.pool)
                    .await?;
            }
            return Err(CommandError::new(ErrorCode::WrongFile, error.to_string()));
        }
    };

    // Cheats are off until the person turns them on.
    let is_cheat = staged
        .files
        .iter()
        .any(|file| patina_mods::cheats::is_cheat(file));
    let files = serde_json::to_string(&staged.files)
        .map_err(|error| CommandError::new(ErrorCode::Internal, error.to_string()))?;
    let size_bytes = i64::try_from(staged.size_bytes).unwrap_or(i64::MAX);
    let mut transaction = state.pool.begin().await?;
    sqlx::query!(
        "UPDATE mods SET name = ?, version = ?, source_file_id = ?, files = ?, size_bytes = ?,
                installed_at = ?
         WHERE id = ?",
        origin.name,
        origin.version,
        origin.source_file_id,
        files,
        size_bytes,
        now,
        mod_id
    )
    .execute(&mut *transaction)
    .await?;
    if existing.is_none() {
        sqlx::query!(
            "INSERT INTO mod_profile_entries (profile_id, mod_id, position, is_enabled)
             SELECT profiles.id, ?,
                    COALESCE((SELECT MAX(position) + 1 FROM mod_profile_entries WHERE profile_id = profiles.id), 0),
                    profiles.id = ? AND ? = 0
             FROM mod_profiles profiles WHERE profiles.game_id = ?",
            mod_id,
            active_id,
            is_cheat,
            game_id
        )
        .execute(&mut *transaction)
        .await?;
    }
    transaction.commit().await?;
    write_plan(state, game_id).await?;
    Ok(mod_id)
}

/// What a downloaded mod archive must match, as its source lists it.
pub(crate) struct ExpectedFile<'a> {
    pub size: Option<u64>,
    pub md5: Option<&'a str>,
}

/// The archive extensions Patina unpacks, from a file name.
pub(crate) fn archive_extension(filename: &str) -> Option<&'static str> {
    let extension = Path::new(filename)
        .extension()?
        .to_string_lossy()
        .to_ascii_lowercase();
    ARCHIVE_EXTENSIONS
        .into_iter()
        .find(|candidate| *candidate == extension)
}

fn mismatch(detail: &str) -> CommandError {
    CommandError::new(ErrorCode::ChecksumMismatch, detail)
}

/// Streams a mod archive to `destination`, checking it against `expected`.
async fn download_archive(
    state: &AppState,
    url: &str,
    destination: &Path,
    expected: &ExpectedFile<'_>,
) -> CommandResult<()> {
    let max_bytes = expected.size.unwrap_or(MAX_DOWNLOAD_BYTES);
    if max_bytes > MAX_DOWNLOAD_BYTES {
        return Err(CommandError::new(
            ErrorCode::Network,
            "the mod is larger than allowed",
        ));
    }
    if let Some(parent) = destination.parent() {
        tokio::fs::create_dir_all(parent).await?;
    }
    let response = state
        .http
        .get(url)
        .timeout(DOWNLOAD_TIMEOUT)
        .send()
        .await
        .map_err(|error| error.without_url())?
        .error_for_status()
        .map_err(|error| error.without_url())?;
    let mut output = tokio::fs::File::create(destination).await?;
    let mut hasher = Md5::new();
    let mut received: u64 = 0;
    let mut stream = response.bytes_stream();
    while let Some(chunk) = stream.next().await {
        let chunk = chunk.map_err(|error| error.without_url())?;
        received += chunk.len() as u64;
        if received > max_bytes {
            return Err(mismatch("the mod file is larger than its source lists"));
        }
        hasher.update(&chunk);
        output.write_all(&chunk).await?;
    }
    output.flush().await?;
    if expected.size.is_some_and(|size| size != received) {
        return Err(mismatch("the mod file is not the size its source lists"));
    }
    let hash: String = hasher
        .finalize()
        .iter()
        .map(|byte| format!("{byte:02x}"))
        .collect();
    if expected
        .md5
        .is_some_and(|md5| !hash.eq_ignore_ascii_case(md5))
    {
        return Err(mismatch(
            "the mod file does not match its source's checksum",
        ));
    }
    Ok(())
}

/// Downloads a mod archive, installs it, and removes the download.
pub(crate) async fn install_download(
    state: &AppState,
    game_id: &str,
    url: &str,
    file_name: &str,
    expected: &ExpectedFile<'_>,
    origin: ModOrigin,
) -> CommandResult<i64> {
    ensure_ready(state, game_id).await?;
    let destination = state.paths.data_dir.join(DOWNLOADS_DIR).join(file_name);
    let installed = match download_archive(state, url, &destination, expected).await {
        Ok(()) => install_archive(state, game_id, &destination, None, origin).await,
        Err(error) => Err(error),
    };
    if let Err(error) = tokio::fs::remove_file(&destination).await
        && error.kind() != std::io::ErrorKind::NotFound
    {
        tracing::warn!(%error, "could not remove a downloaded mod archive");
    }
    installed
}

pub async fn set_enabled(
    state: &AppState,
    game_id: &str,
    mod_id: i64,
    is_enabled: bool,
) -> CommandResult<()> {
    ensure_not_running(state, game_id)?;
    let profile_id = active_profile(state, game_id).await?;
    let changed = sqlx::query!(
        "UPDATE mod_profile_entries SET is_enabled = ? WHERE profile_id = ? AND mod_id = ?",
        is_enabled,
        profile_id,
        mod_id
    )
    .execute(&state.pool)
    .await?
    .rows_affected();
    if changed == 0 {
        return Err(CommandError::not_found("mod"));
    }
    write_plan(state, game_id).await
}

/// Sets the active profile's load order; `mod_ids` lists every one of its
/// mods, lowest priority first.
pub async fn set_order(state: &AppState, game_id: &str, mod_ids: &[i64]) -> CommandResult<()> {
    ensure_not_running(state, game_id)?;
    let profile_id = active_profile(state, game_id).await?;
    let mut current: Vec<i64> = profile_entries(state, profile_id)
        .await?
        .into_iter()
        .map(|entry| entry.id)
        .collect();
    let mut requested = mod_ids.to_vec();
    current.sort_unstable();
    requested.sort_unstable();
    if current != requested {
        return Err(CommandError::new(
            ErrorCode::InvalidInput,
            "the load order must list every mod of the profile once",
        ));
    }
    let mut transaction = state.pool.begin().await?;
    for (position, mod_id) in mod_ids.iter().enumerate() {
        let position = i64::try_from(position).unwrap_or(i64::MAX);
        sqlx::query!(
            "UPDATE mod_profile_entries SET position = ? WHERE profile_id = ? AND mod_id = ?",
            position,
            profile_id,
            mod_id
        )
        .execute(&mut *transaction)
        .await?;
    }
    transaction.commit().await?;
    write_plan(state, game_id).await
}

pub async fn remove(state: &AppState, game_id: &str, mod_id: i64) -> CommandResult<()> {
    ensure_not_running(state, game_id)?;
    let removed = sqlx::query!(
        "DELETE FROM mods WHERE id = ? AND game_id = ?",
        mod_id,
        game_id
    )
    .execute(&state.pool)
    .await?
    .rows_affected();
    if removed == 0 {
        return Err(CommandError::not_found("mod"));
    }
    write_plan(state, game_id).await?;
    let folder = staged_dir(state, game_id).join(mod_id.to_string());
    tokio::task::spawn_blocking(move || match std::fs::remove_dir_all(&folder) {
        Err(error) if error.kind() != std::io::ErrorKind::NotFound => Err(error),
        _ => Ok(()),
    })
    .await??;
    Ok(())
}

fn checked_profile_name(name: &str) -> CommandResult<String> {
    let name = name.trim();
    if name.is_empty() || name.chars().count() > MAX_PROFILE_NAME_LENGTH {
        return Err(CommandError::new(
            ErrorCode::InvalidInput,
            "a profile name has 1 to 60 characters",
        ));
    }
    Ok(name.to_owned())
}

/// Adds a profile with the active profile's mods and order, and switches
/// to it.
pub async fn create_profile(state: &AppState, game_id: &str, name: &str) -> CommandResult<i64> {
    ensure_not_running(state, game_id)?;
    let name = checked_profile_name(name)?;
    let source_id = active_profile(state, game_id).await?;
    let now = now_seconds();
    let mut transaction = state.pool.begin().await?;
    sqlx::query!(
        "UPDATE mod_profiles SET is_active = 0 WHERE game_id = ?",
        game_id
    )
    .execute(&mut *transaction)
    .await?;
    let profile_id = sqlx::query_scalar!(
        "INSERT INTO mod_profiles (game_id, name, is_active, created_at) VALUES (?, ?, 1, ?)
         RETURNING id AS \"id!\"",
        game_id,
        name,
        now
    )
    .fetch_one(&mut *transaction)
    .await
    .map_err(|error| match error {
        sqlx::Error::Database(database) if database.is_unique_violation() => {
            CommandError::new(ErrorCode::InvalidInput, "a profile already has this name")
        }
        other => other.into(),
    })?;
    sqlx::query!(
        "INSERT INTO mod_profile_entries (profile_id, mod_id, position, is_enabled)
         SELECT ?, mod_id, position, is_enabled FROM mod_profile_entries WHERE profile_id = ?",
        profile_id,
        source_id
    )
    .execute(&mut *transaction)
    .await?;
    transaction.commit().await?;
    write_plan(state, game_id).await?;
    Ok(profile_id)
}

/// Adds an active profile with `order` (mod id and whether it is on,
/// lowest priority first); the game's other mods follow, off. The name
/// gets a number when another profile has it.
pub(crate) async fn create_profile_with(
    state: &AppState,
    game_id: &str,
    name: &str,
    order: &[(i64, bool)],
) -> CommandResult<String> {
    ensure_not_running(state, game_id)?;
    let base = checked_profile_name(name)?;
    let taken: Vec<String> =
        sqlx::query_scalar!("SELECT name FROM mod_profiles WHERE game_id = ?", game_id)
            .fetch_all(&state.pool)
            .await?;
    let name = (1..)
        .map(|number| {
            if number == 1 {
                base.clone()
            } else {
                format!("{base} ({number})")
            }
        })
        .find(|candidate| !taken.contains(candidate))
        .unwrap_or(base);
    let all_mods: Vec<i64> = sqlx::query_scalar!(
        r#"SELECT id AS "id!" FROM mods WHERE game_id = ? ORDER BY id"#,
        game_id
    )
    .fetch_all(&state.pool)
    .await?;
    let now = now_seconds();
    let mut transaction = state.pool.begin().await?;
    sqlx::query!(
        "UPDATE mod_profiles SET is_active = 0 WHERE game_id = ?",
        game_id
    )
    .execute(&mut *transaction)
    .await?;
    let profile_id = sqlx::query_scalar!(
        "INSERT INTO mod_profiles (game_id, name, is_active, created_at) VALUES (?, ?, 1, ?)
         RETURNING id AS \"id!\"",
        game_id,
        name,
        now
    )
    .fetch_one(&mut *transaction)
    .await?;
    let rest = all_mods
        .iter()
        .filter(|mod_id| !order.iter().any(|(ordered, _)| ordered == *mod_id))
        .map(|mod_id| (*mod_id, false));
    for (position, (mod_id, is_enabled)) in order.iter().copied().chain(rest).enumerate() {
        let position = i64::try_from(position).unwrap_or(i64::MAX);
        sqlx::query!(
            "INSERT OR IGNORE INTO mod_profile_entries (profile_id, mod_id, position, is_enabled)
             VALUES (?, ?, ?, ?)",
            profile_id,
            mod_id,
            position,
            is_enabled
        )
        .execute(&mut *transaction)
        .await?;
    }
    transaction.commit().await?;
    write_plan(state, game_id).await?;
    Ok(name)
}

pub async fn rename_profile(
    state: &AppState,
    game_id: &str,
    profile_id: i64,
    name: &str,
) -> CommandResult<()> {
    let name = checked_profile_name(name)?;
    let renamed = sqlx::query!(
        "UPDATE mod_profiles SET name = ? WHERE id = ? AND game_id = ?",
        name,
        profile_id,
        game_id
    )
    .execute(&state.pool)
    .await
    .map_err(|error| match error {
        sqlx::Error::Database(database) if database.is_unique_violation() => {
            CommandError::new(ErrorCode::InvalidInput, "a profile already has this name")
        }
        other => other.into(),
    })?
    .rows_affected();
    if renamed == 0 {
        return Err(CommandError::not_found("mod profile"));
    }
    Ok(())
}

pub async fn activate_profile(
    state: &AppState,
    game_id: &str,
    profile_id: i64,
) -> CommandResult<()> {
    ensure_not_running(state, game_id)?;
    let mut transaction = state.pool.begin().await?;
    sqlx::query!(
        "UPDATE mod_profiles SET is_active = 0 WHERE game_id = ?",
        game_id
    )
    .execute(&mut *transaction)
    .await?;
    let activated = sqlx::query!(
        "UPDATE mod_profiles SET is_active = 1 WHERE id = ? AND game_id = ?",
        profile_id,
        game_id
    )
    .execute(&mut *transaction)
    .await?
    .rows_affected();
    if activated == 0 {
        return Err(CommandError::not_found("mod profile"));
    }
    transaction.commit().await?;
    write_plan(state, game_id).await
}

/// Removes a profile and the files the game wrote under it. The last
/// profile stays.
pub async fn delete_profile(state: &AppState, game_id: &str, profile_id: i64) -> CommandResult<()> {
    ensure_not_running(state, game_id)?;
    let count = sqlx::query_scalar!(
        "SELECT COUNT(*) FROM mod_profiles WHERE game_id = ?",
        game_id
    )
    .fetch_one(&state.pool)
    .await?;
    if count <= 1 {
        return Err(CommandError::new(
            ErrorCode::InvalidInput,
            "a game keeps at least one mod profile",
        ));
    }
    let mut transaction = state.pool.begin().await?;
    let was_active = sqlx::query_scalar!(
        r#"DELETE FROM mod_profiles WHERE id = ? AND game_id = ? RETURNING is_active AS "is_active: bool""#,
        profile_id,
        game_id
    )
    .fetch_optional(&mut *transaction)
    .await?
    .ok_or_else(|| CommandError::not_found("mod profile"))?;
    if was_active {
        sqlx::query!(
            "UPDATE mod_profiles SET is_active = 1
             WHERE id = (SELECT id FROM mod_profiles WHERE game_id = ? ORDER BY created_at, id LIMIT 1)",
            game_id
        )
        .execute(&mut *transaction)
        .await?;
    }
    transaction.commit().await?;
    write_plan(state, game_id).await?;
    let root = game_dir(state, game_id);
    let profile = profile_id.to_string();
    tokio::task::spawn_blocking(move || -> std::io::Result<()> {
        for folder in [
            root.join(WRITES_DIR).join(&profile),
            root.join(WORK_DIR).join(&profile),
        ] {
            match std::fs::remove_dir_all(&folder) {
                Err(error) if error.kind() != std::io::ErrorKind::NotFound => return Err(error),
                _ => {}
            }
        }
        Ok(())
    })
    .await??;
    Ok(())
}

/// Files of the active profile's enabled mods, lowest priority first.
async fn enabled_layers(
    state: &AppState,
    game_id: &str,
) -> CommandResult<Vec<patina_mods::deploy::Layer>> {
    let Some(profile_id) = sqlx::query_scalar!(
        "SELECT id FROM mod_profiles WHERE game_id = ? AND is_active = 1",
        game_id
    )
    .fetch_optional(&state.pool)
    .await?
    else {
        return Ok(Vec::new());
    };
    let staged = staged_dir(state, game_id);
    Ok(profile_entries(state, profile_id)
        .await?
        .into_iter()
        .filter(|entry| entry.is_enabled)
        .map(|entry| patina_mods::deploy::Layer {
            folder: staged.join(entry.id.to_string()),
            files: files_of(&entry),
        })
        .collect())
}

/// Where `layout` loads mods for `serial` from, below the emulator's data folder.
fn emulator_target(layout: EmulatorLayout, data_dir: &Path, serial: &str) -> PathBuf {
    match layout {
        EmulatorLayout::SwitchLoad => data_dir
            .join("load")
            .join(serial.to_ascii_uppercase())
            .join(EMULATOR_MOD_FOLDER),
        EmulatorLayout::SwitchContents => data_dir
            .join("mods")
            .join("contents")
            .join(serial.to_ascii_lowercase())
            .join(EMULATOR_MOD_FOLDER),
        EmulatorLayout::Pcsx2Textures => {
            patina_emulators::pcsx2::texture_replacements_dir(data_dir, serial)
        }
    }
}

/// Where a staged file goes below the emulator's mod folder, or `None` to
/// leave it out: cheats only when allowed, and only texture files for PCSX2.
fn emulator_place(layout: EmulatorLayout, file: &str, are_cheats_allowed: bool) -> Option<String> {
    match layout {
        EmulatorLayout::SwitchLoad | EmulatorLayout::SwitchContents => {
            (are_cheats_allowed || !patina_mods::cheats::is_cheat(file)).then(|| file.to_owned())
        }
        EmulatorLayout::Pcsx2Textures => {
            let lower = file.to_ascii_lowercase();
            let relative = if lower.starts_with("replacements/") {
                &file["replacements/".len()..]
            } else {
                file
            };
            (!relative.is_empty()).then(|| relative.to_owned())
        }
    }
}

/// Ryubing runs only the cheats listed in `cheats/enabled.txt` next to the
/// game's mods. Patina adds the lines for the cheats it placed and removes
/// the ones it added before; the person's own lines stay. Blocking.
fn sync_ryubing_cheats(
    contents_dir: &Path,
    deployed_dir: &Path,
    placed: &[String],
    record: &Path,
) -> std::io::Result<()> {
    let enabled_path = contents_dir.join("cheats").join("enabled.txt");
    let previous: Vec<String> = std::fs::read_to_string(record)
        .ok()
        .and_then(|text| serde_json::from_str(&text).ok())
        .unwrap_or_default();
    let mut ours = Vec::new();
    for relative in placed {
        let Some(build_id) = patina_mods::cheats::build_id(relative) else {
            continue;
        };
        let text = std::fs::read_to_string(deployed_dir.join(relative)).unwrap_or_default();
        for name in patina_mods::cheats::names(&text) {
            ours.push(patina_mods::cheats::ryubing_enabled_line(&build_id, &name));
        }
    }
    let existing = match std::fs::read_to_string(&enabled_path) {
        Ok(text) => text,
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => String::new(),
        Err(error) => return Err(error),
    };
    let mut lines: Vec<String> = existing
        .lines()
        .filter(|line| !line.trim().is_empty() && !previous.iter().any(|previous| previous == line))
        .map(str::to_owned)
        .collect();
    lines.extend(ours.iter().cloned());
    if let Some(parent) = enabled_path.parent() {
        std::fs::create_dir_all(parent)?;
    }
    std::fs::write(&enabled_path, lines.join("\n"))?;
    std::fs::write(
        record,
        serde_json::to_vec(&ours).map_err(std::io::Error::other)?,
    )
}

/// Fills the emulator's mod folder for this game with the enabled mods
/// before it starts. Cheats stay out of netplay sessions. Only copies
/// Patina installed: a system copy keeps its own folders. Returns whether
/// cheats were placed.
pub async fn deploy_for_emulator(
    state: &AppState,
    game_id: &str,
    emulator: &patina_emulators::registry::EmulatorInfo,
    installation: &patina_emulators::launch::Installation,
    is_netplay: bool,
) -> CommandResult<bool> {
    let Some(layout) = emulator_layout(emulator.id) else {
        return Ok(false);
    };
    let patina_emulators::launch::Installation::Managed { data_dir, .. } = installation else {
        return Ok(false);
    };
    let Some(serial) = game_folder(state, game_id)
        .await?
        .filter(GameFolder::is_emulated)
        .and_then(|folder| folder.serial)
    else {
        return Ok(false);
    };
    let is_valid = match layout {
        EmulatorLayout::SwitchLoad | EmulatorLayout::SwitchContents => is_title_id(&serial),
        EmulatorLayout::Pcsx2Textures => is_disc_serial(&serial),
    };
    if !is_valid {
        return Ok(false);
    }
    // Switch games earn no achievements here and PCSX2 gets no cheats from
    // Patina, so netplay is what keeps cheats out.
    let are_cheats_allowed = !is_netplay;
    let layers = enabled_layers(state, game_id).await?;
    let target = emulator_target(layout, data_dir, &serial);
    let root = game_dir(state, game_id);
    let manifest = root.join(format!("deployed-{}.json", emulator.id));
    let cheat_record = root.join(format!("cheats-{}.json", emulator.id));
    let data_dir = data_dir.clone();
    tokio::task::spawn_blocking(move || -> CommandResult<bool> {
        let deployed = patina_mods::deploy::deploy(&target, &manifest, &layers, |file| {
            emulator_place(layout, file, are_cheats_allowed)
        })
        .map_err(|error| CommandError::new(ErrorCode::LaunchFailed, error.to_string()))?;
        if !deployed.skipped.is_empty() {
            tracing::warn!(
                count = deployed.skipped.len(),
                "mod files left out: other files are already there"
            );
        }
        match layout {
            EmulatorLayout::SwitchContents => {
                let contents_dir = target.parent().unwrap_or(&target).to_path_buf();
                sync_ryubing_cheats(&contents_dir, &target, &deployed.placed, &cheat_record)?;
            }
            EmulatorLayout::Pcsx2Textures if !deployed.placed.is_empty() => {
                patina_emulators::pcsx2::enable_texture_replacements(&data_dir)?;
            }
            _ => {}
        }
        Ok(deployed
            .placed
            .iter()
            .any(|file| patina_mods::cheats::is_cheat(file)))
    })
    .await?
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn mod_names_come_from_the_archive_name() {
        assert_eq!(mod_name(Path::new("/downloads/SkyUI 5.2.7z")), "SkyUI 5.2");
        let long = PathBuf::from(format!("/downloads/{}.zip", "x".repeat(300)));
        assert_eq!(mod_name(&long).chars().count(), MAX_MOD_NAME_LENGTH);
    }

    #[test]
    fn emulators_get_mods_where_they_load_them() {
        let data = Path::new("/data");
        assert_eq!(
            emulator_target(EmulatorLayout::SwitchLoad, data, "0100abcd00000000"),
            Path::new("/data/load/0100ABCD00000000/Patina")
        );
        assert_eq!(
            emulator_target(EmulatorLayout::SwitchContents, data, "0100ABCD00000000"),
            Path::new("/data/mods/contents/0100abcd00000000/Patina")
        );
        assert_eq!(
            emulator_target(EmulatorLayout::Pcsx2Textures, data, "SLUS-20312"),
            Path::new("/data/textures/SLUS-20312/replacements")
        );
        let place =
            |layout, file, are_cheats_allowed| emulator_place(layout, file, are_cheats_allowed);
        assert_eq!(
            place(
                EmulatorLayout::SwitchLoad,
                "cheats/0123456789ABCDEF.txt",
                false
            ),
            None
        );
        assert_eq!(
            place(
                EmulatorLayout::SwitchLoad,
                "cheats/0123456789ABCDEF.txt",
                true
            )
            .as_deref(),
            Some("cheats/0123456789ABCDEF.txt")
        );
        assert_eq!(
            place(EmulatorLayout::Pcsx2Textures, "replacements/abc.png", false).as_deref(),
            Some("abc.png")
        );
        assert!(is_title_id("0100ABCD00000000"));
        assert!(!is_title_id("0100ABCD"));
        assert!(is_disc_serial("SLUS-20312"));
        assert!(!is_disc_serial("../x"));
    }

    #[test]
    fn ryubing_cheat_lines_keep_the_persons_own() {
        let temp = tempfile::tempdir().unwrap();
        let contents = temp.path().join("mods/contents/0100abcd00000000");
        let deployed = contents.join("Patina");
        std::fs::create_dir_all(deployed.join("cheats")).unwrap();
        std::fs::create_dir_all(contents.join("cheats")).unwrap();
        std::fs::write(
            deployed.join("cheats/0123456789ABCDEF.txt"),
            "[Max money]\n04000000 0 0\n",
        )
        .unwrap();
        std::fs::write(
            contents.join("cheats/enabled.txt"),
            "FEDCBA9876543210-<Own Cheat>",
        )
        .unwrap();
        let record = temp.path().join("record.json");
        let placed = ["cheats/0123456789ABCDEF.txt".to_owned()];

        sync_ryubing_cheats(&contents, &deployed, &placed, &record).unwrap();
        let enabled = std::fs::read_to_string(contents.join("cheats/enabled.txt")).unwrap();
        assert_eq!(
            enabled,
            "FEDCBA9876543210-<Own Cheat>\n0123456789ABCDEF-<Max money Cheat>"
        );

        sync_ryubing_cheats(&contents, &deployed, &[], &record).unwrap();
        let enabled = std::fs::read_to_string(contents.join("cheats/enabled.txt")).unwrap();
        assert_eq!(enabled, "FEDCBA9876543210-<Own Cheat>");
    }

    #[test]
    fn profile_names_are_trimmed_and_bounded() {
        assert_eq!(checked_profile_name("  Survival ").unwrap(), "Survival");
        assert!(checked_profile_name("   ").is_err());
        assert!(checked_profile_name(&"a".repeat(61)).is_err());
    }
}
