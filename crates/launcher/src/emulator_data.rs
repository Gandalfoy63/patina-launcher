//! Shared emulator data on the game page (section 8.14): shader caches
//! people upload for the same game, emulator version and GPU family, and
//! per-game emulator settings with a variant per kind of computer. Both go
//! through the Depot; settings apply only while the game runs.

use std::path::{Path, PathBuf};

use patina_core::api::Rating;
use patina_core::emulator_data::{
    ConfigSetting, ConfigVariant, EmulatorConfig, GpuVendor, HardwarePreset, NewEmulatorConfig,
    ShaderCache, ShaderCacheQuery, ShaderCacheUpload, pick_variant,
};
use patina_emulators::game_settings::{self, SettingsFile};
use patina_emulators::launch::Installation;
use patina_emulators::registry::EmulatorInfo;
use patina_emulators::shader_cache::{self, CacheLocation};
use patina_emulators::switch_content;
use serde::{Deserialize, Serialize};
use ts_rs::TS;

use crate::error::{CommandError, CommandResult, ErrorCode};
use crate::hardware::HardwareInfo;
use crate::state::AppState;

const DATA_DIR: &str = "emulator-data";
/// Asked of the Depot when this computer's GPU is unknown: only caches that
/// work on any GPU match it.
const UNKNOWN_GPU_DRIVER: &str = "unknown";

#[derive(Debug, Clone, Serialize, TS)]
#[ts(export)]
pub struct LocalShaderCache {
    #[ts(type = "number")]
    pub size_bytes: u64,
    pub is_gpu_specific: bool,
    pub has_backup: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize, TS)]
#[ts(export)]
pub struct AppliedSettings {
    #[ts(type = "number")]
    pub config_id: i64,
    pub title: String,
    pub variant: ConfigVariant,
    /// The variant as the share form shows settings.
    pub text: String,
    #[ts(type = "number")]
    pub applied_at: i64,
}

/// What the game page shows about shared emulator data.
#[derive(Debug, Clone, Serialize, TS)]
#[ts(export)]
pub struct EmulatorDataStatus {
    pub emulator_id: String,
    pub emulator_name: String,
    /// The version of Patina's copy; `None` for a copy installed elsewhere,
    /// which Patina does not change.
    pub emulator_version: Option<String>,
    pub serial: Option<String>,
    pub hardware: HardwareInfo,
    /// `None` when the emulator keeps no per-game shader cache.
    pub cache: Option<LocalShaderCache>,
    pub can_use_settings: bool,
    pub applied: Option<AppliedSettings>,
}

/// One variant as typed in the share form.
#[derive(Debug, Clone, Deserialize, TS)]
#[ts(export)]
pub struct VariantText {
    pub preset: Option<HardwarePreset>,
    pub text: String,
}

#[derive(Debug, Clone, Deserialize, TS)]
#[ts(export)]
pub struct EmulatorConfigDraft {
    pub title: String,
    pub notes: String,
    pub variants: Vec<VariantText>,
}

/// The game's emulator, Patina's copy of it, and the game's serial.
struct GameContext {
    emulator: &'static EmulatorInfo,
    managed: Option<(PathBuf, PathBuf)>,
    version: Option<String>,
    serial: Option<String>,
}

impl GameContext {
    fn data_dir(&self) -> Option<&PathBuf> {
        self.managed.as_ref().map(|(_, data_dir)| data_dir)
    }

    fn cache_location(&self) -> Option<CacheLocation> {
        shader_cache::location(self.emulator, self.data_dir()?, self.serial.as_deref()?)
    }

    fn settings_file(&self) -> Option<SettingsFile> {
        game_settings::settings_file(self.emulator, self.data_dir()?)
    }

    fn require_serial(&self) -> CommandResult<&str> {
        self.serial
            .as_deref()
            .ok_or_else(|| CommandError::new(ErrorCode::InvalidInput, "the game has no serial"))
    }

    fn require_version(&self) -> CommandResult<&str> {
        self.version.as_deref().ok_or_else(|| {
            CommandError::new(
                ErrorCode::EmulatorMissing,
                "Patina did not install this emulator",
            )
        })
    }

    fn require_cache(&self) -> CommandResult<CacheLocation> {
        self.cache_location().ok_or_else(|| {
            CommandError::new(ErrorCode::InvalidInput, "this emulator keeps no game cache")
        })
    }
}

