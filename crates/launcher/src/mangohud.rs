//! MangoHud on Linux (section 8.14): the frame rate overlay and the frame
//! log behind session reports. A system copy is used when there is one.
//! Otherwise Patina keeps its own copy of the official release in
//! `tools/mangohud`: only its libraries and Vulkan layer files are taken
//! from the archive, and nothing from it is run at install. The layer is
//! loaded through the Vulkan loader's search path and the OpenGL shim
//! through `LD_PRELOAD`, for games Patina starts only.

use std::io::Read;
use std::path::{Path, PathBuf};

use serde::Serialize;
use sha2::{Digest, Sha256};
use ts_rs::TS;

use crate::error::{CommandError, CommandResult, ErrorCode};
use crate::system_profile::HudPreset;

pub const VERSION: &str = "0.8.4";
const ARCHIVE_URL: &str = "https://github.com/flightlessmango/MangoHud/releases/download/v0.8.4/MangoHud-0.8.4.r0.g992103e.tar.gz";
/// From the release's asset digest, checked against the downloaded file.
const ARCHIVE_SHA256: &str = "aa0b2a009552f5e7c50baabf361267a79ea5e5c0fea440786f3b202d51f57753";
const MAX_ARCHIVE_BYTES: u64 = 64 * 1024 * 1024;
const MAX_FILE_BYTES: u64 = 64 * 1024 * 1024;
const PACKAGE_NAME: &str = "MangoHud/MangoHud-package.tar";
const LIBRARIES: [&str; 3] = [
    "libMangoHud.so",
    "libMangoHud_opengl.so",
    "libMangoHud_shim.so",
];
const LIBRARY_FOLDERS: [&str; 2] = ["lib64", "lib32"];
/// (layer file, library folder it loads from).
const LAYERS: [(&str, &str); 2] = [
    ("MangoHud.x86_64.json", "lib64"),
    ("MangoHud.x86.json", "lib32"),
];
const LAYER_NAMES: &str = "VK_LAYER_MANGOHUD_overlay_*";
const VERSION_FILE: &str = "version";
const SYSTEM_LAYER_FOLDERS: [&str; 2] = [
    "/usr/share/vulkan/implicit_layer.d",
    "/etc/vulkan/implicit_layer.d",
];
const SYSTEM_SHIMS: [&str; 7] = [
    "/usr/lib/mangohud/lib64/libMangoHud_shim.so",
    "/usr/lib/mangohud/lib32/libMangoHud_shim.so",
    "/usr/lib/mangohud/libMangoHud_shim.so",
    "/usr/lib32/mangohud/libMangoHud_shim.so",
    "/usr/lib64/mangohud/libMangoHud_shim.so",
    "/usr/lib/x86_64-linux-gnu/mangohud/libMangoHud_shim.so",
    "/usr/lib/i386-linux-gnu/mangohud/libMangoHud_shim.so",
];

#[derive(Debug, Clone, PartialEq, Eq, Serialize, TS)]
#[serde(rename_all = "snake_case", tag = "kind")]
#[ts(export, rename = "MangoHudCopy")]
pub enum Copy {
    /// Installed with the system's packages.
    System,
    /// Patina's own copy.
    Patina {
        version: String,
    },
    Missing,
}

pub fn tools_dir(data_dir: &Path) -> PathBuf {
    data_dir.join("tools").join("mangohud")
}

fn has_system_layer() -> bool {
    SYSTEM_LAYER_FOLDERS.iter().any(|folder| {
        std::fs::read_dir(folder).is_ok_and(|entries| {
            entries.filter_map(|entry| entry.ok()).any(|entry| {
                entry
                    .file_name()
                    .to_string_lossy()
                    .to_ascii_lowercase()
                    .starts_with("mangohud")
            })
        })
    })
}

/// Blocking: looks at a few files.
pub fn find(data_dir: &Path) -> Copy {
    if !cfg!(target_os = "linux") {
        return Copy::Missing;
    }
    if has_system_layer() {
        return Copy::System;
    }
    find_own(&tools_dir(data_dir))
}

