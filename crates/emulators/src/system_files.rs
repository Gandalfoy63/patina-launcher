//! System files an emulator needs: Switch keys and firmware, PlayStation 2 BIOS.
//!
//! They always come from a file the user picks (dumped from their own console)
//! or, later, from their linked Depot. Patina never downloads them from
//! anywhere else, and never logs their contents.

use std::io::Read;
use std::path::{Path, PathBuf};

use crate::registry::{EmulatorInfo, SystemFileKind};
use crate::{EmulatorError, Result, io_error};

const PROD_KEYS: &str = "prod.keys";
const TITLE_KEYS: &str = "title.keys";
/// A PlayStation 2 BIOS image is 4 MiB; some dumps carry a little extra.
const PS2_BIOS_MIN_BYTES: u64 = 4 * 1024 * 1024;
const PS2_BIOS_MAX_BYTES: u64 = 8 * 1024 * 1024;
/// Key files are small text files; anything bigger was picked by mistake.
const MAX_KEYS_BYTES: u64 = 1024 * 1024;
/// Firmware archives are a few hundred MiB.
const MAX_FIRMWARE_ENTRY_BYTES: u64 = 512 * 1024 * 1024;

/// The folder (firmware, BIOS) or file (keys) where `kind` lives for `emulator`.
pub fn location(emulator: &EmulatorInfo, kind: SystemFileKind, data_dir: &Path) -> PathBuf {
    match (emulator.id, kind) {
        ("ryubing", SystemFileKind::SwitchKeys) => data_dir.join("system").join(PROD_KEYS),
        ("ryubing", SystemFileKind::SwitchFirmware) => {
            data_dir.join("bis/system/Contents/registered")
        }
        (_, SystemFileKind::SwitchKeys) => data_dir.join("keys").join(PROD_KEYS),
        (_, SystemFileKind::SwitchFirmware) => data_dir.join("nand/system/Contents/registered"),
        (_, SystemFileKind::Ps2Bios) => data_dir.join("bios"),
    }
}

pub fn is_present(emulator: &EmulatorInfo, kind: SystemFileKind, data_dir: &Path) -> bool {
    let path = location(emulator, kind, data_dir);
    match kind {
        SystemFileKind::SwitchKeys => path.metadata().is_ok_and(|meta| meta.len() > 0),
        SystemFileKind::SwitchFirmware => std::fs::read_dir(&path).is_ok_and(|entries| {
            entries
                .filter_map(|entry| entry.ok())
                .any(|entry| entry.file_name().to_string_lossy().ends_with(".nca"))
        }),
        SystemFileKind::Ps2Bios => find_ps2_bios(&path).is_some(),
    }
}

/// The first file in `folder` with the size of a PlayStation 2 BIOS.
pub fn find_ps2_bios(folder: &Path) -> Option<String> {
    let mut names: Vec<String> = std::fs::read_dir(folder)
        .ok()?
        .filter_map(|entry| entry.ok())
        .filter(|entry| {
            entry
                .metadata()
                .is_ok_and(|meta| meta.is_file() && is_bios_size(meta.len()))
        })
        .map(|entry| entry.file_name().to_string_lossy().into_owned())
        .collect();
    names.sort();
    names.into_iter().next()
}

fn is_bios_size(bytes: u64) -> bool {
    (PS2_BIOS_MIN_BYTES..=PS2_BIOS_MAX_BYTES).contains(&bytes)
}

/// True when `text` looks like a Switch key file: `name = hex` lines.
pub fn looks_like_keys(text: &str) -> bool {
    let mut lines = text.lines().map(str::trim).filter(|line| !line.is_empty());
    let mut count = 0;
    let all_valid = lines.all(|line| {
        count += 1;
        let Some((name, value)) = line.split_once('=') else {
            return false;
        };
        let name = name.trim();
        let value = value.trim();
        !name.is_empty()
            && name
                .bytes()
                .all(|byte| byte.is_ascii_alphanumeric() || byte == b'_')
            && !value.is_empty()
            && value.bytes().all(|byte| byte.is_ascii_hexdigit())
    });
    all_valid && count > 0
}

