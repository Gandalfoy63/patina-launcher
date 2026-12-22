//! Storage helpers (section 8.16): free space per drive once the download
//! queue finishes, so a download that would not fit is refused before it
//! starts.

use std::path::{Path, PathBuf};

use serde::Serialize;
use ts_rs::TS;

use crate::error::{CommandError, CommandResult, ErrorCode};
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

/// Bytes in every regular file below `folder`, links not followed. Blocking.
pub fn folder_size(folder: &Path) -> u64 {
    walkdir::WalkDir::new(folder)
        .follow_links(false)
        .into_iter()
        .filter_map(Result::ok)
        .filter(|entry| entry.file_type().is_file())
        .filter_map(|entry| entry.metadata().ok())
        .map(|metadata| metadata.len())
        .sum()
}

/// Copies `from` into the new folder `to`, file by file, then checks every
/// file the game's manifest has a BLAKE3 checksum for, and every other
/// file's size. Symbolic links are copied as links only when they are
/// relative and stay inside the game (Linux games ship some); anything else
/// stops the copy. Blocking.
pub fn copy_verified(from: &Path, to: &Path) -> CommandResult<()> {
    if to.exists() {
        return Err(CommandError::new(
            ErrorCode::InvalidInput,
            "a folder is already there",
        ));
    }
    for entry in walkdir::WalkDir::new(from).follow_links(false) {
        let entry =
            entry.map_err(|error| CommandError::new(ErrorCode::Storage, error.to_string()))?;
        let relative = entry
            .path()
            .strip_prefix(from)
            .expect("walkdir stays below its root");
        let target = to.join(relative);
        let kind = entry.file_type();
        if kind.is_dir() {
            std::fs::create_dir_all(&target)?;
        } else if kind.is_file() {
            std::fs::copy(entry.path(), &target)?;
            let (source_size, copied_size) = (
                entry.metadata().map_err(std::io::Error::from)?.len(),
                std::fs::metadata(&target)?.len(),
            );
            if source_size != copied_size {
                return Err(copy_mismatch());
            }
        } else if kind.is_symlink() {
            copy_link(from, entry.path(), to)?;
        }
    }
    verify_checksums(to)
}

fn copy_mismatch() -> CommandError {
    CommandError::new(
        ErrorCode::ChecksumMismatch,
        "a copied file does not match the original",
    )
}

/// A link's path and target, both relative to `root`, when it is relative
/// and stays inside `root`.
pub fn inside_link(root: &Path, link: &Path) -> CommandResult<Option<(String, String)>> {
    let pointed = std::fs::read_link(link)?;
    let Ok(relative) = link.strip_prefix(root) else {
        return Ok(None);
    };
    let resolved = relative
        .parent()
        .unwrap_or_else(|| Path::new(""))
        .join(&pointed);
    let is_inside = pointed.is_relative()
        && patina_core::manifest::is_contained_relative_path(&resolved.to_string_lossy());
    Ok(is_inside.then(|| {
        (
            relative.to_string_lossy().replace('\\', "/"),
            pointed.to_string_lossy().replace('\\', "/"),
        )
    }))
}

fn outside_link() -> CommandError {
    CommandError::new(
        ErrorCode::InvalidInput,
        "the game has a link that points outside its folder",
    )
}

/// Recreates a link `inside_link` accepted, below `root`.
#[cfg(unix)]
pub fn make_link(root: &Path, link: &str, target: &str) -> CommandResult<()> {
    let resolved = Path::new(link)
        .parent()
        .unwrap_or_else(|| Path::new(""))
        .join(target);
    let is_inside = patina_core::manifest::is_contained_relative_path(link)
        && !Path::new(target).is_absolute()
        && patina_core::manifest::is_contained_relative_path(&resolved.to_string_lossy());
    if !is_inside {
        return Err(outside_link());
    }
    let path = root.join(link);
    if let Some(parent) = path.parent() {
        std::fs::create_dir_all(parent)?;
    }
    std::os::unix::fs::symlink(target, path)?;
    Ok(())
}

#[cfg(not(unix))]
pub fn make_link(_root: &Path, _link: &str, _target: &str) -> CommandResult<()> {
    Err(CommandError::new(
        ErrorCode::InvalidInput,
        "the game has a link Patina cannot copy",
    ))
}

fn copy_link(root: &Path, link: &Path, target_root: &Path) -> CommandResult<()> {
    let (relative, pointed) = inside_link(root, link)?.ok_or_else(outside_link)?;
    make_link(target_root, &relative, &pointed)
}

/// Every file the manifest in `game_dir` lists a BLAKE3 checksum for still
/// matches it. Blocking.
pub fn verify_checksums(game_dir: &Path) -> CommandResult<()> {
    let manifest_path = game_dir
        .join(patina_core::manifest::MANIFEST_DIR)
        .join(patina_core::manifest::MANIFEST_FILE);
    let text = std::fs::read_to_string(manifest_path)?;
    let manifest = patina_core::manifest::GameManifest::parse(&text).map_err(|_| {
        CommandError::new(ErrorCode::InvalidInput, "the game's manifest is not valid")
    })?;
    for (relative, checksum) in &manifest.checksums {
        let Some(expected) = checksum.strip_prefix("blake3:") else {
            continue;
        };
        if !patina_core::manifest::is_contained_relative_path(relative) {
            return Err(CommandError::new(
                ErrorCode::InvalidInput,
                "the game's manifest lists a file outside its folder",
            ));
        }
        let actual = crate::downloads::blake3_file(&game_dir.join(relative))?;
        if !actual.eq_ignore_ascii_case(expected) {
            return Err(copy_mismatch());
        }
    }
    Ok(())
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
