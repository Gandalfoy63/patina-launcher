//! Remote installs (`patina_core::remote`): this PC tells the Depot its
//! name and library folders, takes the installs the person's other devices
//! asked for it, queues them as ordinary downloads, and reports their
//! progress back. Folder labels are their names, never full paths.

use std::path::Path;
use std::time::Duration;

use patina_core::remote::{
    DevicePlatform, DeviceReport, DriveReport, MAX_DRIVE_LABEL_CHARACTERS, MAX_DRIVES,
    MAX_REMOTE_ERROR_CHARACTERS, RemoteInstall, RemoteInstallState, RemoteInstallUpdate,
};
use tauri::{AppHandle, Manager};

use crate::downloads::DownloadStatus;
use crate::error::{CommandResult, ErrorCode};
use crate::state::AppState;

/// How often running remote installs report progress.
const REPORT_INTERVAL: Duration = Duration::from_secs(10);
const DRIVE_ID_PREFIX: &str = "f";

fn platform() -> DevicePlatform {
    if cfg!(windows) {
        DevicePlatform::Windows
    } else if crate::session::is_steam_deck() {
        DevicePlatform::SteamDeck
    } else {
        DevicePlatform::Linux
    }
}

/// A folder's name, with its drive on Windows: `Games (D:)`.
fn folder_label(path: &Path) -> String {
    let name = path
        .file_name()
        .map(|name| name.to_string_lossy().into_owned())
        .filter(|name| !name.trim().is_empty());
    let drive = path
        .components()
        .next()
        .and_then(|component| match component {
            std::path::Component::Prefix(prefix) => {
                Some(prefix.as_os_str().to_string_lossy().into_owned())
            }
            _ => None,
        });
    let label = match (name, drive) {
        (Some(name), Some(drive)) => format!("{name} ({drive})"),
        (Some(name), None) => name,
        (None, Some(drive)) => drive,
        (None, None) => "/".to_owned(),
    };
    label
        .chars()
        .filter(|character| !character.is_control())
        .take(MAX_DRIVE_LABEL_CHARACTERS)
        .collect()
}

fn free_bytes(path: &Path) -> i64 {
    let Ok(disks) = sysinfo::Disks::new_with_refreshed_list() else {
        return 0;
    };
    disks
        .iter()
        .filter(|disk| path.starts_with(disk.mount_point()))
        .max_by_key(|disk| disk.mount_point().as_os_str().len())
        .map_or(0, |disk| {
            i64::try_from(disk.available_space()).unwrap_or(i64::MAX)
        })
}

/// Interfaces that are never a PC's own adapter.
const VIRTUAL_INTERFACE_PREFIXES: [&str; 12] = [
    "lo",
    "docker",
    "veth",
    "br-",
    "virbr",
    "vmnet",
    "vbox",
    "tailscale",
    "wg",
    "tun",
    "tap",
    "zt",
];

/// The PC's physical adapters, for Wake-on-LAN. Blocking.
fn mac_addresses() -> Vec<String> {
    let Ok(networks) = sysinfo::Networks::new_with_refreshed_list() else {
        return Vec::new();
    };
    let mut found: Vec<String> = Vec::new();
    for (name, data) in &networks {
        let name = name.to_string_lossy().to_ascii_lowercase();
        let is_virtual = VIRTUAL_INTERFACE_PREFIXES
            .iter()
            .any(|prefix| name.starts_with(prefix))
            || name.contains("virtual")
            || name.contains("loopback");
        if is_virtual || !is_physical(&name) {
            continue;
        }
        let mac = data.mac_address().to_string();
        if patina_core::remote::parse_mac(&mac).is_some() && !found.contains(&mac) {
            found.push(mac);
        }
    }
    found.sort();
    found.truncate(patina_core::remote::MAX_MAC_ADDRESSES);
    found
}

/// Linux lists a device folder only for hardware adapters.
#[cfg(target_os = "linux")]
fn is_physical(name: &str) -> bool {
    Path::new("/sys/class/net")
        .join(name)
        .join("device")
        .exists()
}