/// Copies or unpacks the user's file into place for `emulator`.
pub fn import(
    emulator: &EmulatorInfo,
    kind: SystemFileKind,
    data_dir: &Path,
    source: &Path,
) -> Result<()> {
    match kind {
        SystemFileKind::SwitchKeys => import_keys(emulator, data_dir, source),
        SystemFileKind::SwitchFirmware => import_firmware(emulator, data_dir, source),
        SystemFileKind::Ps2Bios => import_bios(data_dir, source),
    }
}

fn import_keys(emulator: &EmulatorInfo, data_dir: &Path, source: &Path) -> Result<()> {
    let size = std::fs::metadata(source).map_err(io_error(source))?.len();
    if size > MAX_KEYS_BYTES {
        return Err(EmulatorError::WrongFile("key file"));
    }
    let text = std::fs::read_to_string(source).map_err(|_| EmulatorError::WrongFile("key file"))?;
    if !looks_like_keys(&text) {
        return Err(EmulatorError::WrongFile("key file"));
    }
    let prod = location(emulator, SystemFileKind::SwitchKeys, data_dir);
    // A title key file goes next to the product keys, under its own name.
    let is_title_keys = source
        .file_name()
        .is_some_and(|name| name.to_string_lossy().eq_ignore_ascii_case(TITLE_KEYS));
    let destination = if is_title_keys {
        prod.with_file_name(TITLE_KEYS)
    } else {
        prod
    };
    copy_into(source, &destination)
}

fn import_bios(data_dir: &Path, source: &Path) -> Result<()> {
    let size = std::fs::metadata(source).map_err(io_error(source))?.len();
    if !is_bios_size(size) {
        return Err(EmulatorError::WrongFile("PlayStation 2 BIOS"));
    }
    let name = source
        .file_name()
        .ok_or(EmulatorError::WrongFile("PlayStation 2 BIOS"))?;
    copy_into(source, &data_dir.join("bios").join(name))
}

/// Firmware comes as a zip of `.nca` files, or a folder of them. It is written
/// to a temporary folder first, then swapped in, so a bad archive leaves the
/// installed firmware alone.
fn import_firmware(emulator: &EmulatorInfo, data_dir: &Path, source: &Path) -> Result<()> {
    let registered = location(emulator, SystemFileKind::SwitchFirmware, data_dir);
    let temporary = registered.with_file_name("registered.importing");
    let _ = std::fs::remove_dir_all(&temporary);
    std::fs::create_dir_all(&temporary).map_err(io_error(&temporary))?;
    let is_ryubing = emulator.id == "ryubing";

    let mut count = 0;
    let mut store = |name: &str, reader: &mut dyn Read| -> Result<()> {
        let Some(nca_name) = nca_file_name(name) else {
            return Ok(());
        };
        // Ryubing keeps each NCA as `<name>.nca/00`; Eden keeps plain files.
        let destination = if is_ryubing {
            temporary.join(&nca_name).join("00")
        } else {
            temporary.join(&nca_name)
        };
        write_limited(reader, &destination, MAX_FIRMWARE_ENTRY_BYTES)?;
        count += 1;
        Ok(())
    };

    let result = if source.is_dir() {
        each_file_in_folder(source, &mut store)
    } else {
        each_file_in_zip(source, &mut store)
    };
    if let Err(error) = result {
        let _ = std::fs::remove_dir_all(&temporary);
        return Err(error);
    }
    if count == 0 {
        let _ = std::fs::remove_dir_all(&temporary);
        return Err(EmulatorError::WrongFile("Switch firmware archive"));
    }
    let _ = std::fs::remove_dir_all(&registered);
    std::fs::rename(&temporary, &registered).map_err(io_error(&registered))
}

