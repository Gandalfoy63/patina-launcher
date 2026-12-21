//! Install layout, one folder per emulator under the launcher's data folder:
//!
//! ```text
//! <emulators>/<id>/install.json   version and program path
//! <emulators>/<id>/app/           the program, replaced on update
//! <emulators>/<id>/data/          settings, keys, firmware, BIOS (Ryubing, PCSX2)
//! <emulators>/<id>/user/          the same for Eden on Linux
//! ```
//!
//! An update unpacks into `staging/` and swaps it in, so a failed update never
//! breaks the working copy.

use std::io::Read;
use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};

use crate::archive::{find_file, mark_executable, unpack_7z, unpack_zip};
use crate::registry::{DataLayout, EmulatorInfo, Package, PackageKind};
use crate::{EmulatorError, Os, Result, io_error};

const RECORD_FILE: &str = "install.json";
const APP_DIR: &str = "app";
const STAGING_DIR: &str = "staging";
const PREVIOUS_DIR: &str = "app.previous";
/// Eden's portable folder name.
const EDEN_USER_DIR: &str = "user";

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct InstallRecord {
    pub version: String,
    /// Relative to the emulator folder, with `/` separators.
    pub executable: String,
    /// Unix seconds.
    pub installed_at: i64,
}

impl InstallRecord {
    pub fn executable_path(&self, root: &Path) -> PathBuf {
        root.join(Path::new(&self.executable))
    }
}

pub fn read_record(root: &Path) -> Option<InstallRecord> {
    let text = std::fs::read_to_string(root.join(RECORD_FILE)).ok()?;
    serde_json::from_str(&text).ok()
}

/// Where the emulator keeps its settings and system files.
pub fn data_dir(
    emulator: &EmulatorInfo,
    os: Os,
    root: &Path,
    record: Option<&InstallRecord>,
) -> PathBuf {
    match emulator.data_layout {
        DataLayout::PortableUserFolder => match (os, record) {
            // Windows Eden looks next to its executable.
            (Os::Windows, Some(record)) => record
                .executable_path(root)
                .parent()
                .map(|folder| folder.join(EDEN_USER_DIR))
                .unwrap_or_else(|| root.join(EDEN_USER_DIR)),
            // Linux Eden looks in the working directory, which Patina sets to `root`.
            _ => root.join(EDEN_USER_DIR),
        },
        DataLayout::RootDataArgument
        | DataLayout::DataPathArgument
        | DataLayout::RetroArchConfig => root.join("data"),
    }
}

/// A downloaded release file and what it must match before it is installed.
pub struct Downloaded<'a> {
    pub path: &'a Path,
    pub asset_name: &'a str,
    pub version: &'a str,
    pub size: u64,
    /// Lowercase hex, when the host publishes one.
    pub sha256: Option<&'a str>,
}

/// Checks `downloaded` against the published size and checksum, installs it
/// into `root`, and writes the install record.
pub fn finish_install(
    emulator: &EmulatorInfo,
    package: &Package,
    os: Os,
    download: &Downloaded<'_>,
    root: &Path,
    now: i64,
) -> Result<InstallRecord> {
    verify(download)?;
    let downloaded = download.path;

    let staging = root.join(STAGING_DIR);
    remove_dir_if_present(&staging)?;
    std::fs::create_dir_all(&staging).map_err(io_error(&staging))?;

    let program_in_staging = match package.kind {
        PackageKind::AppImage => {
            let name = crate::archive::safe_relative_path(download.asset_name)?;
            let target = staging.join(name);
            move_file(downloaded, &target)?;
            mark_executable(&target)?;
            target
        }
        PackageKind::Zip | PackageKind::SevenZip => {
            if package.kind == PackageKind::Zip {
                unpack_zip(downloaded, &staging)?;
            } else {
                unpack_7z(downloaded, &staging)?;
            }
            find_file(&staging, package.executable)
                .ok_or_else(|| EmulatorError::ExecutableMissing(package.executable.to_owned()))?
        }
    };
    let relative = program_in_staging
        .strip_prefix(&staging)
        .expect("the program was found inside staging")
        .to_owned();

    let previous = read_record(root);
    if emulator.data_layout == DataLayout::PortableUserFolder && os == Os::Windows {
        carry_over_user_folder(root, previous.as_ref(), &program_in_staging)?;
    }
    swap_into_place(root, &staging)?;

    let record = InstallRecord {
        version: download.version.to_owned(),
        executable: Path::new(APP_DIR)
            .join(relative)
            .to_string_lossy()
            .replace('\\', "/"),
        installed_at: now,
    };
    let text = serde_json::to_string_pretty(&record).expect("the record always serializes");
    let record_path = root.join(RECORD_FILE);
    std::fs::write(&record_path, text).map_err(io_error(&record_path))?;
    Ok(record)
}

