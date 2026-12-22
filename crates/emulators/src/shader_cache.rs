//! Shader caches people share (section 8.14), so a game skips the stutter of
//! its first play. Patina shares a game's cache folder as a zip and installs
//! one the same way, backing up the local cache first.
//!
//! Eden and Citron keep yuzu's per-game folder `<user>/shader/<title id>`:
//! its transferable caches (`vulkan.bin`, `opengl.bin`) work on any GPU, the
//! `*_pipelines.bin` files only with the driver that built them, so those are
//! left out and the shared cache is portable. Ryubing keeps
//! `<data>/games/<title id>/cache/shader`, shared whole and marked as
//! specific to the GPU family. Other emulators keep no per-game cache.

use std::fs::File;
use std::io::Write;
use std::path::{Path, PathBuf};

use crate::registry::EmulatorInfo;
use crate::{EmulatorError, Result, io_error};

/// Larger than any shader cache; stops archive bombs.
pub const MAX_UNPACKED_BYTES: u64 = 8 * 1024 * 1024 * 1024;
/// Backups of replaced caches kept per game.
const BACKUPS_KEPT: usize = 3;
const DRIVER_SPECIFIC_SUFFIX: &str = "_pipelines.bin";
const INCOMING_SUFFIX: &str = "patina-incoming";

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CacheLocation {
    pub folder: PathBuf,
    /// The cache only works with the GPU family that built it.
    pub is_gpu_specific: bool,
}

fn is_title_id(serial: &str) -> bool {
    serial.len() == 16
        && serial
            .chars()
            .all(|character| character.is_ascii_hexdigit())
}

/// `parent/name`, or the existing folder whose name matches it in any case.
fn folder_in(parent: &Path, name: &str) -> PathBuf {
    std::fs::read_dir(parent)
        .ok()
        .and_then(|entries| {
            entries.filter_map(|entry| entry.ok()).find(|entry| {
                entry
                    .file_name()
                    .to_string_lossy()
                    .eq_ignore_ascii_case(name)
                    && entry.file_type().is_ok_and(|kind| kind.is_dir())
            })
        })
        .map(|entry| entry.path())
        .unwrap_or_else(|| parent.join(name))
}

/// Where Patina's copy of `emulator` keeps `serial`'s shader cache.
pub fn location(emulator: &EmulatorInfo, data_dir: &Path, serial: &str) -> Option<CacheLocation> {
    if !is_title_id(serial) {
        return None;
    }
    let title = serial.to_ascii_lowercase();
    match emulator.id {
        "eden" | "citron" => Some(CacheLocation {
            folder: folder_in(&data_dir.join("shader"), &title),
            is_gpu_specific: false,
        }),
        "ryubing" => {
            let game = folder_in(&data_dir.join("games"), &title);
            Some(CacheLocation {
                folder: game.join("cache").join("shader"),
                is_gpu_specific: true,
            })
        }
        _ => None,
    }
}

fn is_shared(location: &CacheLocation, name: &str) -> bool {
    location.is_gpu_specific || !name.to_ascii_lowercase().ends_with(DRIVER_SPECIFIC_SUFFIX)
}

/// The files that would be shared, relative with `/`, and their total size.
/// Links are skipped.
pub fn shared_files(location: &CacheLocation) -> Result<(Vec<(String, PathBuf)>, u64)> {
    let mut files = Vec::new();
    let mut total: u64 = 0;
    if !location.folder.is_dir() {
        return Ok((files, 0));
    }
    for entry in walkdir::WalkDir::new(&location.folder).follow_links(false) {
        let entry = entry.map_err(|error| EmulatorError::Archive(error.to_string()))?;
        if !entry.file_type().is_file() {
            continue;
        }
        let Ok(relative) = entry.path().strip_prefix(&location.folder) else {
            continue;
        };
        let name = relative
            .components()
            .map(|part| part.as_os_str().to_string_lossy())
            .collect::<Vec<_>>()
            .join("/");
        if !is_shared(location, &name) {
            continue;
        }
        let size = entry
            .metadata()
            .map_err(|error| EmulatorError::Archive(error.to_string()))?
            .len();
        total = total.saturating_add(size);
        files.push((name, entry.path().to_path_buf()));
    }
    files.sort();
    Ok((files, total))
}

