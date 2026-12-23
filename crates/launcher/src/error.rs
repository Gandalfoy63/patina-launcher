//! The error type every Tauri command returns.
//!
//! The UI shows a localized message for each code, so the code is the
//! contract. `detail` is for the log and the developer, never shown as is.

use serde::Serialize;
use ts_rs::TS;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, TS)]
#[serde(rename_all = "snake_case")]
#[ts(export)]
pub enum ErrorCode {
    NotFound,
    InvalidInput,
    AlreadyRunning,
    NotInstalled,
    LaunchFailed,
    RunnerMissing,
    EmulatorMissing,
    /// Keys, firmware or BIOS the emulator needs are not imported yet.
    SystemFilesMissing,
    /// The file the user picked is not what was asked for.
    WrongFile,
    /// A service refused the API key.
    Unauthorized,
    /// The system keyring (Secret Service, Windows Credential Manager) is unavailable.
    KeyringUnavailable,
    /// A child profile tried to change profiles or limits.
    ProfileLocked,
    WrongPin,
    /// Too many wrong PINs; try again shortly.
    TooManyAttempts,
    Network,
    /// No Depot is linked to this profile.
    NotLinked,
    /// The Depot no longer accepts this profile's key.
    DepotKeyRefused,
    /// The Depot refused the address or asked to slow down.
    DepotRefused,
    /// This device used its Depot download allowance for now.
    QuotaReached,
    /// The person used their space for shared emulator data on the Depot.
    SharingAllowanceReached,
    /// The Depot's disk is almost full.
    DepotStorageFull,
    /// Not enough free space in the library folder.
    DiskFull,
    ChecksumMismatch,
    /// Patina is about to restart for an update.
    Restarting,
    /// A ROM patch was made for another version of the game.
    WrongBaseRom,
    Storage,
    Internal,
}

#[derive(Debug, Clone, Serialize, TS, thiserror::Error)]
#[error("{code:?}: {detail}")]
#[ts(export)]
pub struct CommandError {
    pub code: ErrorCode,
    pub detail: String,
}

impl CommandError {
    pub fn new(code: ErrorCode, detail: impl Into<String>) -> Self {
        Self {
            code,
            detail: detail.into(),
        }
    }

    pub fn not_found(what: &str) -> Self {
        Self::new(ErrorCode::NotFound, format!("{what} not found"))
    }
}

impl From<sqlx::Error> for CommandError {
    fn from(error: sqlx::Error) -> Self {
        tracing::error!(%error, "database error");
        Self::new(ErrorCode::Storage, "database error")
    }
}

impl From<std::io::Error> for CommandError {
    fn from(error: std::io::Error) -> Self {
        tracing::error!(%error, "file system error");
        Self::new(ErrorCode::Storage, error.kind().to_string())
    }
}

impl From<reqwest::Error> for CommandError {
    fn from(error: reqwest::Error) -> Self {
        tracing::warn!(%error, "network error");
        Self::new(ErrorCode::Network, "network request failed")
    }
}

impl From<tauri::Error> for CommandError {
    fn from(error: tauri::Error) -> Self {
        tracing::error!(%error, "tauri error");
        Self::new(ErrorCode::Internal, "window or plugin error")
    }
}

impl From<tokio::task::JoinError> for CommandError {
    fn from(error: tokio::task::JoinError) -> Self {
        tracing::error!(%error, "background task failed");
        Self::new(ErrorCode::Internal, "background task failed")
    }
}

pub type CommandResult<T> = Result<T, CommandError>;

impl From<patina_emulators::EmulatorError> for CommandError {
    fn from(error: patina_emulators::EmulatorError) -> Self {
        use patina_emulators::EmulatorError as Emulator;
        let code = match &error {
            Emulator::NoPackage(_) => ErrorCode::EmulatorMissing,
            Emulator::ChecksumMismatch | Emulator::SizeMismatch => ErrorCode::ChecksumMismatch,
            Emulator::WrongFile(_) | Emulator::UnsafeEntry(_) | Emulator::Archive(_) => {
                ErrorCode::WrongFile
            }
            Emulator::ExecutableMissing(_) => ErrorCode::EmulatorMissing,
            Emulator::Io { .. } => ErrorCode::Storage,
        };
        tracing::warn!(%error, "emulator operation failed");
        Self::new(code, error.to_string())
    }
}

impl From<patina_metadata::MetadataError> for CommandError {
    fn from(error: patina_metadata::MetadataError) -> Self {
        use patina_metadata::MetadataError as Metadata;
        let code = match &error {
            Metadata::Unauthorized => ErrorCode::Unauthorized,
            Metadata::NotFound => ErrorCode::NotFound,
            Metadata::Private => ErrorCode::InvalidInput,
            Metadata::Network(_)
            | Metadata::RateLimited
            | Metadata::Depot(_)
            | Metadata::Format(_) => ErrorCode::Network,
        };
        Self::new(code, error.to_string())
    }
}