/// `abc.cnmt.nca`, `folder/abc.nca` and Ryubing's `abc.nca/00` all become `abc.nca`,
/// the way Ryubing names them; other files are skipped.
fn nca_file_name(entry_name: &str) -> Option<String> {
    let normalized = entry_name.replace('\\', "/");
    let mut parts: Vec<&str> = normalized
        .split('/')
        .filter(|part| !part.is_empty())
        .collect();
    if parts.last() == Some(&"00") {
        parts.pop();
    }
    let name = parts.last()?;
    if !name.to_ascii_lowercase().ends_with(".nca") {
        return None;
    }
    let cleaned = name.replace(".cnmt", "");
    // A plain file name, never a path.
    crate::archive::safe_relative_path(&cleaned)
        .ok()
        .filter(|path| path.components().count() == 1)
        .map(|_| cleaned)
}

fn each_file_in_zip(
    path: &Path,
    visit: &mut dyn FnMut(&str, &mut dyn Read) -> Result<()>,
) -> Result<()> {
    let file = std::fs::File::open(path).map_err(io_error(path))?;
    let mut archive = zip::ZipArchive::new(file)
        .map_err(|_| EmulatorError::WrongFile("Switch firmware archive"))?;
    for index in 0..archive.len() {
        let mut entry = archive
            .by_index(index)
            .map_err(|error| EmulatorError::Archive(error.to_string()))?;
        if entry.is_dir() || entry.is_symlink() {
            continue;
        }
        let name = entry
            .name()
            .map_err(|error| EmulatorError::Archive(error.to_string()))?
            .into_owned();
        visit(&name, &mut entry)?;
    }
    Ok(())
}

fn each_file_in_folder(
    folder: &Path,
    visit: &mut dyn FnMut(&str, &mut dyn Read) -> Result<()>,
) -> Result<()> {
    for entry in walkdir::WalkDir::new(folder)
        .max_depth(3)
        .into_iter()
        .filter_map(|entry| entry.ok())
    {
        if !entry.file_type().is_file() {
            continue;
        }
        let relative = entry.path().strip_prefix(folder).unwrap_or(entry.path());
        let name = relative.to_string_lossy().into_owned();
        let mut file = std::fs::File::open(entry.path()).map_err(io_error(entry.path()))?;
        visit(&name, &mut file)?;
    }
    Ok(())
}

fn write_limited(reader: &mut dyn Read, destination: &Path, limit: u64) -> Result<()> {
    if let Some(parent) = destination.parent() {
        std::fs::create_dir_all(parent).map_err(io_error(parent))?;
    }
    let mut output = std::fs::File::create(destination).map_err(io_error(destination))?;
    let copied =
        std::io::copy(&mut reader.take(limit + 1), &mut output).map_err(io_error(destination))?;
    if copied > limit {
        return Err(EmulatorError::Archive(
            "a firmware file is too large".into(),
        ));
    }
    Ok(())
}