async fn game_serial(state: &AppState, game_id: &str) -> CommandResult<Option<String>> {
    let serial = sqlx::query_scalar!(
        r#"SELECT serial AS "serial!" FROM game_sources
           WHERE game_id = ? AND launch_kind = 'rom' AND serial IS NOT NULL
           ORDER BY store LIMIT 1"#,
        game_id
    )
    .fetch_optional(&state.pool)
    .await?;
    Ok(serial.filter(|serial| patina_core::emulator_data::is_valid_serial(serial)))
}

async fn context(state: &AppState, game_id: &str) -> CommandResult<GameContext> {
    let options = crate::library::load_launch_options(&state.pool, game_id).await?;
    let (emulator, installation) = crate::launch::game_emulator(state, game_id, &options).await?;
    let (managed, version) = match installation {
        Installation::Managed { root, data_dir, .. } => {
            let version = patina_emulators::install::read_record(&root)
                .map(|record| record.version)
                .filter(|version| patina_core::emulator_data::is_valid_emulator_version(version));
            (Some((root, data_dir)), version)
        }
        Installation::System { .. } => (None, None),
    };
    Ok(GameContext {
        emulator,
        managed,
        version,
        serial: game_serial(state, game_id).await?,
    })
}

fn backups_dir(state: &AppState, emulator: &EmulatorInfo, serial: &str) -> PathBuf {
    state
        .paths
        .data_dir
        .join(DATA_DIR)
        .join(emulator.id)
        .join(serial.to_ascii_lowercase())
        .join("cache-backups")
}

fn scratch_file(state: &AppState) -> PathBuf {
    state
        .paths
        .data_dir
        .join(DATA_DIR)
        .join("transfers")
        .join(format!("{}.zip", uuid::Uuid::new_v4()))
}

async fn hardware() -> CommandResult<&'static HardwareInfo> {
    Ok(tokio::task::spawn_blocking(crate::hardware::cached).await?)
}

fn emulator_error(error: patina_emulators::EmulatorError) -> CommandError {
    match error {
        patina_emulators::EmulatorError::ChecksumMismatch => {
            CommandError::new(ErrorCode::ChecksumMismatch, error.to_string())
        }
        patina_emulators::EmulatorError::Io { source, .. } => source.into(),
        other => CommandError::new(ErrorCode::InvalidInput, other.to_string()),
    }
}

async fn applied(
    state: &AppState,
    game_id: &str,
    emulator_id: &str,
) -> CommandResult<Option<AppliedSettings>> {
    let row = sqlx::query!(
        "SELECT config_id, title, variant, applied_at FROM game_emulator_settings
         WHERE game_id = ? AND emulator_id = ?",
        game_id,
        emulator_id
    )
    .fetch_optional(&state.pool)
    .await?;
    let Some(row) = row else {
        return Ok(None);
    };
    let variant: ConfigVariant = serde_json::from_str(&row.variant)
        .map_err(|error| CommandError::new(ErrorCode::Internal, error.to_string()))?;
    Ok(Some(AppliedSettings {
        config_id: row.config_id,
        title: row.title,
        text: game_settings::render_settings(&variant.settings),
        variant,
        applied_at: row.applied_at,
    }))
}

pub async fn status(state: &AppState, game_id: &str) -> CommandResult<EmulatorDataStatus> {
    let context = context(state, game_id).await?;
    let hardware = hardware().await?.clone();
    let cache = match (context.cache_location(), context.serial.as_deref()) {
        (Some(location), Some(serial)) => {
            let backups = backups_dir(state, context.emulator, serial);
            Some(
                tokio::task::spawn_blocking(move || -> CommandResult<LocalShaderCache> {
                    let (_, size_bytes) =
                        shader_cache::shared_files(&location).map_err(emulator_error)?;
                    Ok(LocalShaderCache {
                        size_bytes,
                        is_gpu_specific: location.is_gpu_specific,
                        has_backup: shader_cache::has_backup(&backups),
                    })
                })
                .await??,
            )
        }
        _ => None,
    };
    Ok(EmulatorDataStatus {
        emulator_id: context.emulator.id.to_owned(),
        emulator_name: context.emulator.name.to_owned(),
        emulator_version: context.version.clone(),
        serial: context.serial.clone(),
        hardware,
        cache,
        can_use_settings: context.settings_file().is_some() && context.serial.is_some(),
        applied: applied(state, game_id, context.emulator.id).await?,
    })
}

