//! API keys the user gives Patina, kept in the system keyring (Secret
//! Service on Linux, Credential Manager on Windows), never in the database
//! or logs. The UI can set and remove them, and only learns whether one is set.

use serde::{Deserialize, Serialize};
use ts_rs::TS;

use crate::error::{CommandError, CommandResult, ErrorCode};

const SERVICE: &str = "app.patina.launcher";
/// Keys are short; refuse anything that is clearly not one.
const MAX_SECRET_LENGTH: usize = 512;
/// OAuth refresh tokens can be longer than API keys.
const MAX_TOKEN_LENGTH: usize = 2048;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "snake_case")]
#[ts(export)]
pub enum Secret {
    SteamGridDbKey,
    IgdbClientId,
    IgdbClientSecret,
    /// The user's own Steam Web API key, for achievement lists.
    SteamWebApiKey,
    /// RetroAchievements username and Web API key, for achievement progress.
    RetroAchievementsUser,
    RetroAchievementsKey,
    /// The user's own mod.io API key, for finding and downloading mods.
    ModioApiKey,
    /// The Nexus Mods sign-in's refresh token; access tokens stay in memory.
    NexusRefreshToken,
    /// OBS WebSocket's server password, for scene switching.
    ObsPassword,
}

impl Secret {
    fn account(self) -> &'static str {
        match self {
            Self::SteamGridDbKey => "steamgriddb-api-key",
            Self::IgdbClientId => "igdb-client-id",
            Self::IgdbClientSecret => "igdb-client-secret",
            Self::SteamWebApiKey => "steam-web-api-key",
            Self::RetroAchievementsUser => "retroachievements-user",
            Self::RetroAchievementsKey => "retroachievements-key",
            Self::ModioApiKey => "modio-api-key",
            Self::NexusRefreshToken => "nexus-refresh-token",
            Self::ObsPassword => "obs-websocket-password",
        }
    }
}

#[derive(Debug, Clone, Default, Serialize, TS)]
#[ts(export)]
pub struct SecretStatus {
    pub has_steamgriddb: bool,
    pub has_igdb: bool,
    pub has_steam_web_api: bool,
    /// The username and the key.
    pub has_retroachievements: bool,
    pub has_retroachievements_key: bool,
    pub has_modio: bool,
    pub has_obs_password: bool,
    /// False when the keyring cannot be reached; keys cannot be saved then.
    pub is_keyring_available: bool,
}

fn unavailable(error: keyring::Error) -> CommandError {
    tracing::warn!(%error, "the system keyring is unavailable");
    CommandError::new(
        ErrorCode::KeyringUnavailable,
        "the system keyring is unavailable",
    )
}

fn entry(secret: Secret) -> CommandResult<keyring::Entry> {
    keyring::Entry::new(SERVICE, secret.account()).map_err(unavailable)
}

/// Blocking: call from `spawn_blocking`.
pub fn get(secret: Secret) -> CommandResult<Option<String>> {
    match entry(secret)?.get_password() {
        Ok(value) => Ok(Some(value)),
        Err(keyring::Error::NoEntry) => Ok(None),
        Err(error) => Err(unavailable(error)),
    }
}

/// Blocking: call from `spawn_blocking`.
pub fn set(secret: Secret, value: &str) -> CommandResult<()> {
    let value = value.trim();
    let max_length = match secret {
        Secret::NexusRefreshToken => MAX_TOKEN_LENGTH,
        _ => MAX_SECRET_LENGTH,
    };
    if value.is_empty() || value.len() > max_length || value.chars().any(char::is_whitespace) {
        return Err(CommandError::new(
            ErrorCode::InvalidInput,
            "that does not look like a key",
        ));
    }
    entry(secret)?.set_password(value).map_err(unavailable)
}

/// Blocking: call from `spawn_blocking`.
pub fn delete(secret: Secret) -> CommandResult<()> {
    match entry(secret)?.delete_credential() {
        Ok(()) | Err(keyring::Error::NoEntry) => Ok(()),
        Err(error) => Err(unavailable(error)),
    }
}

/// Blocking: call from `spawn_blocking`.
pub fn status() -> SecretStatus {
    let has = |secret| get(secret).map(|value| value.is_some());
    match (
        has(Secret::SteamGridDbKey),
        has(Secret::IgdbClientId),
        has(Secret::IgdbClientSecret),
        has(Secret::SteamWebApiKey),
        has(Secret::RetroAchievementsUser),
        has(Secret::RetroAchievementsKey),
        has(Secret::ModioApiKey),
        has(Secret::ObsPassword),
    ) {
        (
            Ok(steamgriddb),
            Ok(client_id),
            Ok(client_secret),
            Ok(steam),
            Ok(retro_user),
            Ok(retro_key),
            Ok(modio),
            Ok(obs),
        ) => SecretStatus {
            has_retroachievements: retro_user && retro_key,
            has_retroachievements_key: retro_key,
            has_steamgriddb: steamgriddb,
            has_igdb: client_id && client_secret,
            has_steam_web_api: steam,
            has_modio: modio,
            has_obs_password: obs,
            is_keyring_available: true,
        },
        _ => SecretStatus::default(),
    }
}

/// The person's own keys for outside lookups. Missing or unreachable keys
/// are `None`. Blocking: call from `spawn_blocking`.
pub fn source_keys() -> patina_metadata::source::Keys {
    let read = |secret| get(secret).ok().flatten();
    patina_metadata::source::Keys {
        igdb: read(Secret::IgdbClientId).zip(read(Secret::IgdbClientSecret)),
        steamgriddb: read(Secret::SteamGridDbKey),
        steam: read(Secret::SteamWebApiKey),
        retroachievements: read(Secret::RetroAchievementsKey),
        modio: read(Secret::ModioApiKey),
    }
}

fn depot_entry(profile_id: &str) -> CommandResult<keyring::Entry> {
    keyring::Entry::new(SERVICE, &format!("depot-key-{profile_id}")).map_err(unavailable)
}

/// The Depot client key of a profile. Blocking: call from `spawn_blocking`.
pub fn depot_key(profile_id: &str) -> CommandResult<Option<String>> {
    match depot_entry(profile_id)?.get_password() {
        Ok(value) => Ok(Some(value)),
        Err(keyring::Error::NoEntry) => Ok(None),
        Err(error) => Err(unavailable(error)),
    }
}

/// Blocking: call from `spawn_blocking`.
pub fn set_depot_key(profile_id: &str, key: &str) -> CommandResult<()> {
    depot_entry(profile_id)?
        .set_password(key)
        .map_err(unavailable)
}

/// Blocking: call from `spawn_blocking`.
pub fn delete_depot_key(profile_id: &str) -> CommandResult<()> {
    match depot_entry(profile_id)?.delete_credential() {
        Ok(()) | Err(keyring::Error::NoEntry) => Ok(()),
        Err(error) => Err(unavailable(error)),
    }
}
