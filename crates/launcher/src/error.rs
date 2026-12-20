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
    Network,
    ChecksumMismatch,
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
