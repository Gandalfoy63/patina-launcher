//! Updating Patina itself, on a stable or a beta channel. Release builds
//! carry the address of the update manifests (`PATINA_UPDATE_BASE`) and the
//! updater's public key (injected into the Tauri config by the release
//! workflow); other builds offer no updates. Every package is checked
//! against the key before it is installed.

use std::time::Duration;

use serde::Serialize;
use tauri::{AppHandle, Manager};
use tauri_plugin_updater::UpdaterExt;
use ts_rs::TS;

use crate::error::{CommandError, CommandResult, ErrorCode};
use crate::settings::UpdateChannel;
use crate::state::AppState;

/// `https://github.com/<owner>/<repo>/releases/download`, set by the release build.
const UPDATE_BASE: Option<&str> = option_env!("PATINA_UPDATE_BASE");
const CHECK_TIMEOUT: Duration = Duration::from_secs(30);
const CHECK_INTERVAL: Duration = Duration::from_secs(24 * 60 * 60);
/// Let startup settle before the first check.
const FIRST_CHECK_DELAY: Duration = Duration::from_secs(60);

pub fn is_available() -> bool {
    UPDATE_BASE.is_some_and(|base| base.starts_with("https://")) && can_replace_itself()
}

/// On Linux only an AppImage replaces itself. A copy a package manager
/// installed, such as the AUR package, is updated by that package manager.
fn can_replace_itself() -> bool {
    !cfg!(target_os = "linux") || std::env::var_os("APPIMAGE").is_some()
}

/// The plugin, only in builds that can update.
pub fn plugin<R: tauri::Runtime>()
-> Option<tauri::plugin::TauriPlugin<R, tauri_plugin_updater::Config>> {
    is_available().then(|| tauri_plugin_updater::Builder::new().build())
}

/// Each channel's manifest sits in a release of its own that the publish
/// workflow keeps current.
fn manifest_url(base: &str, channel: UpdateChannel) -> String {
    let tag = match channel {
        UpdateChannel::Stable => "updater-stable",
        UpdateChannel::Beta => "updater-beta",
    };
    format!("{}/{tag}/latest.json", base.trim_end_matches('/'))
}

/// A newer Patina, for the settings page.
#[derive(Debug, Clone, Serialize, TS)]
#[ts(export)]
pub struct AppUpdate {
    pub version: String,
    pub current_version: String,
    pub notes: Option<String>,
}

fn updater_error(error: tauri_plugin_updater::Error) -> CommandError {
    CommandError::new(ErrorCode::Network, error.to_string())
}

async fn find(app: &AppHandle) -> CommandResult<Option<tauri_plugin_updater::Update>> {
    let Some(base) = UPDATE_BASE.filter(|_| is_available()) else {
        return Ok(None);
    };
    let channel = crate::db::load_settings(&app.state::<AppState>().pool)
        .await?
        .update_channel;
    let url = reqwest::Url::parse(&manifest_url(base, channel))
        .map_err(|error| CommandError::new(ErrorCode::Internal, error.to_string()))?;
    let updater = app
        .updater_builder()
        .endpoints(vec![url])
        .map_err(updater_error)?
        .timeout(CHECK_TIMEOUT)
        .build()
        .map_err(updater_error)?;
    updater.check().await.map_err(updater_error)
}

pub async fn check(app: &AppHandle) -> CommandResult<Option<AppUpdate>> {
    Ok(find(app).await?.map(|update| AppUpdate {
        version: update.version,
        current_version: update.current_version,
        notes: update.body,
    }))
}

/// Downloads, checks the signature, installs and restarts.
pub async fn install(app: &AppHandle) -> CommandResult<()> {
    let update = find(app)
        .await?
        .ok_or_else(|| CommandError::not_found("update"))?;
    tracing::info!(version = %update.version, "installing a Patina update");
    update
        .download_and_install(|_, _| {}, || {})
        .await
        .map_err(updater_error)?;
    #[cfg(target_os = "linux")]
    {
        let error = crate::relaunch::into_new_version(app);
        tracing::error!(%error, "could not start the new version, trying Tauri's restart");
    }
    app.restart()
}

/// Looks for a new Patina at start and once a day, and announces each
/// version once.
pub async fn run(app: AppHandle) {
    if !is_available() {
        return;
    }
    tokio::time::sleep(FIRST_CHECK_DELAY).await;
    loop {
        if let Err(error) = check_and_announce(&app).await {
            tracing::debug!(?error, "could not look for a Patina update");
        }
        tokio::time::sleep(CHECK_INTERVAL).await;
    }
}

async fn check_and_announce(app: &AppHandle) -> CommandResult<()> {
    let state = app.state::<AppState>();
    if !crate::db::load_settings(&state.pool)
        .await?
        .check_app_updates
    {
        return Ok(());
    }
    let Some(update) = check(app).await? else {
        return Ok(());
    };
    let profile_id = state.profile_id();
    if crate::notifications::has_app_update_notice(&state.pool, &profile_id, &update.version)
        .await?
    {
        return Ok(());
    }
    crate::notifications::add(
        &state.pool,
        &state.notifications,
        &profile_id,
        crate::notifications::NotificationBody::AppUpdate {
            version: update.version,
        },
    )
    .await?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn each_channel_has_its_manifest() {
        let base = "https://github.com/example/patina/releases/download/";
        assert_eq!(
            manifest_url(base, UpdateChannel::Stable),
            "https://github.com/example/patina/releases/download/updater-stable/latest.json"
        );
        assert!(manifest_url(base, UpdateChannel::Beta).ends_with("/updater-beta/latest.json"));
    }
}