#[cfg(not(target_os = "linux"))]
fn is_physical(_name: &str) -> bool {
    true
}

async fn device_report(state: &AppState) -> CommandResult<DeviceReport> {
    let folders = sqlx::query!(r#"SELECT id AS "id!", path FROM library_folders ORDER BY id"#)
        .fetch_all(&state.pool)
        .await?;
    let drives = tokio::task::spawn_blocking(move || {
        folders
            .into_iter()
            .take(MAX_DRIVES)
            .map(|folder| {
                let path = Path::new(&folder.path);
                DriveReport {
                    id: format!("{DRIVE_ID_PREFIX}{}", folder.id),
                    label: folder_label(path),
                    free_bytes: free_bytes(path),
                }
            })
            .collect()
    })
    .await?;
    let mac_addresses = tokio::task::spawn_blocking(mac_addresses).await?;
    Ok(DeviceReport {
        name: crate::saves::device_name(),
        platform: platform(),
        drives,
        mac_addresses,
    })
}

/// Tells the Depot about this PC; nothing to do without one.
pub async fn report_device(state: &AppState) -> CommandResult<()> {
    let client = match crate::depot::client(state).await {
        Ok(client) => client,
        Err(error) if error.code == ErrorCode::NotLinked => return Ok(()),
        Err(error) => return Err(error),
    };
    client.report_device(&device_report(state).await?).await
}

fn folder_id(drive_id: &str) -> Option<i64> {
    drive_id.strip_prefix(DRIVE_ID_PREFIX)?.parse().ok()
}

fn short_error(text: &str) -> String {
    text.chars()
        .filter(|character| !character.is_control())
        .take(MAX_REMOTE_ERROR_CHARACTERS)
        .collect()
}

/// Queues what the person's other devices asked this PC to install, and
/// stops local downloads they cancelled.
pub async fn take_queue(state: &AppState) -> CommandResult<()> {
    let client = match crate::depot::client(state).await {
        Ok(client) => client,
        Err(error) if error.code == ErrorCode::NotLinked => return Ok(()),
        Err(error) => return Err(error),
    };
    let profile_id = state.profile_id();
    let queue = client.remote_queue().await?;
    for install in &queue {
        let is_taken = sqlx::query_scalar!(
            r#"SELECT EXISTS (SELECT 1 FROM remote_install_downloads WHERE profile_id = ? AND remote_id = ?)
               AS "is_taken!: bool""#,
            profile_id,
            install.id
        )
        .fetch_one(&state.pool)
        .await?;
        if is_taken {
            continue;
        }
        let update = match start(state, install).await {
            Ok(download_id) => {
                sqlx::query!(
                    "INSERT INTO remote_install_downloads (profile_id, remote_id, download_id) VALUES (?, ?, ?)",
                    profile_id,
                    install.id,
                    download_id
                )
                .execute(&state.pool)
                .await?;
                RemoteInstallUpdate {
                    state: RemoteInstallState::Downloading,
                    progress_bytes: 0,
                    total_bytes: install.total_bytes,
                    error: None,
                }
            }
            Err(error) => RemoteInstallUpdate {
                state: RemoteInstallState::Failed,
                progress_bytes: 0,
                total_bytes: install.total_bytes,
                error: Some(short_error(&error.detail)),
            },
        };
        client.update_remote_install(install.id, &update).await?;
    }
    // Installs the person cancelled are no longer in the queue.
    let taken = sqlx::query!(
        "SELECT remote_id, download_id FROM remote_install_downloads WHERE profile_id = ?",
        profile_id
    )
    .fetch_all(&state.pool)
    .await?;
    for link in taken {
        if queue.iter().any(|install| install.id == link.remote_id) {
            continue;
        }
        if let Err(error) = crate::downloads::cancel(state, link.download_id).await
            && error.code != ErrorCode::NotFound
        {
            tracing::warn!(?error, "could not stop a cancelled remote install");
        }
        forget(state, link.remote_id).await?;
    }
    Ok(())
}

async fn start(state: &AppState, install: &RemoteInstall) -> CommandResult<i64> {
    let folder = folder_id(&install.drive_id)
        .ok_or_else(|| crate::error::CommandError::not_found("library folder"))?;
    let item = crate::downloads::enqueue(state, &install.game_id, Some(folder), false).await?;
    Ok(item.id)
}

async fn forget(state: &AppState, remote_id: i64) -> CommandResult<()> {
    let profile_id = state.profile_id();
    sqlx::query!(
        "DELETE FROM remote_install_downloads WHERE profile_id = ? AND remote_id = ?",
        profile_id,
        remote_id
    )
    .execute(&state.pool)
    .await?;
    Ok(())
}

fn remote_state(status: DownloadStatus) -> RemoteInstallState {
    match status {
        DownloadStatus::Completed => RemoteInstallState::Installed,
        DownloadStatus::Failed => RemoteInstallState::Failed,
        DownloadStatus::Cancelled => RemoteInstallState::Cancelled,
        DownloadStatus::Queued
        | DownloadStatus::Downloading
        | DownloadStatus::Paused
        | DownloadStatus::Verifying
        | DownloadStatus::Installing => RemoteInstallState::Downloading,
    }
}

/// Reports each remote install's download back to the Depot.
async fn report_progress(state: &AppState) -> CommandResult<()> {
    let profile_id = state.profile_id();
    let links = sqlx::query!(
        r#"SELECT r.remote_id, d.status AS "status?", d.total_bytes AS "total_bytes?",
                  d.downloaded_bytes AS "downloaded_bytes?", d.error
           FROM remote_install_downloads r LEFT JOIN downloads d ON d.id = r.download_id
           WHERE r.profile_id = ?"#,
        profile_id
    )
    .fetch_all(&state.pool)
    .await?;
    if links.is_empty() {
        return Ok(());
    }
    let client = crate::depot::client(state).await?;
    for link in links {
        // A download cleared from the list is gone: it no longer runs.
        let next = link
            .status
            .as_deref()
            .map_or(RemoteInstallState::Cancelled, |status| {
                remote_state(DownloadStatus::parse(status))
            });
        let total_bytes = link.total_bytes.unwrap_or(0).max(0);
        let update = RemoteInstallUpdate {
            state: next,
            progress_bytes: link.downloaded_bytes.unwrap_or(0).clamp(0, total_bytes),
            total_bytes,
            error: link
                .error
                .as_deref()
                .map(short_error)
                .filter(|error| !error.is_empty()),
        };
        match client.update_remote_install(link.remote_id, &update).await {
            Ok(()) => {}
            // Cancelled or cleared on the Depot: stop reporting it.
            Err(error) if matches!(error.code, ErrorCode::NotFound | ErrorCode::InvalidInput) => {}
            Err(error) => return Err(error),
        }
        if next.is_final() {
            forget(state, link.remote_id).await?;
        }
    }
    Ok(())
}

/// Reports progress of running remote installs while Patina runs.
pub async fn run(app: AppHandle) {
    let mut interval = tokio::time::interval(REPORT_INTERVAL);
    loop {
        interval.tick().await;
        let state = app.state::<AppState>();
        if let Err(error) = report_progress(&state).await
            && error.code != ErrorCode::NotLinked
        {
            tracing::debug!(?error, "could not report remote install progress");
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn labels_never_carry_the_full_path() {
        assert_eq!(folder_label(Path::new("/home/someone/Games")), "Games");
        assert_eq!(folder_label(Path::new("/")), "/");
        assert_eq!(folder_id("f12"), Some(12));
        assert_eq!(folder_id("12"), None);
    }

    #[test]
    fn every_download_state_maps_to_a_remote_one() {
        assert_eq!(
            remote_state(DownloadStatus::Paused),
            RemoteInstallState::Downloading
        );
        assert_eq!(
            remote_state(DownloadStatus::Completed),
            RemoteInstallState::Installed
        );
        assert_eq!(
            remote_state(DownloadStatus::Cancelled),
            RemoteInstallState::Cancelled
        );
    }
}
