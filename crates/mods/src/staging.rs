//! Unpacks a mod archive into its own folder under the staging root, laid
//! out like the game folder, so the overlay can stack it on the game.

use std::path::{Path, PathBuf};

use crate::{ModError, Result, io_error};

/// Mods larger than this unpacked are refused: it stops archive bombs.
pub const MAX_UNPACKED_BYTES: u64 = 64 * 1024 * 1024 * 1024;
/// Wrapper folders stripped from the top of an archive, such as
/// `ModName/atmosphere/contents/<title id>/romfs`.
const MAX_WRAPPER_DEPTH: usize = 5;
/// Folders that are part of the layout a game or emulator reads: never
/// stripped as wrappers.
const LAYOUT_FOLDERS: [&str; 7] = [
    "romfs",
    "exefs",
    "cheats",
    "exefs_patches",
    "data",
    "replacements",
    "textures",
];

/// A mod unpacked into the staging root.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct StagedMod {
    pub folder: PathBuf,
    /// Paths relative to the folder, with `/` separators, sorted.
    pub files: Vec<String>,
    pub size_bytes: u64,
}

fn unpack(archive: &Path, target: &Path) -> Result<()> {
    let extension = archive
        .extension()
        .map(|extension| extension.to_string_lossy().to_ascii_lowercase());
    match extension.as_deref() {
        Some("zip") => patina_importers::archive::unpack_zip(archive, target, MAX_UNPACKED_BYTES)?,
        Some("7z") => patina_importers::archive::unpack_7z(archive, target, MAX_UNPACKED_BYTES)?,
        _ => return Err(ModError::UnsupportedArchive),
    }
    Ok(())
}

/// The folder whose contents are the mod: below wrapper folders that hold
/// one folder and nothing else.
fn content_root(unpacked: &Path) -> Result<PathBuf> {
    let mut root = unpacked.to_path_buf();
    for _ in 0..MAX_WRAPPER_DEPTH {
        let entries: Vec<_> = std::fs::read_dir(&root)
            .map_err(io_error(&root))?
            .collect::<std::io::Result<_>>()
            .map_err(io_error(&root))?;
        let [only] = entries.as_slice() else {
            break;
        };
        let is_layout_folder = LAYOUT_FOLDERS
            .iter()
            .any(|name| only.file_name().eq_ignore_ascii_case(name));
        if is_layout_folder || !only.file_type().map_err(io_error(only.path()))?.is_dir() {
            break;
        }
        root = only.path();
    }
    Ok(root)
}

/// Every file below `folder`, relative, with `/` separators, and their size.
pub fn list_files(folder: &Path) -> Result<(Vec<String>, u64)> {
    let mut files = Vec::new();
    let mut size_bytes = 0;
    for entry in walkdir::WalkDir::new(folder).follow_links(false) {
        let entry = entry.map_err(|error| ModError::Io {
            path: folder.to_path_buf(),
            source: error.into(),
        })?;
        if !entry.file_type().is_file() {
            continue;
        }
        let relative = entry
            .path()
            .strip_prefix(folder)
            .unwrap_or(entry.path())
            .components()
            .map(|component| component.as_os_str().to_string_lossy())
            .collect::<Vec<_>>()
            .join("/");
        size_bytes += entry.metadata().map(|metadata| metadata.len()).unwrap_or(0);
        files.push(relative);
    }
    files.sort();
    Ok((files, size_bytes))
}

/// Unpacks `archive` into `staging_root/name`, replacing an earlier copy.
/// With `subfolder`, the files go below that folder of the game (for games
/// that load mods from `Data` or `Mods`). Blocking: run it off the async runtime.
pub fn stage(
    archive: &Path,
    staging_root: &Path,
    name: &str,
    subfolder: Option<&Path>,
) -> Result<StagedMod> {
    let partial = staging_root.join(format!(".partial-{name}"));
    if partial.exists() {
        std::fs::remove_dir_all(&partial).map_err(io_error(&partial))?;
    }
    std::fs::create_dir_all(&partial).map_err(io_error(&partial))?;
    let staged = stage_into(archive, &partial, staging_root, name, subfolder);
    if partial.exists() {
        std::fs::remove_dir_all(&partial).map_err(io_error(&partial))?;
    }
    staged
}

fn stage_into(
    archive: &Path,
    partial: &Path,
    staging_root: &Path,
    name: &str,
    subfolder: Option<&Path>,
) -> Result<StagedMod> {
    let unpacked = partial.join("unpacked");
    std::fs::create_dir_all(&unpacked).map_err(io_error(&unpacked))?;
    unpack(archive, &unpacked)?;
    let content = content_root(&unpacked)?;

    let built = partial.join("built");
    let destination = match subfolder {
        Some(subfolder) => built.join(patina_importers::archive::safe_relative_path(
            &subfolder.to_string_lossy(),
        )?),
        None => built.clone(),
    };
    if let Some(parent) = destination.parent() {
        std::fs::create_dir_all(parent).map_err(io_error(parent))?;
    }
    std::fs::rename(&content, &destination).map_err(io_error(&content))?;

    let (files, size_bytes) = list_files(&built)?;
    if files.is_empty() {
        return Err(ModError::Empty);
    }
    let folder = staging_root.join(name);
    if folder.exists() {
        std::fs::remove_dir_all(&folder).map_err(io_error(&folder))?;
    }
    std::fs::rename(&built, &folder).map_err(io_error(&built))?;
    Ok(StagedMod {
        folder,
        files,
        size_bytes,
    })
}