fn copy_into(source: &Path, destination: &Path) -> Result<()> {
    if let Some(parent) = destination.parent() {
        std::fs::create_dir_all(parent).map_err(io_error(parent))?;
    }
    std::fs::copy(source, destination).map_err(io_error(destination))?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::archive::tests::write_zip;
    use crate::registry::find;

    #[test]
    fn recognizes_key_files_by_shape() {
        assert!(looks_like_keys(
            "header_key = 00ff\n\nkey_area_key_application_00 = AbCd\n"
        ));
        assert!(!looks_like_keys(""));
        assert!(!looks_like_keys("not a key file"));
        assert!(!looks_like_keys("name = not-hex"));
    }

    #[test]
    fn names_firmware_files_like_ryubing() {
        assert_eq!(
            nca_file_name("Firmware/abc.cnmt.nca").as_deref(),
            Some("abc.nca")
        );
        assert_eq!(nca_file_name("abc.nca/00").as_deref(), Some("abc.nca"));
        assert_eq!(nca_file_name("def.nca").as_deref(), Some("def.nca"));
        assert_eq!(nca_file_name("readme.txt"), None);
        assert_eq!(
            nca_file_name("../escape.nca").as_deref(),
            Some("escape.nca")
        );
    }

    #[test]
    fn installs_firmware_in_each_layout() {
        let dir = tempfile::tempdir().unwrap();
        let archive = dir.path().join("firmware.zip");
        write_zip(
            &archive,
            &[
                ("a.cnmt.nca", b"meta"),
                ("b.nca", b"program"),
                ("notes.txt", b"skip"),
            ],
        );

        let eden = find("eden").unwrap();
        let eden_data = dir.path().join("eden");
        import(eden, SystemFileKind::SwitchFirmware, &eden_data, &archive).unwrap();
        let registered = eden_data.join("nand/system/Contents/registered");
        assert_eq!(std::fs::read(registered.join("b.nca")).unwrap(), b"program");
        assert!(registered.join("a.nca").is_file());
        assert!(!registered.join("notes.txt").exists());
        assert!(is_present(eden, SystemFileKind::SwitchFirmware, &eden_data));

        let ryubing = find("ryubing").unwrap();
        let ryubing_data = dir.path().join("ryubing");
        import(
            ryubing,
            SystemFileKind::SwitchFirmware,
            &ryubing_data,
            &archive,
        )
        .unwrap();
        let registered = ryubing_data.join("bis/system/Contents/registered");
        assert_eq!(
            std::fs::read(registered.join("b.nca/00")).unwrap(),
            b"program"
        );
        assert!(is_present(
            ryubing,
            SystemFileKind::SwitchFirmware,
            &ryubing_data
        ));
    }

    #[test]
    fn refuses_a_firmware_archive_without_nca_files_and_keeps_the_old_one() {
        let dir = tempfile::tempdir().unwrap();
        let eden = find("eden").unwrap();
        let data = dir.path().join("eden");
        let good = dir.path().join("good.zip");
        write_zip(&good, &[("a.nca", b"1")]);
        import(eden, SystemFileKind::SwitchFirmware, &data, &good).unwrap();

        let bad = dir.path().join("bad.zip");
        write_zip(&bad, &[("photo.jpg", b"x")]);
        assert!(matches!(
            import(eden, SystemFileKind::SwitchFirmware, &data, &bad),
            Err(EmulatorError::WrongFile(_))
        ));
        assert!(is_present(eden, SystemFileKind::SwitchFirmware, &data));
    }

    #[test]
    fn imports_a_bios_only_when_it_has_the_right_size() {
        let dir = tempfile::tempdir().unwrap();
        let pcsx2 = find("pcsx2").unwrap();
        let data = dir.path().join("pcsx2");
        let small = dir.path().join("small.bin");
        std::fs::write(&small, vec![0_u8; 1024]).unwrap();
        assert!(import(pcsx2, SystemFileKind::Ps2Bios, &data, &small).is_err());
        assert!(!is_present(pcsx2, SystemFileKind::Ps2Bios, &data));

        let bios = dir.path().join("scph-test.bin");
        std::fs::write(&bios, vec![0_u8; 4 * 1024 * 1024]).unwrap();
        import(pcsx2, SystemFileKind::Ps2Bios, &data, &bios).unwrap();
        assert_eq!(
            find_ps2_bios(&data.join("bios")).as_deref(),
            Some("scph-test.bin")
        );
    }

    #[test]
    fn keys_live_where_each_emulator_reads_them() {
        let data = Path::new("/d");
        assert_eq!(
            location(find("eden").unwrap(), SystemFileKind::SwitchKeys, data),
            data.join("keys/prod.keys")
        );
        assert_eq!(
            location(find("ryubing").unwrap(), SystemFileKind::SwitchKeys, data),
            data.join("system/prod.keys")
        );
    }
}