/// Patina's copy in `dir`, when it is complete.
fn find_own(dir: &Path) -> Copy {
    let is_complete = LAYERS
        .iter()
        .all(|(layer, _)| dir.join("layers").join(layer).is_file());
    match std::fs::read_to_string(dir.join(VERSION_FILE)) {
        Ok(version) if is_complete => Copy::Patina {
            version: version.trim().to_owned(),
        },
        _ => Copy::Missing,
    }
}

fn append(existing: Option<std::ffi::OsString>, value: &str, separator: &str) -> String {
    match existing.map(|text| text.to_string_lossy().into_owned()) {
        Some(text) if !text.is_empty() => format!("{text}{separator}{value}"),
        _ => value.to_owned(),
    }
}

/// The variables that load MangoHud with `config` into a game.
pub fn environment(copy: &Copy, data_dir: &Path, config: &Path) -> Vec<(String, String)> {
    let mut variables = vec![
        ("MANGOHUD".to_owned(), "1".to_owned()),
        (
            "MANGOHUD_CONFIGFILE".to_owned(),
            config.to_string_lossy().into_owned(),
        ),
    ];
    let shims: Vec<String> = match copy {
        Copy::Missing => return Vec::new(),
        Copy::System => SYSTEM_SHIMS
            .iter()
            .filter(|path| Path::new(path).is_file())
            .map(|path| (*path).to_owned())
            .collect(),
        Copy::Patina { .. } => {
            let dir = tools_dir(data_dir);
            variables.push((
                "VK_ADD_LAYER_PATH".to_owned(),
                append(
                    std::env::var_os("VK_ADD_LAYER_PATH"),
                    &dir.join("layers").to_string_lossy(),
                    ":",
                ),
            ));
            variables.push((
                "VK_LOADER_LAYERS_ENABLE".to_owned(),
                append(
                    std::env::var_os("VK_LOADER_LAYERS_ENABLE"),
                    LAYER_NAMES,
                    ",",
                ),
            ));
            LIBRARY_FOLDERS
                .iter()
                .map(|folder| {
                    dir.join(folder)
                        .join("libMangoHud_shim.so")
                        .to_string_lossy()
                        .into_owned()
                })
                .collect()
        }
    };
    // The dynamic linker skips the copy of the other width with a warning.
    if !shims.is_empty() {
        variables.push((
            "LD_PRELOAD".to_owned(),
            append(std::env::var_os("LD_PRELOAD"), &shims.join(":"), ":"),
        ));
    }
    variables
}

/// What the quick menu changes during play. MangoHud watches its config
/// file and reloads it when it changes (src/notify.cpp, v0.8.4); its frame
/// limiter reads `fps_limit` from the reloaded settings every frame.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct Look {
    /// `None` follows the overlay setting.
    pub hud: Option<HudPreset>,
    pub fps_limit: Option<u32>,
}

/// MangoHud's settings for one session.
pub fn config_text(log_folder: Option<&Path>, is_overlay_shown: bool, look: Look) -> String {
    let mut lines = vec!["# Written by Patina for one session.".to_owned()];
    if let Some(hud) = look.hud {
        match hud.mangohud_preset() {
            Some(preset) => lines.push(format!("preset={preset}")),
            None => lines.push("no_display".to_owned()),
        }
    } else if is_overlay_shown {
        for option in [
            "fps",
            "frametime",
            "frame_timing",
            "cpu_stats",
            "cpu_temp",
            "gpu_stats",
            "gpu_temp",
            "ram",
            "vram",
        ] {
            lines.push(option.to_owned());
        }
    } else {
        lines.push("no_display".to_owned());
    }
    if let Some(fps) = look.fps_limit {
        lines.push(format!("fps_limit={fps}"));
    }
    if let Some(folder) = log_folder {
        lines.push(format!("output_folder={}", folder.display()));
        lines.push("autostart_log=1".to_owned());
        lines.push("log_interval=0".to_owned());
    }
    lines.join("\n") + "\n"
}

