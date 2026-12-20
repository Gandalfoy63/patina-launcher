//! Safe extraction of downloaded zip and 7z archives: no absolute paths, no
//! `..`, no links, and a cap on the unpacked size.

use std::fs::File;
use std::io::{Read, Write};
use std::path::{Component, Path, PathBuf};

use crate::{EmulatorError, Result, io_error};

/// More than any emulator build needs; stops archive bombs.
pub const MAX_UNPACKED_BYTES: u64 = 4 * 1024 * 1024 * 1024;

/// A relative path that stays inside the target folder, or an error.
pub fn safe_relative_path(name: &str) -> Result<PathBuf> {
    let normalized = name.replace('\\', "/");
    let path = Path::new(&normalized);
    let mut clean = PathBuf::new();
    for component in path.components() {
        match component {
            // A colon is a drive letter or an alternate data stream on Windows.
            Component::Normal(part) if part.to_string_lossy().contains(':') => {
                return Err(EmulatorError::UnsafeEntry(name.to_owned()));
            }
            Component::Normal(part) => clean.push(part),
            Component::CurDir => {}
            Component::ParentDir | Component::RootDir | Component::Prefix(_) => {
                return Err(EmulatorError::UnsafeEntry(name.to_owned()));
            }
        }
    }
    if clean.as_os_str().is_empty() {
        return Err(EmulatorError::UnsafeEntry(name.to_owned()));
    }
    Ok(clean)
}

/// Unpacks a zip archive into `target`, which must exist.
pub fn unpack_zip(archive_path: &Path, target: &Path) -> Result<()> {
    let file = File::open(archive_path).map_err(io_error(archive_path))?;
    let mut archive =
        zip::ZipArchive::new(file).map_err(|error| EmulatorError::Archive(error.to_string()))?;
    let mut budget = MAX_UNPACKED_BYTES;
    for index in 0..archive.len() {
        let mut entry = archive
            .by_index(index)
            .map_err(|error| EmulatorError::Archive(error.to_string()))?;
        let name = entry
            .name()
            .map_err(|error| EmulatorError::Archive(error.to_string()))?
            .into_owned();
        if entry.is_symlink() {
            return Err(EmulatorError::UnsafeEntry(name));
        }
        let relative = safe_relative_path(&name)?;
        let destination = target.join(&relative);
        if entry.is_dir() {
            std::fs::create_dir_all(&destination).map_err(io_error(&destination))?;
            continue;
        }
        let is_executable = entry.unix_mode().is_some_and(|mode| mode & 0o111 != 0);
        write_entry(&mut entry, &destination, &mut budget)?;
        if is_executable {
            mark_executable(&destination)?;
        }
    }
    Ok(())
}

/// Unpacks a 7z archive into `target`, which must exist.
pub fn unpack_7z(archive_path: &Path, target: &Path) -> Result<()> {
    let mut reader =
        sevenz_rust2::ArchiveReader::open(archive_path, sevenz_rust2::Password::empty())
            .map_err(|error| EmulatorError::Archive(error.to_string()))?;
    let mut budget = MAX_UNPACKED_BYTES;
    let mut failure: Option<EmulatorError> = None;
    reader
        .for_each_entries(|entry, data| {
            let result = (|| {
                let relative = safe_relative_path(entry.name())?;
                let destination = target.join(relative);
                if entry.is_directory() {
                    return std::fs::create_dir_all(&destination).map_err(io_error(&destination));
                }
                if !entry.has_stream() {
                    return Ok(());
                }
                write_entry(data, &destination, &mut budget)
            })();
            match result {
                Ok(()) => Ok(true),
                Err(error) => {
                    failure = Some(error);
                    Ok(false)
                }
            }
        })
        .map_err(|error| EmulatorError::Archive(error.to_string()))?;
    match failure {
        Some(error) => Err(error),
        None => Ok(()),
    }
}