fn verify(download: &Downloaded<'_>) -> Result<()> {
    let path = download.path;
    let size = std::fs::metadata(path).map_err(io_error(path))?.len();
    if size != download.size {
        return Err(EmulatorError::SizeMismatch);
    }
    let Some(sha256) = download.sha256 else {
        return Ok(());
    };
    let mut file = std::fs::File::open(path).map_err(io_error(path))?;
    let mut hasher = Sha256::new();
    let mut buffer = vec![0_u8; 256 * 1024];
    loop {
        let read = file.read(&mut buffer).map_err(io_error(path))?;
        if read == 0 {
            break;
        }
        hasher.update(&buffer[..read]);
    }
    let actual: String = hasher
        .finalize()
        .iter()
        .map(|byte| format!("{byte:02x}"))
        .collect();
    if actual != sha256.to_ascii_lowercase() {
        return Err(EmulatorError::ChecksumMismatch);
    }
    Ok(())
}

/// Moves Eden's Windows `user` folder from the old program folder to the new one.
fn carry_over_user_folder(
    root: &Path,
    previous: Option<&InstallRecord>,
    new_program: &Path,
) -> Result<()> {
    let Some(previous) = previous else {
        return Ok(());
    };
    let old_user = previous
        .executable_path(root)
        .parent()
        .map(|folder| folder.join(EDEN_USER_DIR));
    let (Some(old_user), Some(new_folder)) = (old_user, new_program.parent()) else {
        return Ok(());
    };
    if old_user.is_dir() {
        let new_user = new_folder.join(EDEN_USER_DIR);
        std::fs::rename(&old_user, &new_user).map_err(io_error(&old_user))?;
    }
    Ok(())
}

fn swap_into_place(root: &Path, staging: &Path) -> Result<()> {
    let app = root.join(APP_DIR);
    let previous = root.join(PREVIOUS_DIR);
    remove_dir_if_present(&previous)?;
    if app.exists() {
        std::fs::rename(&app, &previous).map_err(io_error(&app))?;
    }
    if let Err(source) = std::fs::rename(staging, &app) {
        // Put the old copy back so the emulator keeps working.
        if previous.exists() {
            let _ = std::fs::rename(&previous, &app);
        }
        return Err(EmulatorError::Io { path: app, source });
    }
    remove_dir_if_present(&previous)
}

fn move_file(from: &Path, to: &Path) -> Result<()> {
    if std::fs::rename(from, to).is_ok() {
        return Ok(());
    }
    // Different file systems: copy, then remove the download.
    std::fs::copy(from, to).map_err(io_error(to))?;
    std::fs::remove_file(from).map_err(io_error(from))
}

fn remove_dir_if_present(path: &Path) -> Result<()> {
    match std::fs::remove_dir_all(path) {
        Ok(()) => Ok(()),
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => Ok(()),
        Err(source) => Err(EmulatorError::Io {
            path: path.to_owned(),
            source,
        }),
    }
}