fn sha256_file(path: &Path) -> std::io::Result<String> {
    let mut file = std::fs::File::open(path)?;
    let mut hasher = Sha256::new();
    let mut buffer = vec![0u8; 1024 * 1024];
    loop {
        let read = file.read(&mut buffer)?;
        if read == 0 {
            break;
        }
        hasher.update(&buffer[..read]);
    }
    Ok(hasher
        .finalize()
        .iter()
        .map(|byte| format!("{byte:02x}"))
        .collect())
}

/// Downloads the pinned release and installs Patina's copy.
pub async fn install(http: &reqwest::Client, data_dir: &Path) -> CommandResult<Copy> {
    if !cfg!(target_os = "linux") {
        return Err(CommandError::new(
            ErrorCode::InvalidInput,
            "MangoHud is for Linux",
        ));
    }
    let downloads = data_dir.join("tools").join("downloads");
    tokio::fs::create_dir_all(&downloads).await?;
    let archive = downloads.join(format!("mangohud-{VERSION}.tar.gz"));
    let is_found =
        crate::http::download_to(http, ARCHIVE_URL, &archive, MAX_ARCHIVE_BYTES, |_, _| {}).await?;
    if !is_found {
        return Err(CommandError::new(
            ErrorCode::Network,
            "MangoHud release missing",
        ));
    }
    let target = tools_dir(data_dir);
    let unpacking = archive.clone();
    let installed = tokio::task::spawn_blocking(move || install_from(&unpacking, &target)).await?;
    if let Err(error) = tokio::fs::remove_file(&archive).await {
        tracing::warn!(?error, "could not remove the MangoHud download");
    }
    installed?;
    Ok(Copy::Patina {
        version: VERSION.to_owned(),
    })
}

/// Blocking. Checks the archive, takes the known files out of it into a new
/// folder next to `target`, then swaps it in.
fn install_from(archive: &Path, target: &Path) -> CommandResult<()> {
    if sha256_file(archive)? != ARCHIVE_SHA256 {
        return Err(CommandError::new(
            ErrorCode::ChecksumMismatch,
            "the MangoHud download does not match its checksum",
        ));
    }
    let incoming = target.with_extension("incoming");
    if incoming.exists() {
        std::fs::remove_dir_all(&incoming)?;
    }
    let unpacked = unpack(archive, &incoming, target);
    if let Err(error) = unpacked {
        let _ = std::fs::remove_dir_all(&incoming);
        return Err(error);
    }
    if target.exists() {
        std::fs::remove_dir_all(target)?;
    }
    std::fs::rename(&incoming, target)?;
    Ok(())
}

fn unreadable(reason: impl std::fmt::Display) -> CommandError {
    CommandError::new(
        ErrorCode::InvalidInput,
        format!("the MangoHud archive is not as expected: {reason}"),
    )
}

/// Where a package entry goes in Patina's copy, if Patina keeps it. The
/// package names its entries `./usr/...`.
fn destination(entry: &Path) -> Option<(PathBuf, bool)> {
    let entry: PathBuf = entry
        .components()
        .filter(|component| !matches!(component, std::path::Component::CurDir))
        .collect();
    let name = entry.file_name()?.to_str()?;
    let parent = entry.parent()?;
    for folder in LIBRARY_FOLDERS {
        if parent == Path::new("usr/lib/mangohud").join(folder) && LIBRARIES.contains(&name) {
            return Some((Path::new(folder).join(name), false));
        }
    }
    let is_layer = parent == Path::new("usr/share/vulkan/implicit_layer.d")
        && LAYERS.iter().any(|(layer, _)| *layer == name);
    is_layer.then(|| (Path::new("layers").join(name), true))
}