fn write_entry(reader: &mut dyn Read, destination: &Path, budget: &mut u64) -> Result<()> {
    if let Some(parent) = destination.parent() {
        std::fs::create_dir_all(parent).map_err(io_error(parent))?;
    }
    let mut output = File::create(destination).map_err(io_error(destination))?;
    let mut buffer = vec![0_u8; 64 * 1024];
    loop {
        let read = reader.read(&mut buffer).map_err(io_error(destination))?;
        if read == 0 {
            break;
        }
        let read_bytes = read as u64;
        if read_bytes > *budget {
            return Err(EmulatorError::Archive(
                "unpacked size is over the limit".into(),
            ));
        }
        *budget -= read_bytes;
        output
            .write_all(&buffer[..read])
            .map_err(io_error(destination))?;
    }
    Ok(())
}

/// Sets the executable bits on Unix; nothing to do on Windows.
pub fn mark_executable(path: &Path) -> Result<()> {
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        let mut permissions = std::fs::metadata(path)
            .map_err(io_error(path))?
            .permissions();
        permissions.set_mode(permissions.mode() | 0o755);
        std::fs::set_permissions(path, permissions).map_err(io_error(path))?;
    }
    #[cfg(not(unix))]
    let _ = path;
    Ok(())
}

/// Finds a file named `name` (case-insensitive) at most three folders deep.
pub fn find_file(root: &Path, name: &str) -> Option<PathBuf> {
    walkdir::WalkDir::new(root)
        .max_depth(3)
        .into_iter()
        .filter_map(|entry| entry.ok())
        .find(|entry| {
            entry.file_type().is_file()
                && entry
                    .file_name()
                    .to_string_lossy()
                    .eq_ignore_ascii_case(name)
        })
        .map(|entry| entry.into_path())
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;
    use zip::write::SimpleFileOptions;

    pub(crate) fn write_zip(path: &Path, files: &[(&str, &[u8])]) {
        let mut writer = zip::ZipWriter::new(File::create(path).unwrap());
        let options =
            SimpleFileOptions::default().compression_method(zip::CompressionMethod::Deflated);
        for (name, data) in files {
            writer.start_file(*name, options).unwrap();
            writer.write_all(data).unwrap();
        }
        writer.finish().unwrap();
    }

    #[test]
    fn rejects_paths_that_leave_the_folder() {
        for name in [
            "../x",
            "/etc/passwd",
            "a/../../b",
            "C:\\Windows\\x",
            "\\\\server\\x",
            ".",
            "",
        ] {
            assert!(safe_relative_path(name).is_err(), "{name}");
        }
        assert_eq!(
            safe_relative_path("a/./b\\c.exe").unwrap(),
            Path::new("a/b/c.exe")
        );
    }

    #[test]
    fn unpacks_a_zip_and_finds_the_program() {
        let dir = tempfile::tempdir().unwrap();
        let archive = dir.path().join("emu.zip");
        write_zip(
            &archive,
            &[
                ("publish/Ryujinx.exe", b"program"),
                ("publish/lib/a.dll", b"lib"),
            ],
        );
        let target = dir.path().join("out");
        std::fs::create_dir(&target).unwrap();
        unpack_zip(&archive, &target).unwrap();
        let program = find_file(&target, "ryujinx.exe").unwrap();
        assert_eq!(std::fs::read(program).unwrap(), b"program");
    }

    #[test]
    fn refuses_a_zip_that_escapes() {
        let dir = tempfile::tempdir().unwrap();
        let archive = dir.path().join("evil.zip");
        write_zip(&archive, &[("ok.txt", b"1"), ("../escaped.txt", b"2")]);
        let target = dir.path().join("out");
        std::fs::create_dir(&target).unwrap();
        assert!(matches!(
            unpack_zip(&archive, &target),
            Err(EmulatorError::UnsafeEntry(_))
        ));
        assert!(!dir.path().join("escaped.txt").exists());
    }
}