/// The Depot's caches for this game that fit this computer.
pub async fn shader_caches(state: &AppState, game_id: &str) -> CommandResult<Vec<ShaderCache>> {
    let context = context(state, game_id).await?;
    context.require_cache()?;
    let query = cache_query(&context).await?;
    crate::depot::client(state)
        .await?
        .shader_caches(&query)
        .await
}

async fn cache_query(context: &GameContext) -> CommandResult<ShaderCacheQuery> {
    let gpu = hardware().await?.gpu.clone();
    Ok(ShaderCacheQuery {
        emulator_id: context.emulator.id.to_owned(),
        emulator_version: context.require_version()?.to_owned(),
        serial: context.require_serial()?.to_owned(),
        gpu_vendor: gpu.as_ref().map_or(GpuVendor::Other, |gpu| gpu.vendor),
        gpu_driver: gpu.map_or_else(|| UNKNOWN_GPU_DRIVER.to_owned(), |gpu| gpu.driver),
    })
}

/// Zips this game's cache and shares it on the Depot.
pub async fn share_shader_cache(state: &AppState, game_id: &str) -> CommandResult<ShaderCache> {
    let context = context(state, game_id).await?;
    let location = context.require_cache()?;
    let gpu = if location.is_gpu_specific {
        let gpu = hardware().await?.gpu.clone().ok_or_else(|| {
            CommandError::new(ErrorCode::InvalidInput, "this computer's GPU is unknown")
        })?;
        Some(gpu)
    } else {
        None
    };
    let details = ShaderCacheUpload {
        emulator_id: context.emulator.id.to_owned(),
        emulator_version: context.require_version()?.to_owned(),
        serial: context.require_serial()?.to_owned(),
        gpu_vendor: gpu.as_ref().map(|gpu| gpu.vendor),
        gpu_driver: gpu.map(|gpu| gpu.driver),
    };
    let archive = scratch_file(state);
    if let Some(parent) = archive.parent() {
        tokio::fs::create_dir_all(parent).await?;
    }
    let packing = archive.clone();
    let packed =
        tokio::task::spawn_blocking(move || shader_cache::pack(&location, &packing)).await?;
    let result = match packed {
        Ok((_, checksum)) => {
            crate::depot::client(state)
                .await?
                .upload_shader_cache(&archive, &details, &checksum)
                .await
        }
        Err(error) => Err(emulator_error(error)),
    };
    remove_scratch(&archive).await;
    result
}

async fn remove_scratch(path: &std::path::Path) {
    if let Err(error) = tokio::fs::remove_file(path).await
        && error.kind() != std::io::ErrorKind::NotFound
    {
        tracing::warn!(?error, "could not remove a shader cache transfer file");
    }
}

/// Downloads a shared cache, checks it, backs up the local one and puts the
/// shared one in its place.
pub async fn install_shader_cache(
    state: &AppState,
    game_id: &str,
    cache_id: i64,
) -> CommandResult<()> {
    let context = context(state, game_id).await?;
    let location = context.require_cache()?;
    let query = cache_query(&context).await?;
    let client = crate::depot::client(state).await?;
    // Asked again so only a cache that still fits this computer installs.
    let cache = client
        .shader_caches(&query)
        .await?
        .into_iter()
        .find(|cache| cache.id == cache_id)
        .ok_or_else(|| CommandError::not_found("shader cache"))?;
    let max_bytes = u64::try_from(cache.size_bytes).unwrap_or(0);
    let archive = scratch_file(state);
    if let Some(parent) = archive.parent() {
        tokio::fs::create_dir_all(parent).await?;
    }
    let downloaded = client
        .download_shader_cache(cache.id, &archive, max_bytes)
        .await;
    if let Err(error) = downloaded {
        remove_scratch(&archive).await;
        return Err(error);
    }
    let backups = backups_dir(state, context.emulator, &query.serial);
    let unpacking = archive.clone();
    let now = crate::db::now_seconds();
    let installed = tokio::task::spawn_blocking(move || {
        shader_cache::install(&location, &unpacking, &cache.blake3, &backups, now)
    })
    .await?;
    remove_scratch(&archive).await;
    installed.map_err(emulator_error)
}