/// Unpacks into `folder`, with layer files pointing at `final_folder`,
/// where `folder` will be moved.
fn unpack(archive: &Path, folder: &Path, final_folder: &Path) -> CommandResult<()> {
    let mut outer = tar::Archive::new(flate2::read::GzDecoder::new(std::fs::File::open(archive)?));
    let mut package = outer
        .entries()?
        .filter_map(Result::ok)
        .find(|entry| {
            entry
                .path()
                .is_ok_and(|path| path == Path::new(PACKAGE_NAME))
        })
        .ok_or_else(|| unreadable("no package"))?;
    let mut package_bytes = Vec::new();
    (&mut package)
        .take(MAX_ARCHIVE_BYTES * 4)
        .read_to_end(&mut package_bytes)?;
    let mut inner = tar::Archive::new(package_bytes.as_slice());
    let mut found = 0;
    for entry in inner.entries()? {
        let mut entry = entry?;
        if !entry.header().entry_type().is_file() {
            continue;
        }
        let path = entry.path()?.into_owned();
        let Some((relative, is_layer)) = destination(&path) else {
            continue;
        };
        if entry.size() > MAX_FILE_BYTES {
            return Err(unreadable("a file is too large"));
        }
        let mut bytes = Vec::new();
        (&mut entry).take(MAX_FILE_BYTES).read_to_end(&mut bytes)?;
        let output = folder.join(&relative);
        if let Some(parent) = output.parent() {
            std::fs::create_dir_all(parent)?;
        }
        if is_layer {
            bytes = layer_for(final_folder, &relative, &bytes)?;
        }
        std::fs::write(&output, bytes)?;
        found += 1;
    }
    let expected = LIBRARIES.len() * LIBRARY_FOLDERS.len() + LAYERS.len();
    if found != expected {
        return Err(unreadable("files are missing"));
    }
    std::fs::write(folder.join(VERSION_FILE), VERSION)?;
    Ok(())
}

