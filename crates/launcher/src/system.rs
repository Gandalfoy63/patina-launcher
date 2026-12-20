//! What is on this computer: drives for library folders and installed stores.
//! Used by onboarding.

use std::path::{Path, PathBuf};

use patina_core::game::Store;
use patina_importers::LibrarySource;
use patina_importers::steam::SteamSource;
use sysinfo::Disks;

use crate::model::{DetectedStore, Drive, SystemScan};

/// Mount points that hold the OS, not games.
const SYSTEM_MOUNT_PREFIXES: &[&str] = &[
    "/boot",
    "/efi",
    "/var",
    "/snap",
    "/proc",
    "/sys",
    "/dev",
    "/run/user",
    "/tmp",
    "/nix",
];
const MIN_DRIVE_BYTES: u64 = 8 * 1024 * 1024 * 1024;
const LIBRARY_FOLDER_NAME: &str = "PatinaLibrary";

pub fn scan() -> SystemScan {
    let drives = drives();
    let suggested_library_path = suggest_library_path(&drives);
    SystemScan {
        drives,
        stores: detect_stores(),
        suggested_library_path,
    }
}

fn drives() -> Vec<Drive> {
    let Ok(disks) = Disks::new_with_refreshed_list() else {
        tracing::warn!("could not list drives");
        return Vec::new();
    };
    let mut drives: Vec<Drive> = disks
        .iter()
        .filter(|disk| disk.total_space() >= MIN_DRIVE_BYTES)
        .filter(|disk| {
            let mount = disk.mount_point().to_string_lossy();
            !SYSTEM_MOUNT_PREFIXES
                .iter()
                .any(|prefix| mount.starts_with(prefix))
        })
        .map(|disk| Drive {
            name: disk.name().to_string_lossy().into_owned(),
            mount_point: disk.mount_point().display().to_string(),
            total_bytes: i64::try_from(disk.total_space()).unwrap_or(i64::MAX),
            free_bytes: i64::try_from(disk.available_space()).unwrap_or(i64::MAX),
            is_removable: disk.is_removable(),
        })
        .collect();
    drives.sort_by(|left, right| left.mount_point.cmp(&right.mount_point));
    drives.dedup_by(|left, right| left.name == right.name && left.total_bytes == right.total_bytes);
    drives
}

/// The home folder when it is on the drive with the most free space,
/// otherwise a folder at the root of that drive.
fn suggest_library_path(drives: &[Drive]) -> Option<String> {
    let roomiest = drives
        .iter()
        .filter(|drive| !drive.is_removable)
        .max_by_key(|drive| drive.free_bytes)?;
    let home = dirs::home_dir();
    let base: PathBuf = match home {
        Some(home) if is_on_drive(&home, &roomiest.mount_point, drives) => home.join("Games"),
        _ => PathBuf::from(&roomiest.mount_point),
    };
    Some(base.join(LIBRARY_FOLDER_NAME).display().to_string())
}

/// True when `path`'s longest matching mount point is `mount_point`.
fn is_on_drive(path: &Path, mount_point: &str, drives: &[Drive]) -> bool {
    drives
        .iter()
        .filter(|drive| path.starts_with(&drive.mount_point))
        .max_by_key(|drive| drive.mount_point.len())
        .is_some_and(|drive| drive.mount_point == mount_point)
}

fn detect_stores() -> Vec<DetectedStore> {
    let mut stores = Vec::new();
    if let Some(steam) = SteamSource::detect() {
        let game_count = steam
            .scan()
            .ok()
            .map(|games| i32::try_from(games.len()).unwrap_or(i32::MAX));
        stores.push(DetectedStore {
            store: Store::Steam,
            location: steam.root().display().to_string(),
            game_count,
        });
    }
    let Some(home) = dirs::home_dir() else {
        return stores;
    };
    let config = dirs::config_dir().unwrap_or_else(|| home.join(".config"));
    let candidates: [(Store, PathBuf); 4] = [
        (Store::Gog, config.join("heroic/gog_store")),
        (Store::Epic, config.join("legendary")),
        (Store::Epic, config.join("heroic/legendaryConfig")),
        (Store::Itch, config.join("itch")),
    ];
    for (store, path) in candidates {
        if path.exists()
            && !stores
                .iter()
                .any(|known: &DetectedStore| known.store == store)
        {
            stores.push(DetectedStore {
                store,
                location: path.display().to_string(),
                game_count: None,
            });
        }
    }
    stores
}

#[cfg(test)]
mod tests {
    use super::*;

    fn drive(mount_point: &str, free_gb: i64, is_removable: bool) -> Drive {
        Drive {
            name: mount_point.to_owned(),
            mount_point: mount_point.to_owned(),
            total_bytes: 1_000_000_000_000,
            free_bytes: free_gb * 1_000_000_000,
            is_removable,
        }
    }

    #[test]
    fn picks_the_roomiest_fixed_drive() {
        let drives = [
            drive("/", 50, false),
            drive("/mnt/games", 900, false),
            drive("/run/media/usb", 2000, true),
        ];
        assert_eq!(
            suggest_library_path(&drives),
            Some("/mnt/games/PatinaLibrary".to_owned())
        );
    }

    #[test]
    fn nested_mount_points_belong_to_the_deepest_drive() {
        let drives = [drive("/", 50, false), drive("/home", 900, false)];
        assert!(is_on_drive(Path::new("/home/user"), "/home", &drives));
        assert!(!is_on_drive(Path::new("/home/user"), "/", &drives));
    }
}