/// Puts back the cache a shared one replaced.
pub async fn restore_shader_cache(state: &AppState, game_id: &str) -> CommandResult<bool> {
    let context = context(state, game_id).await?;
    let location = context.require_cache()?;
    let backups = backups_dir(state, context.emulator, context.require_serial()?);
    tokio::task::spawn_blocking(move || shader_cache::restore_backup(&location, &backups))
        .await?
        .map_err(emulator_error)
}

pub async fn emulator_configs(
    state: &AppState,
    game_id: &str,
) -> CommandResult<Vec<EmulatorConfig>> {
    let context = context(state, game_id).await?;
    crate::depot::client(state)
        .await?
        .emulator_configs(context.emulator.id, context.require_serial()?)
        .await
}

/// Turns on a shared config for this game, with the variant for this
/// computer. It applies at the next launch.
pub async fn apply_config(
    state: &AppState,
    game_id: &str,
    config_id: i64,
) -> CommandResult<AppliedSettings> {
    let context = context(state, game_id).await?;
    if context.settings_file().is_none() {
        return Err(CommandError::new(
            ErrorCode::InvalidInput,
            "Patina cannot change this emulator's settings",
        ));
    }
    let config = crate::depot::client(state)
        .await?
        .emulator_configs(context.emulator.id, context.require_serial()?)
        .await?
        .into_iter()
        .find(|config| config.id == config_id)
        .ok_or_else(|| CommandError::not_found("emulator settings"))?;
    let preset = hardware().await?.preset;
    let variant = pick_variant(&config.variants, preset)
        .cloned()
        .ok_or_else(|| {
            CommandError::new(ErrorCode::InvalidInput, "no variant fits this computer")
        })?;
    let variant_json = serde_json::to_string(&variant)
        .map_err(|error| CommandError::new(ErrorCode::Internal, error.to_string()))?;
    let now = crate::db::now_seconds();
    sqlx::query!(
        "INSERT INTO game_emulator_settings (game_id, emulator_id, config_id, title, variant, applied_at)
         VALUES (?, ?, ?, ?, ?, ?)
         ON CONFLICT (game_id, emulator_id) DO UPDATE SET
             config_id = excluded.config_id, title = excluded.title,
             variant = excluded.variant, applied_at = excluded.applied_at",
        game_id,
        context.emulator.id,
        config.id,
        config.title,
        variant_json,
        now
    )
    .execute(&state.pool)
    .await?;
    applied(state, game_id, context.emulator.id)
        .await?
        .ok_or_else(|| CommandError::not_found("emulator settings"))
}

/// Turns the game's shared settings off; the emulator's own stay.
pub async fn clear_config(state: &AppState, game_id: &str) -> CommandResult<()> {
    let context = context(state, game_id).await?;
    sqlx::query!(
        "DELETE FROM game_emulator_settings WHERE game_id = ? AND emulator_id = ?",
        game_id,
        context.emulator.id
    )
    .execute(&state.pool)
    .await?;
    Ok(())
}

fn new_config(
    context: &GameContext,
    draft: EmulatorConfigDraft,
) -> CommandResult<NewEmulatorConfig> {
    let mut variants = Vec::with_capacity(draft.variants.len());
    for variant in draft.variants {
        let settings = game_settings::parse_settings(&variant.text).map_err(|line| {
            CommandError::new(
                ErrorCode::InvalidInput,
                format!("line {line} is not a setting"),
            )
        })?;
        variants.push(ConfigVariant {
            preset: variant.preset,
            settings,
        });
    }
    let config = NewEmulatorConfig {
        emulator_id: context.emulator.id.to_owned(),
        serial: context.require_serial()?.to_owned(),
        title: draft.title.trim().to_owned(),
        notes: draft.notes.trim().to_owned(),
        variants,
    };
    if !patina_core::emulator_data::is_valid_config(&config) {
        return Err(CommandError::new(
            ErrorCode::InvalidInput,
            "the settings are incomplete",
        ));
    }
    Ok(config)
}

pub async fn share_config(
    state: &AppState,
    game_id: &str,
    draft: EmulatorConfigDraft,
) -> CommandResult<EmulatorConfig> {
    let context = context(state, game_id).await?;
    let config = new_config(&context, draft)?;
    crate::depot::client(state)
        .await?
        .share_emulator_config(&config)
        .await
}

pub async fn update_config(
    state: &AppState,
    game_id: &str,
    config_id: i64,
    draft: EmulatorConfigDraft,
) -> CommandResult<EmulatorConfig> {
    let context = context(state, game_id).await?;
    let config = new_config(&context, draft)?;
    crate::depot::client(state)
        .await?
        .update_emulator_config(config_id, &config)
        .await
}