/// Zips the shared files into `out` and returns the zip's size and BLAKE3.
pub fn pack(location: &CacheLocation, out: &Path) -> Result<(u64, String)> {
    let (files, _) = shared_files(location)?;
    if files.is_empty() {
        return Err(EmulatorError::WrongFile("shader cache with files in it"));
    }
    let partial = out.with_extension("partial");
    let written = (|| -> Result<()> {
        let file = File::create(&partial).map_err(io_error(&partial))?;
        let mut writer = zip::ZipWriter::new(file);
        let options = zip::write::SimpleFileOptions::default()
            .compression_method(zip::CompressionMethod::Deflated)
            .unix_permissions(0o644);
        for (name, path) in &files {
            writer
                .start_file(name.as_str(), options)
                .map_err(|error| EmulatorError::Archive(error.to_string()))?;
            let mut source = File::open(path).map_err(io_error(path))?;
            std::io::copy(&mut source, &mut writer).map_err(io_error(path))?;
        }
        let mut file = writer
            .finish()
            .map_err(|error| EmulatorError::Archive(error.to_string()))?;
        file.flush().map_err(io_error(&partial))?;
        Ok(())
    })();
    if let Err(error) = written {
        let _ = std::fs::remove_file(&partial);
        return Err(error);
    }
    std::fs::rename(&partial, out).map_err(io_error(out))?;
    let checksum = blake3_file(out)?;
    let size = std::fs::metadata(out).map_err(io_error(out))?.len();
    Ok((size, checksum))
}

/// The BLAKE3 sum of a file, as lowercase hex.
pub fn blake3_file(path: &Path) -> Result<String> {
    let mut file = File::open(path).map_err(io_error(path))?;
    let mut hasher = blake3::Hasher::new();
    std::io::copy(&mut file, &mut hasher).map_err(io_error(path))?;
    Ok(hasher.finalize().to_hex().to_string())
}

/// Shader caches are data: nothing unpacked keeps an executable bit.
fn clear_executable_bits(folder: &Path) -> Result<()> {
    #[cfg(unix)]
    for entry in walkdir::WalkDir::new(folder).follow_links(false) {
        use std::os::unix::fs::PermissionsExt;
        let entry = entry.map_err(|error| EmulatorError::Archive(error.to_string()))?;
        if entry.file_type().is_file() {
            let permissions = std::fs::Permissions::from_mode(0o644);
            std::fs::set_permissions(entry.path(), permissions).map_err(io_error(entry.path()))?;
        }
    }
    #[cfg(not(unix))]
    let _ = folder;
    Ok(())
}

fn sibling(folder: &Path, suffix: &str) -> PathBuf {
    let mut name = folder.file_name().unwrap_or_default().to_os_string();
    name.push(".");
    name.push(suffix);
    folder.with_file_name(name)
}

/// Replaces the local cache with `archive`, after checking its BLAKE3
/// matches `checksum`. The local cache moves to `backups/<now>` first.
pub fn install(
    location: &CacheLocation,
    archive: &Path,
    checksum: &str,
    backups: &Path,
    now: i64,
) -> Result<()> {
    if blake3_file(archive)? != checksum {
        return Err(EmulatorError::ChecksumMismatch);
    }
    let incoming = sibling(&location.folder, INCOMING_SUFFIX);
    remove_dir_if_present(&incoming)?;
    std::fs::create_dir_all(&incoming).map_err(io_error(&incoming))?;
    let unpacked = crate::archive::unpack_zip_capped(archive, &incoming, MAX_UNPACKED_BYTES)
        .and_then(|()| clear_executable_bits(&incoming));
    if let Err(error) = unpacked {
        let _ = std::fs::remove_dir_all(&incoming);
        return Err(error);
    }
    if location.folder.exists() {
        std::fs::create_dir_all(backups).map_err(io_error(backups))?;
        let backup = backups.join(now.to_string());
        remove_dir_if_present(&backup)?;
        std::fs::rename(&location.folder, &backup).map_err(io_error(&backup))?;
        prune_backups(backups)?;
    }
    if let Some(parent) = location.folder.parent() {
        std::fs::create_dir_all(parent).map_err(io_error(parent))?;
    }
    std::fs::rename(&incoming, &location.folder).map_err(io_error(&location.folder))
}

/// Puts the newest backup back. Returns whether there was one.
pub fn restore_backup(location: &CacheLocation, backups: &Path) -> Result<bool> {
    let Some(newest) = backup_names(backups)?.pop() else {
        return Ok(false);
    };
    let backup = backups.join(newest.to_string());
    remove_dir_if_present(&location.folder)?;
    if let Some(parent) = location.folder.parent() {
        std::fs::create_dir_all(parent).map_err(io_error(parent))?;
    }
    std::fs::rename(&backup, &location.folder).map_err(io_error(&location.folder))?;
    Ok(true)
}

/// Whether a backup exists to go back to.
pub fn has_backup(backups: &Path) -> bool {
    backup_names(backups).is_ok_and(|names| !names.is_empty())
}

