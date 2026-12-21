//! Creates the library layout (`<library>/<platform>/<format>/`) ahead of
//! time, so the user has a ready place to drop each console's files.

use std::io::ErrorKind;
use std::path::Path;

use patina_core::platform::{PLATFORMS, Platform};
use serde::Serialize;
use ts_rs::TS;

#[derive(Debug, Clone, Serialize, TS)]
#[ts(export)]
pub struct PlatformFolderPreset {
    pub platform: Platform,
    pub folder: String,
    pub formats: Vec<String>,
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, TS)]
#[ts(export)]
pub struct PlatformFoldersReport {
    pub created: u32,
    pub existing: u32,
    /// Paths, relative to the library folder, taken by a file.
    pub blocked: Vec<String>,
}

/// Consoles that have files to sort: emulated and with known formats.
pub fn presets() -> Vec<PlatformFolderPreset> {
    PLATFORMS
        .iter()
        .filter(|info| info.is_emulated && !info.formats.is_empty())
        .map(|info| PlatformFolderPreset {
            platform: info.platform,
            folder: info.folder.to_owned(),
            formats: info
                .formats
                .iter()
                .map(|format| (*format).to_owned())
                .collect(),
        })
        .collect()
}

pub fn is_preset(platform: Platform) -> bool {
    let info = platform.info();
    info.is_emulated && !info.formats.is_empty()
}

/// Creates the folders that are missing. Never touches existing files or
/// folders; a file in the way is reported and its subfolders skipped.
pub fn create(
    root: &Path,
    platforms: &[Platform],
    with_formats: bool,
) -> std::io::Result<PlatformFoldersReport> {
    let mut report = PlatformFoldersReport::default();
    for platform in platforms {
        let info = platform.info();
        let platform_dir = root.join(info.folder);
        if !make_dir(&platform_dir, info.folder, &mut report)? || !with_formats {
            continue;
        }
        for format in info.formats {
            let relative = format!("{}/{format}", info.folder);
            make_dir(&platform_dir.join(format), &relative, &mut report)?;
        }
    }
    Ok(report)
}

/// Returns whether `path` is a folder afterwards.
fn make_dir(
    path: &Path,
    relative: &str,
    report: &mut PlatformFoldersReport,
) -> std::io::Result<bool> {
    match std::fs::create_dir(path) {
        Ok(()) => {
            report.created += 1;
            Ok(true)
        }
        Err(error) if error.kind() == ErrorKind::AlreadyExists => {
            if path.is_dir() {
                report.existing += 1;
                Ok(true)
            } else {
                report.blocked.push(relative.to_owned());
                Ok(false)
            }
        }
        Err(error) => Err(error),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn presets_leave_out_pc_and_consoles_without_formats() {
        let platforms: Vec<Platform> = presets().iter().map(|preset| preset.platform).collect();
        assert!(platforms.contains(&Platform::Ps2));
        assert!(platforms.contains(&Platform::Switch));
        assert!(!platforms.contains(&Platform::Pc));
        assert!(!platforms.contains(&Platform::Ps5));
        assert!(!platforms.contains(&Platform::XboxSeries));
        assert!(platforms.iter().all(|platform| is_preset(*platform)));
    }

    #[test]
    fn creates_platform_and_format_folders_once() {
        let library = tempfile::tempdir().unwrap();
        let first = create(library.path(), &[Platform::Ps2, Platform::Gba], true).unwrap();
        assert_eq!(first.created, 2 + 3 + 1);
        assert_eq!(first.existing, 0);
        assert!(library.path().join("ps2/iso").is_dir());
        assert!(library.path().join("ps2/chd").is_dir());
        assert!(library.path().join("gba/gba").is_dir());

        let again = create(library.path(), &[Platform::Ps2, Platform::Gba], true).unwrap();
        assert_eq!(again.created, 0);
        assert_eq!(again.existing, 6);
    }

    #[test]
    fn platform_folders_only_when_formats_are_off() {
        let library = tempfile::tempdir().unwrap();
        let report = create(library.path(), &[Platform::Switch], false).unwrap();
        assert_eq!(report.created, 1);
        assert!(library.path().join("switch").is_dir());
        assert!(!library.path().join("switch/nsp").exists());
    }

    #[test]
    fn a_file_in_the_way_is_reported_and_kept() {
        let library = tempfile::tempdir().unwrap();
        std::fs::write(library.path().join("ps2"), b"not a folder").unwrap();
        std::fs::create_dir(library.path().join("gba")).unwrap();
        std::fs::write(library.path().join("gba/gba"), b"also not a folder").unwrap();

        let report = create(library.path(), &[Platform::Ps2, Platform::Gba], true).unwrap();
        assert_eq!(report.blocked, vec!["ps2".to_owned(), "gba/gba".to_owned()]);
        assert_eq!(report.existing, 1);
        assert_eq!(report.created, 0);
        assert_eq!(
            std::fs::read(library.path().join("ps2")).unwrap(),
            b"not a folder"
        );
    }

    #[test]
    fn a_missing_library_folder_is_an_error() {
        let library = tempfile::tempdir().unwrap();
        let gone = library.path().join("unplugged");
        assert!(create(&gone, &[Platform::Ps2], true).is_err());
        assert!(!gone.exists());
    }
}