pub async fn rate_config(
    state: &AppState,
    config_id: i64,
    is_positive: Option<bool>,
) -> CommandResult<EmulatorConfig> {
    crate::depot::client(state)
        .await?
        .rate_emulator_config(config_id, &Rating { is_positive })
        .await
}

/// The emulator and shared settings variant a session runs with, for its
/// performance report.
pub async fn session_settings(
    state: &AppState,
    game_id: &str,
) -> (Option<String>, Option<HardwarePreset>) {
    let context = match context(state, game_id).await {
        Ok(context) => context,
        Err(error) => {
            tracing::warn!(%error, "the report will not name the emulator");
            return (None, None);
        }
    };
    let preset = match applied(state, game_id, context.emulator.id).await {
        Ok(applied) => applied.and_then(|applied| applied.variant.preset),
        Err(error) => {
            tracing::warn!(%error, "the report will not name the settings");
            None
        }
    };
    (Some(context.emulator.id.to_owned()), preset)
}

/// Hands the updates and DLC beside a Switch game to the emulator, and
/// returns the settings that takes. The game starts without them when that
/// fails.
async fn add_switch_content(
    emulator: &EmulatorInfo,
    data_dir: &Path,
    rom: &Path,
) -> CommandResult<Vec<ConfigSetting>> {
    let emulator_id = emulator.id;
    if !matches!(emulator_id, "eden" | "ryubing") {
        return Ok(Vec::new());
    }
    let (data_dir, rom) = (data_dir.to_owned(), rom.to_owned());
    let file = game_settings::settings_file(emulator, &data_dir);
    let added = tokio::task::spawn_blocking(move || {
        let Some(content) = switch_content::find(&rom) else {
            return Ok(Vec::new());
        };
        match file {
            Some(file) => switch_content::eden_settings(&file, &content),
            None => switch_content::register_with_ryubing(&data_dir, &content).map(|()| Vec::new()),
        }
    })
    .await?;
    Ok(added.unwrap_or_else(|error| {
        tracing::warn!(%error, emulator_id, "the game starts without its updates and DLC");
        Vec::new()
    }))
}

/// Writes the game's shared settings before it starts. Every launch of
/// Patina's copy goes through here, so settings an earlier run left behind
/// are put back even when this game has none.
pub async fn before_launch(
    state: &AppState,
    game_id: &str,
    emulator: &EmulatorInfo,
    installation: &Installation,
    rom: &Path,
) -> CommandResult<()> {
    let Installation::Managed { data_dir, .. } = installation else {
        return Ok(());
    };
    let content = add_switch_content(emulator, data_dir, rom).await?;
    let Some(file) = game_settings::settings_file(emulator, data_dir) else {
        return Ok(());
    };
    let mut settings = applied(state, game_id, emulator.id)
        .await?
        .map(|applied| applied.variant.settings)
        .unwrap_or_default();
    // The quick menu's resolution scale wins over a shared config's.
    let scale = crate::system_profile::for_game(state, game_id)
        .await?
        .resolution_scale
        .and_then(|scale| game_settings::resolution_scale_setting(emulator.id, scale));
    if let Some(scale) = scale {
        settings = game_settings::with_setting(settings, scale);
    }
    for setting in content {
        settings = game_settings::with_setting(settings, setting);
    }
    tokio::task::spawn_blocking(move || game_settings::apply(&file, &settings))
        .await?
        .map_err(|error| CommandError::new(ErrorCode::LaunchFailed, error.to_string()))
}

/// Puts the emulators' own settings back once a game ends.
pub async fn after_session(state: &AppState) {
    let files: Vec<SettingsFile> = patina_emulators::EMULATORS
        .iter()
        .filter_map(
            |emulator| match crate::emulators::installation(&state.paths, emulator)? {
                Installation::Managed { data_dir, .. } => {
                    game_settings::settings_file(emulator, &data_dir)
                }
                Installation::System { .. } => None,
            },
        )
        .collect();
    let restored = tokio::task::spawn_blocking(move || {
        for file in &files {
            if let Err(error) = game_settings::restore(file) {
                tracing::warn!(?error, "could not put an emulator's settings back");
            }
        }
    })
    .await;
    if let Err(error) = restored {
        tracing::warn!(?error, "the settings restore task failed");
    }
}
