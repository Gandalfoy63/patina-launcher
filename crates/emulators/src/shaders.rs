//! RetroArch's slang shaders for display filters and frames (section 8.16).
//! The pack comes from libretro's buildbot, as RetroArch's own online
//! updater fetches it, into `<data>/shaders/shaders_slang/`. It is shader
//! source text that RetroArch compiles; nothing in it runs on its own.
//!
//! The presets were checked to exist in the pack of 2026-12-22.

use std::path::{Path, PathBuf};

use patina_core::display::{DisplayFilter, DisplayPreset};
use patina_core::platform::Platform;

use crate::{Result, io_error};

pub const SHADERS_URL: &str = "https://buildbot.libretro.com/assets/frontend/shaders_slang.zip";
/// The zip was 54 MB, 72 MB unpacked, on 2026-12-22.
pub const MAX_DOWNLOAD_BYTES: u64 = 256 * 1024 * 1024;
const MAX_UNPACKED_BYTES: u64 = 512 * 1024 * 1024;
const SHADERS_DIR: &str = "shaders";
const SLANG_DIR: &str = "shaders_slang";
const UNPACK_DIR: &str = "shaders_slang.unpacking";
/// A preset every filter needs, so its presence says the pack is there.
const MARKER_PRESET: &str = "crt/crt-geom.slangp";

fn pack_dir(data_dir: &Path) -> PathBuf {
    data_dir.join(SHADERS_DIR).join(SLANG_DIR)
}

pub fn is_installed(data_dir: &Path) -> bool {
    pack_dir(data_dir).join(MARKER_PRESET).is_file()
}

/// Unpacks a downloaded shader pack, replacing an older one.
pub fn install(archive: &Path, data_dir: &Path) -> Result<()> {
    let shaders = data_dir.join(SHADERS_DIR);
    let unpacking = shaders.join(UNPACK_DIR);
    if unpacking.exists() {
        std::fs::remove_dir_all(&unpacking).map_err(io_error(&unpacking))?;
    }
    std::fs::create_dir_all(&unpacking).map_err(io_error(&unpacking))?;
    crate::archive::unpack_zip_capped(archive, &unpacking, MAX_UNPACKED_BYTES)?;
    if !unpacking.join(MARKER_PRESET).is_file() {
        let _ = std::fs::remove_dir_all(&unpacking);
        return Err(crate::EmulatorError::WrongFile("RetroArch shader pack"));
    }
    let target = pack_dir(data_dir);
    if target.exists() {
        std::fs::remove_dir_all(&target).map_err(io_error(&target))?;
    }
    std::fs::rename(&unpacking, &target).map_err(io_error(&target))
}

/// The preset file for a filter on a platform, inside the pack.
pub fn preset_file(filter: DisplayFilter, platform: Platform) -> Option<&'static str> {
    let file = match (filter.preset, filter.has_frame) {
        (DisplayPreset::None, _) => return None,
        (DisplayPreset::Sharp, _) => "pixel-art-scaling/sharp-bilinear-simple.slangp",
        (DisplayPreset::Crt, false) => "crt/crt-geom.slangp",
        (DisplayPreset::Crt, true) => "bezel/koko-aio/Presets-4.1/tv-slotmask-bloom-bezel.slangp",
        (DisplayPreset::HandheldLcd, false) => "handheld/lcd-grid-v2.slangp",
        (DisplayPreset::HandheldLcd, true) => match platform {
            Platform::Gb => "handheld/console-border/dmg.slangp",
            Platform::Gbc => "handheld/console-border/gbc-lcd-grid-v2.slangp",
            Platform::Gba => "handheld/console-border/gba-lcd-grid-v2.slangp",
            Platform::Nds => "handheld/console-border/nds-auto-gap.slangp",
            Platform::Psp => "handheld/console-border/psp.slangp",
            _ => "handheld/lcd-grid-v2.slangp",
        },
    };
    Some(file)
}

/// The full path of the preset RetroArch loads.
pub fn preset_path(data_dir: &Path, filter: DisplayFilter, platform: Platform) -> Option<PathBuf> {
    preset_file(filter, platform).map(|file| pack_dir(data_dir).join(file))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn frames_follow_the_handheld() {
        let lcd = DisplayFilter {
            preset: DisplayPreset::HandheldLcd,
            has_frame: true,
        };
        assert_eq!(
            preset_file(lcd, Platform::Gba),
            Some("handheld/console-border/gba-lcd-grid-v2.slangp")
        );
        assert_eq!(
            preset_file(lcd, Platform::Snes),
            Some("handheld/lcd-grid-v2.slangp")
        );
        assert_eq!(preset_file(DisplayFilter::default(), Platform::Snes), None);
    }

    #[test]
    fn a_pack_without_the_presets_is_refused() {
        let folder = tempfile::tempdir().unwrap();
        let archive = folder.path().join("shaders.zip");
        let mut writer = zip::ZipWriter::new(std::fs::File::create(&archive).unwrap());
        writer
            .start_file("README.md", zip::write::SimpleFileOptions::default())
            .unwrap();
        std::io::Write::write_all(&mut writer, b"not shaders").unwrap();
        writer.finish().unwrap();
        assert!(install(&archive, folder.path()).is_err());
        assert!(!is_installed(folder.path()));
    }
}
