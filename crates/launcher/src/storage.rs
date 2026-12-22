//! Storage helpers (section 8.16): free space per drive once the download
//! queue finishes, so a download that would not fit is refused before it
//! starts.

use std::path::{Path, PathBuf};

use serde::Serialize;
use ts_rs::TS;

use crate::error::CommandResult;
use crate::state::AppState;

#[derive(Debug, Clone, Serialize, TS)]
#[ts(export)]
pub struct DriveForecast {
    /// Where the drive is mounted, such as `/` or `D:\`.
    pub mount_point: String,
    #[ts(type = "number")]
    pub free_bytes: i64,
    /// What the queued downloads on this drive still have to write.
    #[ts(type = "number")]
    pub queued_bytes: i64,
    /// Negative when the queue does not fit.
    #[ts(type = "number")]
    pub free_after_bytes: i64,
    pub is_solid_state: Option<bool>,
}

/// One mounted disk as Patina needs it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DiskInfo {
    pub mount_point: PathBuf,
    pub free_bytes: u64,
    pub is_solid_state: Option<bool>,
}

/// Every mounted disk. Blocking.
pub fn disks() -> Vec<DiskInfo> {
    let Ok(disks) = sysinfo::Disks::new_with_refreshed_list() else {
        return Vec::new();
    };
    disks
        .iter()
        .map(|disk| DiskInfo {
            mount_point: disk.mount_point().to_path_buf(),
            free_bytes: disk.available_space(),
            is_solid_state: match disk.kind() {
                sysinfo::DiskKind::SSD => Some(true),
                sysinfo::DiskKind::HDD => Some(false),
                sysinfo::DiskKind::Unknown(_) => None,
            },
        })
        .collect()
}

/// The disk holding `path`: the longest mount point it starts with.
pub fn disk_of<'a>(disks: &'a [DiskInfo], path: &Path) -> Option<&'a DiskInfo> {
    disks
        .iter()
        .filter(|disk| path.starts_with(&disk.mount_point))
        .max_by_key(|disk| disk.mount_point.as_os_str().len())
}

/// Downloads that still take space as they progress.
async fn pending_downloads(state: &AppState) -> CommandResult<Vec<PendingBytes>> {
    let rows = sqlx::query!(
        "SELECT target_folder, total_bytes, downloaded_bytes FROM downloads
         WHERE status IN ('queued', 'downloading', 'paused', 'verifying', 'installing')"
    )
    .fetch_all(&state.pool)
    .await?;
    Ok(rows
        .into_iter()
        .map(|row| {
            PendingBytes(
                PathBuf::from(row.target_folder),
                u64::try_from(row.total_bytes - row.downloaded_bytes).unwrap_or(0),
            )
        })
        .collect())
}

/// What the queue still has to write on the disk holding `path`.
pub fn queued_on(disks: &[DiskInfo], pending: &[PendingBytes], path: &Path) -> u64 {
    let Some(disk) = disk_of(disks, path) else {
        return 0;
    };
    pending
        .iter()
        .filter(|item| disk_of(disks, &item.0).is_some_and(|other| other == disk))
        .map(|item| item.1)
        .sum()
}

/// A download's target folder and the bytes it still has to write.
pub struct PendingBytes(pub PathBuf, pub u64);

/// Free bytes on the disk holding `folder` once the queue has finished.
pub async fn free_after_queue(state: &AppState, folder: &Path) -> CommandResult<Option<i64>> {
    let pending = pending_downloads(state).await?;
    let folder = folder.to_path_buf();
    Ok(tokio::task::spawn_blocking(move || {
        let disks = disks();
        let disk = disk_of(&disks, &folder)?;
        let queued = queued_on(&disks, &pending, &folder);
        Some(
            i64::try_from(disk.free_bytes).unwrap_or(i64::MAX)
                - i64::try_from(queued).unwrap_or(i64::MAX),
        )
    })
    .await?)
}

/// Every disk holding a library folder or a queued download.
pub async fn forecast(state: &AppState) -> CommandResult<Vec<DriveForecast>> {
    let folders: Vec<PathBuf> = sqlx::query_scalar!("SELECT path FROM library_folders")
        .fetch_all(&state.pool)
        .await?
        .into_iter()
        .map(PathBuf::from)
        .collect();
    let pending = pending_downloads(state).await?;
    Ok(tokio::task::spawn_blocking(move || {
        let disks = disks();
        let mut used: Vec<&DiskInfo> = Vec::new();
        for path in folders.iter().chain(pending.iter().map(|item| &item.0)) {
            if let Some(disk) = disk_of(&disks, path)
                && !used.contains(&disk)
            {
                used.push(disk);
            }
        }
        used.into_iter()
            .map(|disk| {
                let queued = queued_on(&disks, &pending, &disk.mount_point);
                let free = i64::try_from(disk.free_bytes).unwrap_or(i64::MAX);
                let queued = i64::try_from(queued).unwrap_or(i64::MAX);
                DriveForecast {
                    mount_point: disk.mount_point.display().to_string(),
                    free_bytes: free,
                    queued_bytes: queued,
                    free_after_bytes: free - queued,
                    is_solid_state: disk.is_solid_state,
                }
            })
            .collect()
    })
    .await?)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn disk(mount: &str, free: u64) -> DiskInfo {
        DiskInfo {
            mount_point: PathBuf::from(mount),
            free_bytes: free,
            is_solid_state: None,
        }
    }

    #[test]
    fn queued_bytes_count_on_the_disk_that_holds_them() {
        let disks = [disk("/", 100), disk("/mnt/games", 1000)];
        let pending = [
            PendingBytes(PathBuf::from("/mnt/games/Library/pc/a"), 300),
            PendingBytes(PathBuf::from("/home/me/Games/b"), 40),
            PendingBytes(PathBuf::from("/mnt/games/Library/pc/c"), 200),
        ];
        assert_eq!(queued_on(&disks, &pending, Path::new("/mnt/games/x")), 500);
        assert_eq!(queued_on(&disks, &pending, Path::new("/home/me")), 40);
        assert_eq!(
            disk_of(&disks, Path::new("/mnt/gamesx/y")).map(|disk| disk.mount_point.clone()),
            Some(PathBuf::from("/")),
            "a mount point matches whole folder names only"
        );
    }
}