/// Writes text files, such as a modpack's config files, as a staged mod
/// in `staging_root/name`, replacing an earlier copy. Paths are relative
/// with `/` separators and must stay inside. Blocking.
pub fn stage_files(
    staging_root: &Path,
    name: &str,
    files: &[(String, String)],
) -> Result<StagedMod> {
    if files.is_empty() {
        return Err(ModError::Empty);
    }
    let partial = staging_root.join(format!(".partial-{name}"));
    if partial.exists() {
        std::fs::remove_dir_all(&partial).map_err(io_error(&partial))?;
    }
    for (relative, content) in files {
        let path = partial.join(patina_importers::archive::safe_relative_path(relative)?);
        if let Some(parent) = path.parent() {
            std::fs::create_dir_all(parent).map_err(io_error(parent))?;
        }
        std::fs::write(&path, content).map_err(io_error(&path))?;
    }
    let (staged_files, size_bytes) = list_files(&partial)?;
    let folder = staging_root.join(name);
    if folder.exists() {
        std::fs::remove_dir_all(&folder).map_err(io_error(&folder))?;
    }
    std::fs::rename(&partial, &folder).map_err(io_error(&partial))?;
    Ok(StagedMod {
        folder,
        files: staged_files,
        size_bytes,
    })
}

#[cfg(test)]
mod tests {
    use std::io::Write;

    use super::*;

    fn zip_with(path: &Path, entries: &[(&str, &[u8])]) {
        let file = std::fs::File::create(path).unwrap();
        let mut writer = zip::ZipWriter::new(file);
        for (name, bytes) in entries {
            writer
                .start_file(*name, zip::write::SimpleFileOptions::default())
                .unwrap();
            writer.write_all(bytes).unwrap();
        }
        writer.finish().unwrap();
    }

    #[test]
    fn strips_wrapper_folders_and_lists_files() {
        let temp = tempfile::tempdir().unwrap();
        let archive = temp.path().join("mod.zip");
        zip_with(
            &archive,
            &[
                ("Cool Mod/textures/rock.dds", b"rock"),
                ("Cool Mod/readme.txt", b"hi"),
            ],
        );
        let staging = temp.path().join("staging");
        let staged = stage(&archive, &staging, "7", None).unwrap();
        assert_eq!(staged.folder, staging.join("7"));
        assert_eq!(staged.files, ["readme.txt", "textures/rock.dds"]);
        assert_eq!(staged.size_bytes, 6);
        assert!(!staging.join(".partial-7").exists());
    }

    #[test]
    fn keeps_folders_games_and_emulators_read() {
        let temp = tempfile::tempdir().unwrap();
        let archive = temp.path().join("mod.zip");
        zip_with(
            &archive,
            &[(
                "HD Mod/atmosphere/contents/0100ABCD00000000/romfs/a.bin",
                b"a",
            )],
        );
        let staged = stage(&archive, &temp.path().join("staging"), "1", None).unwrap();
        assert_eq!(staged.files, ["romfs/a.bin"]);

        let archive = temp.path().join("skyrim.zip");
        zip_with(&archive, &[("Data/plugin.esp", b"esp")]);
        let staged = stage(&archive, &temp.path().join("staging"), "2", None).unwrap();
        assert_eq!(staged.files, ["Data/plugin.esp"]);
    }

    #[test]
    fn writes_config_files_inside_the_mod_only() {
        let temp = tempfile::tempdir().unwrap();
        let files = [("Data/settings.ini".to_owned(), "a=1".to_owned())];
        let staged = stage_files(temp.path(), "9", &files).unwrap();
        assert_eq!(staged.files, ["Data/settings.ini"]);
        let escaping = [("../outside.ini".to_owned(), "x".to_owned())];
        assert!(stage_files(temp.path(), "10", &escaping).is_err());
        assert!(!temp.path().join("outside.ini").exists());
    }

    #[test]
    fn puts_files_below_a_subfolder() {
        let temp = tempfile::tempdir().unwrap();
        let archive = temp.path().join("mod.zip");
        zip_with(&archive, &[("plugin.esp", b"esp")]);
        let staged = stage(&archive, temp.path(), "3", Some(Path::new("Data"))).unwrap();
        assert_eq!(staged.files, ["Data/plugin.esp"]);
    }

    #[test]
    fn refuses_escaping_entries_and_unknown_formats() {
        let temp = tempfile::tempdir().unwrap();
        let archive = temp.path().join("evil.zip");
        zip_with(&archive, &[("../../outside.txt", b"x")]);
        assert!(stage(&archive, &temp.path().join("staging"), "1", None).is_err());
        assert!(!temp.path().join("outside.txt").exists());
        let rar = temp.path().join("mod.rar");
        std::fs::write(&rar, b"Rar!").unwrap();
        assert!(matches!(
            stage(&rar, temp.path(), "2", None),
            Err(ModError::UnsupportedArchive)
        ));
        assert!(stage(&archive, temp.path(), "4", Some(Path::new("../x"))).is_err());
    }
}