/// Backup folder names (Unix seconds), oldest first.
fn backup_names(backups: &Path) -> Result<Vec<i64>> {
    let entries = match std::fs::read_dir(backups) {
        Ok(entries) => entries,
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => return Ok(Vec::new()),
        Err(error) => return Err(io_error(backups)(error)),
    };
    let mut names: Vec<i64> = entries
        .filter_map(|entry| entry.ok())
        .filter_map(|entry| entry.file_name().to_str()?.parse().ok())
        .collect();
    names.sort_unstable();
    Ok(names)
}

fn prune_backups(backups: &Path) -> Result<()> {
    let names = backup_names(backups)?;
    let extra = names.len().saturating_sub(BACKUPS_KEPT);
    for name in &names[..extra] {
        remove_dir_if_present(&backups.join(name.to_string()))?;
    }
    Ok(())
}

fn remove_dir_if_present(path: &Path) -> Result<()> {
    match std::fs::remove_dir_all(path) {
        Ok(()) => Ok(()),
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => Ok(()),
        Err(error) => Err(io_error(path)(error)),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::registry;

    const TITLE: &str = "0100F2C0115B6000";

    fn write(path: &Path, bytes: &[u8]) {
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        std::fs::write(path, bytes).unwrap();
    }

    #[test]
    fn eden_shares_its_portable_cache_only() {
        let data = tempfile::tempdir().unwrap();
        let eden = registry::find("eden").unwrap();
        // Eden made the folder in lower case; the serial is upper case.
        let folder = data.path().join("shader").join(TITLE.to_ascii_lowercase());
        write(&folder.join("vulkan.bin"), b"guest shaders");
        write(&folder.join("vulkan_pipelines.bin"), b"driver pipelines");
        let location = location(eden, data.path(), TITLE).unwrap();
        assert_eq!(location.folder, folder);
        assert!(!location.is_gpu_specific);
        let (files, size) = shared_files(&location).unwrap();
        let names: Vec<&str> = files.iter().map(|(name, _)| name.as_str()).collect();
        assert_eq!(names, ["vulkan.bin"]);
        assert_eq!(size, 13);

        let ryubing = registry::find("ryubing").unwrap();
        assert!(location_of(ryubing, data.path()).is_gpu_specific);
        assert!(
            super::location(registry::find("pcsx2").unwrap(), data.path(), "SLUS-20312").is_none()
        );
    }

    fn location_of(emulator: &EmulatorInfo, data: &Path) -> CacheLocation {
        location(emulator, data, TITLE).unwrap()
    }

    #[test]
    fn a_cache_installs_after_a_backup_and_can_be_undone() {
        let source = tempfile::tempdir().unwrap();
        let target = tempfile::tempdir().unwrap();
        let eden = registry::find("eden").unwrap();
        let shared = location_of(eden, source.path());
        write(&shared.folder.join("vulkan.bin"), b"shared guest shaders");
        let archive = source.path().join("cache.zip");
        let (size, checksum) = pack(&shared, &archive).unwrap();
        assert!(size > 0);

        let local = location_of(eden, target.path());
        write(&local.folder.join("vulkan.bin"), b"my own shaders");
        let backups = target.path().join("backups");
        assert!(matches!(
            install(&local, &archive, &"0".repeat(64), &backups, 1),
            Err(EmulatorError::ChecksumMismatch)
        ));
        install(&local, &archive, &checksum, &backups, 1).unwrap();
        assert_eq!(
            std::fs::read(local.folder.join("vulkan.bin")).unwrap(),
            b"shared guest shaders"
        );
        assert!(has_backup(&backups));
        assert!(restore_backup(&local, &backups).unwrap());
        assert_eq!(
            std::fs::read(local.folder.join("vulkan.bin")).unwrap(),
            b"my own shaders"
        );
        assert!(!restore_backup(&local, &backups).unwrap());
    }

    #[test]
    fn unsafe_archives_are_refused_and_old_backups_pruned() {
        let target = tempfile::tempdir().unwrap();
        let eden = registry::find("eden").unwrap();
        let local = location_of(eden, target.path());
        let archive = target.path().join("evil.zip");
        crate::archive::tests::write_zip(&archive, &[("../escape.bin", b"x")]);
        let checksum = blake3_file(&archive).unwrap();
        let backups = target.path().join("backups");
        assert!(matches!(
            install(&local, &archive, &checksum, &backups, 1),
            Err(EmulatorError::UnsafeEntry(_))
        ));
        assert!(!target.path().join("escape.bin").exists());

        let good = target.path().join("good.zip");
        crate::archive::tests::write_zip(&good, &[("vulkan.bin", b"shaders")]);
        let checksum = blake3_file(&good).unwrap();
        for now in 1..=5 {
            write(&local.folder.join("vulkan.bin"), b"local");
            install(&local, &good, &checksum, &backups, now).unwrap();
        }
        assert_eq!(backup_names(&backups).unwrap(), [3, 4, 5]);
    }
}
