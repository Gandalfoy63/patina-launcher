//! Safe extraction of downloaded zip and 7z archives: no absolute paths, no
//! `..`, no links, and a cap on the unpacked size.

use std::path::{Path, PathBuf};

use crate::{EmulatorError, Result};

use patina_importers::archive::{self as shared, ArchiveError};

/// More than any emulator build needs; stops archive bombs.
pub const MAX_UNPACKED_BYTES: u64 = 4 * 1024 * 1024 * 1024;

impl From<ArchiveError> for EmulatorError {
    fn from(error: ArchiveError) -> Self {
        match error {
            ArchiveError::Io { path, source } => Self::Io { path, source },
            ArchiveError::UnsafeEntry(name) => Self::UnsafeEntry(name),
            ArchiveError::Unreadable(reason) => Self::Archive(reason),
            ArchiveError::TooLarge => Self::Archive("unpacked size is over the limit".into()),
        }
    }
}

/// A relative path that stays inside the target folder, or an error.
pub fn safe_relative_path(name: &str) -> Result<PathBuf> {
    Ok(shared::safe_relative_path(name)?)
}

/// Unpacks a zip archive into `target`, which must exist.
pub fn unpack_zip(archive_path: &Path, target: &Path) -> Result<()> {
    unpack_zip_capped(archive_path, target, MAX_UNPACKED_BYTES)
}

/// Unpacks a zip archive into `target` with its own unpacked size limit.
pub fn unpack_zip_capped(archive_path: &Path, target: &Path, max_bytes: u64) -> Result<()> {
    Ok(shared::unpack_zip(archive_path, target, max_bytes)?)
}

/// Unpacks a 7z archive into `target`, which must exist.
pub fn unpack_7z(archive_path: &Path, target: &Path) -> Result<()> {
    Ok(shared::unpack_7z(archive_path, target, MAX_UNPACKED_BYTES)?)
}

/// Sets the executable bits on Unix; nothing to do on Windows.
pub fn mark_executable(path: &Path) -> Result<()> {
    Ok(shared::mark_executable(path)?)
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
    use std::fs::File;
    use std::io::Write;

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
    fn reports_an_escaping_entry_as_unsafe() {
        let dir = tempfile::tempdir().unwrap();
        let archive = dir.path().join("evil.zip");
        write_zip(&archive, &[("../escaped.txt", b"2")]);
        let target = dir.path().join("out");
        std::fs::create_dir(&target).unwrap();
        assert!(matches!(
            unpack_zip(&archive, &target),
            Err(EmulatorError::UnsafeEntry(_))
        ));
    }
}