/// Removes everything Patina installed for an emulator, data included.
pub fn uninstall(root: &Path) -> Result<()> {
    remove_dir_if_present(root)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::archive::tests::write_zip;
    use crate::registry::find;

    fn sha256_hex(data: &[u8]) -> String {
        Sha256::digest(data)
            .iter()
            .map(|byte| format!("{byte:02x}"))
            .collect()
    }

    #[test]
    fn installs_an_appimage_with_a_checksum() {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path().join("pcsx2");
        let download = dir.path().join("download.partial");
        std::fs::write(&download, b"appimage").unwrap();
        let emulator = find("pcsx2").unwrap();
        let package = emulator.packages_for(Os::Linux).next().unwrap();
        let checksum = sha256_hex(b"appimage");
        let downloaded = Downloaded {
            path: &download,
            asset_name: "pcsx2-v2.8.2-linux-appimage-x64-Qt.AppImage",
            version: "2.8.2",
            size: 8,
            sha256: Some(&checksum),
        };
        let record = finish_install(emulator, package, Os::Linux, &downloaded, &root, 100).unwrap();
        assert_eq!(
            record.executable,
            "app/pcsx2-v2.8.2-linux-appimage-x64-Qt.AppImage"
        );
        assert!(record.executable_path(&root).is_file());
        assert_eq!(read_record(&root), Some(record));
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            let mode =
                std::fs::metadata(root.join("app/pcsx2-v2.8.2-linux-appimage-x64-Qt.AppImage"))
                    .unwrap()
                    .permissions()
                    .mode();
            assert_ne!(mode & 0o111, 0);
        }
    }

    #[test]
    fn refuses_a_checksum_or_size_mismatch_and_keeps_the_old_copy() {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path().join("pcsx2");
        std::fs::create_dir_all(root.join("app")).unwrap();
        std::fs::write(root.join("app/old"), b"old").unwrap();
        let download = dir.path().join("download.partial");
        std::fs::write(&download, b"tampered").unwrap();
        let emulator = find("pcsx2").unwrap();
        let package = emulator.packages_for(Os::Linux).next().unwrap();
        let wrong = sha256_hex(b"original");
        let install = |size: u64, sha256: Option<&str>| {
            let downloaded = Downloaded {
                path: &download,
                asset_name: "a.AppImage",
                version: "1",
                size,
                sha256,
            };
            finish_install(emulator, package, Os::Linux, &downloaded, &root, 1)
        };
        assert!(matches!(
            install(8, Some(&wrong)),
            Err(EmulatorError::ChecksumMismatch)
        ));
        assert!(matches!(install(9, None), Err(EmulatorError::SizeMismatch)));
        assert!(root.join("app/old").is_file());
    }

    #[test]
    fn updates_eden_on_windows_without_losing_its_user_folder() {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path().join("eden");
        let emulator = find("eden").unwrap();
        let package = emulator.packages_for(Os::Windows).next().unwrap();

        let first = dir.path().join("first.zip");
        write_zip(&first, &[("eden.exe", b"v1")]);
        let size = std::fs::metadata(&first).unwrap().len();
        let downloaded = Downloaded {
            path: &first,
            asset_name: "first.zip",
            version: "0.2.0",
            size,
            sha256: None,
        };
        let record = finish_install(emulator, package, Os::Windows, &downloaded, &root, 1).unwrap();
        let user = data_dir(emulator, Os::Windows, &root, Some(&record));
        assert_eq!(user, root.join("app/user"));
        std::fs::create_dir_all(user.join("keys")).unwrap();
        std::fs::write(user.join("keys/marker"), b"kept").unwrap();

        let second = dir.path().join("second.zip");
        write_zip(&second, &[("Eden/eden.exe", b"v2")]);
        let size = std::fs::metadata(&second).unwrap().len();
        let downloaded = Downloaded {
            path: &second,
            asset_name: "second.zip",
            version: "0.2.1",
            size,
            sha256: None,
        };
        let record = finish_install(emulator, package, Os::Windows, &downloaded, &root, 2).unwrap();
        assert_eq!(record.executable, "app/Eden/eden.exe");
        let user = data_dir(emulator, Os::Windows, &root, Some(&record));
        assert_eq!(std::fs::read(user.join("keys/marker")).unwrap(), b"kept");
        assert!(!root.join(PREVIOUS_DIR).exists());
        assert!(!root.join(STAGING_DIR).exists());
    }

    #[test]
    fn reports_a_missing_program() {
        let dir = tempfile::tempdir().unwrap();
        let emulator = find("ryubing").unwrap();
        let package = emulator.packages_for(Os::Windows).next().unwrap();
        let archive = dir.path().join("a.zip");
        write_zip(&archive, &[("readme.txt", b"no program here")]);
        let size = std::fs::metadata(&archive).unwrap().len();
        let downloaded = Downloaded {
            path: &archive,
            asset_name: "a.zip",
            version: "1",
            size,
            sha256: None,
        };
        let result = finish_install(
            emulator,
            package,
            Os::Windows,
            &downloaded,
            &dir.path().join("r"),
            1,
        );
        assert!(matches!(result, Err(EmulatorError::ExecutableMissing(_))));
    }

    #[test]
    fn data_folders_follow_each_layout() {
        let root = Path::new("/emu");
        assert_eq!(
            data_dir(find("eden").unwrap(), Os::Linux, root, None),
            root.join("user")
        );
        assert_eq!(
            data_dir(find("ryubing").unwrap(), Os::Linux, root, None),
            root.join("data")
        );
        assert_eq!(
            data_dir(find("pcsx2").unwrap(), Os::Windows, root, None),
            root.join("data")
        );
    }
}