/// The layer file pointed at Patina's copy of its library.
fn layer_for(final_folder: &Path, relative: &Path, bytes: &[u8]) -> CommandResult<Vec<u8>> {
    let name = relative.file_name().and_then(|name| name.to_str());
    let library_folder = LAYERS
        .iter()
        .find(|(layer, _)| Some(*layer) == name)
        .map(|(_, library_folder)| *library_folder)
        .ok_or_else(|| unreadable("an unknown layer"))?;
    let library = final_folder.join(library_folder).join("libMangoHud.so");
    let mut layer: serde_json::Value =
        serde_json::from_slice(bytes).map_err(|_| unreadable("a layer file"))?;
    let path = layer
        .get_mut("layer")
        .and_then(|layer| layer.get_mut("library_path"))
        .ok_or_else(|| unreadable("a layer file"))?;
    *path = serde_json::Value::String(library.to_string_lossy().into_owned());
    serde_json::to_vec_pretty(&layer).map_err(|_| unreadable("a layer file"))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn package(files: &[(&str, &[u8])]) -> Vec<u8> {
        let mut builder = tar::Builder::new(Vec::new());
        for (name, bytes) in files {
            let mut header = tar::Header::new_gnu();
            header.set_size(bytes.len() as u64);
            header.set_mode(0o644);
            header.set_cksum();
            builder.append_data(&mut header, name, *bytes).unwrap();
        }
        builder.into_inner().unwrap()
    }

    fn release(path: &Path, package_bytes: &[u8]) {
        let file = std::fs::File::create(path).unwrap();
        let encoder = flate2::write::GzEncoder::new(file, flate2::Compression::fast());
        let mut builder = tar::Builder::new(encoder);
        let mut header = tar::Header::new_gnu();
        header.set_size(package_bytes.len() as u64);
        header.set_mode(0o644);
        header.set_cksum();
        builder
            .append_data(&mut header, PACKAGE_NAME, package_bytes)
            .unwrap();
        builder
            .append_data(
                &mut tar_header(4),
                "MangoHud/mangohud-setup.sh",
                &b"exit"[..],
            )
            .unwrap();
        builder.into_inner().unwrap().finish().unwrap();
    }

    fn tar_header(size: u64) -> tar::Header {
        let mut header = tar::Header::new_gnu();
        header.set_size(size);
        header.set_mode(0o755);
        header.set_cksum();
        header
    }

    const LAYER: &[u8] = br#"{"file_format_version":"1.0.0","layer":{"name":"VK_LAYER_MANGOHUD_overlay_x86_64","library_path":"/usr/lib/mangohud/lib64/libMangoHud.so"}}"#;

    #[test]
    fn takes_only_the_libraries_and_points_the_layers_at_them() {
        let dir = tempfile::tempdir().unwrap();
        let mut files: Vec<(String, &[u8])> = Vec::new();
        for folder in LIBRARY_FOLDERS {
            for library in LIBRARIES {
                files.push((format!("./usr/lib/mangohud/{folder}/{library}"), b"elf"));
            }
        }
        for (layer, _) in LAYERS {
            files.push((
                format!("./usr/share/vulkan/implicit_layer.d/{layer}"),
                LAYER,
            ));
        }
        files.push(("./usr/bin/mangohud".to_owned(), b"#!/bin/sh"));
        files.push(("./usr/lib/mangohud/lib64/other.so".to_owned(), b"x"));
        let borrowed: Vec<(&str, &[u8])> = files
            .iter()
            .map(|(name, bytes)| (name.as_str(), *bytes))
            .collect();
        let archive = dir.path().join("release.tar.gz");
        release(&archive, &package(&borrowed));
        let target = dir.path().join("tools/mangohud");
        let incoming = target.with_extension("incoming");
        unpack(&archive, &incoming, &target).unwrap();
        std::fs::rename(&incoming, &target).unwrap();

        assert!(target.join("lib32/libMangoHud_shim.so").is_file());
        assert!(!target.join("usr").exists() && !target.join("lib64/other.so").exists());
        assert!(!target.join("mangohud").exists(), "no program is kept");
        let layer: serde_json::Value = serde_json::from_slice(
            &std::fs::read(target.join("layers/MangoHud.x86.json")).unwrap(),
        )
        .unwrap();
        assert_eq!(
            layer["layer"]["library_path"],
            target
                .join("lib32/libMangoHud.so")
                .to_string_lossy()
                .as_ref()
        );
        assert_eq!(
            find_own(&target),
            Copy::Patina {
                version: VERSION.to_owned()
            }
        );
        std::fs::remove_file(target.join("layers/MangoHud.x86.json")).unwrap();
        assert_eq!(find_own(&target), Copy::Missing, "an incomplete copy");
    }

    #[test]
    fn a_wrong_download_is_refused() {
        let dir = tempfile::tempdir().unwrap();
        let archive = dir.path().join("release.tar.gz");
        release(&archive, &package(&[]));
        let target = dir.path().join("mangohud");
        assert!(install_from(&archive, &target).is_err());
        assert!(!target.exists());
    }

    #[test]
    fn the_config_logs_without_showing_when_asked() {
        let folder = Path::new("/data/performance/session");
        let hidden = config_text(Some(folder), false, Look::default());
        assert!(hidden.contains("no_display\n"));
        assert!(hidden.contains("output_folder=/data/performance/session\n"));
        assert!(hidden.contains("log_interval=0\n"));
        let shown = config_text(None, true, Look::default());
        assert!(shown.contains("fps\n") && !shown.contains("output_folder"));
        assert!(!shown.contains("fps_limit") && !shown.contains("preset"));
    }

    #[test]
    fn the_quick_menu_look_overrides_the_overlay_setting() {
        let capped = Look {
            hud: Some(HudPreset::FpsOnly),
            fps_limit: Some(40),
        };
        let text = config_text(None, false, capped);
        assert!(text.contains("preset=1\n") && text.contains("fps_limit=40\n"));
        assert!(!text.contains("no_display"));
        let hidden = Look {
            hud: Some(HudPreset::Hidden),
            fps_limit: None,
        };
        let text = config_text(None, true, hidden);
        assert!(text.contains("no_display\n") && !text.contains("cpu_stats"));
    }
}
