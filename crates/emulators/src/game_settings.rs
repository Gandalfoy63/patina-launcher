//! Per-game emulator settings (section 8.14). Patina writes a game's
//! settings into the emulator's own settings file before the game starts
//! and puts the previous values back after it ends, so they apply to that
//! game only and turning them off leaves nothing behind.
//!
//! A restore record next to the settings file keeps the previous values, so
//! a crash between the two steps is undone at the next launch. RetroArch
//! needs none of this: it reads the game's settings from a file Patina
//! rewrites before each launch.

use std::path::{Path, PathBuf};

use patina_core::emulator_data::{ConfigSetting, is_valid_setting};
use serde::{Deserialize, Serialize};

use crate::ini::Ini;
use crate::registry::{DataLayout, EmulatorInfo};
use crate::{EmulatorError, Result, io_error};

/// RetroArch's per-game settings, loaded after Patina's own config.
pub const RETROARCH_GAME_CONFIG_FILE: &str = "patina-game.cfg";
const RESTORE_SUFFIX: &str = "patina-restore.json";

/// Where an emulator keeps the settings a shared config changes.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum SettingsFile {
    /// An INI file Patina edits and restores.
    Ini(PathBuf),
    /// RetroArch's per-game file, rewritten before each launch.
    RetroArch(PathBuf),
}

/// The settings file for Patina's copy of `emulator`, or `None` when Patina
/// cannot apply per-game settings to it (Ryubing keeps JSON settings).
pub fn settings_file(emulator: &EmulatorInfo, data_dir: &Path) -> Option<SettingsFile> {
    match (emulator.id, emulator.data_layout) {
        // Eden and Citron keep yuzu's layout: `<user>/config/qt-config.ini`.
        ("eden" | "citron", DataLayout::PortableUserFolder) => Some(SettingsFile::Ini(
            data_dir.join("config").join("qt-config.ini"),
        )),
        ("pcsx2", DataLayout::DataPathArgument) => {
            Some(SettingsFile::Ini(data_dir.join("inis").join("PCSX2.ini")))
        }
        (_, DataLayout::RetroArchConfig) => Some(SettingsFile::RetroArch(
            data_dir.join(RETROARCH_GAME_CONFIG_FILE),
        )),
        _ => None,
    }
}

/// The setting that sets `emulator`'s internal resolution to `scale` times
/// native, when Patina knows one. PCSX2: `[EmuCore/GS] upscale_multiplier`
/// (pcsx2/Pcsx2Config.cpp, `GSOptions::LoadSave`). Eden and Citron store
/// `resolution_setup` as an enum index that moved between versions, and
/// RetroArch's lives in each core's options, so they get none.
pub fn resolution_scale_setting(emulator_id: &str, scale: u32) -> Option<ConfigSetting> {
    (emulator_id == "pcsx2" && scale >= 1).then(|| ConfigSetting {
        section: "EmuCore/GS".to_owned(),
        key: "upscale_multiplier".to_owned(),
        value: scale.to_string(),
    })
}

/// Adds `setting` to `settings`, replacing the same key.
pub fn with_setting(
    mut settings: Vec<ConfigSetting>,
    setting: ConfigSetting,
) -> Vec<ConfigSetting> {
    settings.retain(|existing| existing.section != setting.section || existing.key != setting.key);
    settings.push(setting);
    settings
}

/// What a setting was before Patina changed it: `None` when it was absent.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
struct Previous {
    section: String,
    key: String,
    value: Option<String>,
}

fn restore_path(path: &Path) -> PathBuf {
    let mut name = path.file_name().unwrap_or_default().to_os_string();
    name.push(".");
    name.push(RESTORE_SUFFIX);
    path.with_file_name(name)
}

fn checked(settings: &[ConfigSetting]) -> Result<()> {
    if settings.iter().all(is_valid_setting) {
        Ok(())
    } else {
        Err(EmulatorError::WrongFile("setting Patina can write"))
    }
}

pub(crate) fn write_atomically(path: &Path, text: &str) -> Result<()> {
    if let Some(parent) = path.parent() {
        std::fs::create_dir_all(parent).map_err(io_error(parent))?;
    }
    let partial = path.with_extension("patina-partial");
    std::fs::write(&partial, text).map_err(io_error(&partial))?;
    std::fs::rename(&partial, path).map_err(io_error(path))
}

/// Writes `settings` for the coming game. An INI file is restored first if
/// an earlier run did not get to it.
pub fn apply(file: &SettingsFile, settings: &[ConfigSetting]) -> Result<()> {
    checked(settings)?;
    match file {
        SettingsFile::RetroArch(path) => write_retroarch(path, settings),
        SettingsFile::Ini(path) => {
            restore(file)?;
            if settings.is_empty() {
                return Ok(());
            }
            let existing = match std::fs::read_to_string(path) {
                Ok(text) => text,
                Err(error) if error.kind() == std::io::ErrorKind::NotFound => String::new(),
                Err(error) => return Err(io_error(path)(error)),
            };
            let mut ini = Ini::parse(&existing);
            let mut previous: Vec<Previous> = Vec::new();
            for setting in settings {
                let is_recorded = previous
                    .iter()
                    .any(|entry| entry.section == setting.section && entry.key == setting.key);
                if !is_recorded {
                    previous.push(Previous {
                        section: setting.section.clone(),
                        key: setting.key.clone(),
                        value: ini.get(&setting.section, &setting.key).map(str::to_owned),
                    });
                }
                ini.set(&setting.section, &setting.key, &setting.value);
            }
            // The record goes first: a crash after it can still be undone.
            let record = serde_json::to_string(&previous)
                .map_err(|_| EmulatorError::WrongFile("restore record"))?;
            write_atomically(&restore_path(path), &record)?;
            write_atomically(path, &ini.render())
        }
    }
}

/// Puts back what [`apply`] changed. Returns whether there was anything to
/// put back. RetroArch's file is emptied.
pub fn restore(file: &SettingsFile) -> Result<bool> {
    let path = match file {
        SettingsFile::RetroArch(path) => {
            write_retroarch(path, &[])?;
            return Ok(false);
        }
        SettingsFile::Ini(path) => path,
    };
    let record_path = restore_path(path);
    let record = match std::fs::read_to_string(&record_path) {
        Ok(text) => text,
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => return Ok(false),
        Err(error) => return Err(io_error(&record_path)(error)),
    };
    let previous: Vec<Previous> = match serde_json::from_str(&record) {
        Ok(previous) => previous,
        Err(_) => {
            // A torn record cannot be trusted; the settings stay as they are.
            std::fs::remove_file(&record_path).map_err(io_error(&record_path))?;
            return Err(EmulatorError::WrongFile("restore record"));
        }
    };
    let existing = std::fs::read_to_string(path).unwrap_or_default();
    let mut ini = Ini::parse(&existing);
    for entry in &previous {
        match &entry.value {
            Some(value) => ini.set(&entry.section, &entry.key, value),
            None => ini.remove(&entry.section, &entry.key),
        }
    }
    write_atomically(path, &ini.render())?;
    std::fs::remove_file(&record_path).map_err(io_error(&record_path))?;
    Ok(true)
}

/// RetroArch's `key = "value"` lines; settings with a section do not apply.
fn write_retroarch(path: &Path, settings: &[ConfigSetting]) -> Result<()> {
    let lines: String = settings
        .iter()
        .filter(|setting| setting.section.is_empty())
        .map(|setting| format!("{} = \"{}\"\n", setting.key, setting.value))
        .collect();
    write_atomically(path, &lines)
}

/// Reads settings typed as an INI fragment: `[section]` lines, then
/// `key = value` lines. RetroArch's lines have no section and may quote
/// their value. Returns the line number of the first line it cannot read.
pub fn parse_settings(text: &str) -> std::result::Result<Vec<ConfigSetting>, usize> {
    let mut section = String::new();
    let mut settings = Vec::new();
    for (index, line) in text.lines().enumerate() {
        let line = line.trim();
        if line.is_empty() || line.starts_with(';') || line.starts_with('#') {
            continue;
        }
        if let Some(name) = line
            .strip_prefix('[')
            .and_then(|rest| rest.strip_suffix(']'))
        {
            section = name.trim().to_owned();
            continue;
        }
        let Some((key, value)) = line.split_once('=') else {
            return Err(index + 1);
        };
        let value = value.trim();
        let value = value
            .strip_prefix('"')
            .and_then(|rest| rest.strip_suffix('"'))
            .unwrap_or(value);
        let setting = ConfigSetting {
            section: section.clone(),
            key: key.trim().to_owned(),
            value: value.to_owned(),
        };
        if !is_valid_setting(&setting) {
            return Err(index + 1);
        }
        settings.push(setting);
    }
    Ok(settings)
}

/// The settings as [`parse_settings`] reads them, for showing and editing.
pub fn render_settings(settings: &[ConfigSetting]) -> String {
    let mut out = String::new();
    let mut section: Option<&str> = None;
    for setting in settings {
        if section != Some(setting.section.as_str()) {
            if !setting.section.is_empty() {
                if section.is_some() {
                    out.push('\n');
                }
                out.push_str(&format!("[{}]\n", setting.section));
            }
            section = Some(&setting.section);
        }
        out.push_str(&format!("{} = {}\n", setting.key, setting.value));
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    fn setting(section: &str, key: &str, value: &str) -> ConfigSetting {
        ConfigSetting {
            section: section.to_owned(),
            key: key.to_owned(),
            value: value.to_owned(),
        }
    }

    #[test]
    fn settings_are_applied_then_put_back_as_they_were() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("config/qt-config.ini");
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        std::fs::write(
            &path,
            "[Renderer]\nresolution_setup=2\nuse_vsync=true\n\n[Core]\nuse_multi_core=true\n",
        )
        .unwrap();
        let file = SettingsFile::Ini(path.clone());

        apply(
            &file,
            &[
                setting("Renderer", "resolution_setup", "3"),
                setting("Renderer", r"resolution_setup\default", "false"),
            ],
        )
        .unwrap();
        let applied = Ini::parse(&std::fs::read_to_string(&path).unwrap());
        assert_eq!(applied.get("Renderer", "resolution_setup"), Some("3"));
        assert_eq!(
            applied.get("Renderer", r"resolution_setup\default"),
            Some("false")
        );
        assert_eq!(applied.get("Core", "use_multi_core"), Some("true"));

        assert!(restore(&file).unwrap());
        let restored = Ini::parse(&std::fs::read_to_string(&path).unwrap());
        assert_eq!(restored.get("Renderer", "resolution_setup"), Some("2"));
        assert_eq!(restored.get("Renderer", r"resolution_setup\default"), None);
        assert_eq!(restored.get("Renderer", "use_vsync"), Some("true"));
        assert!(!restore(&file).unwrap(), "nothing left to put back");
    }

    #[test]
    fn a_launch_after_a_crash_restores_before_applying_again() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("PCSX2.ini");
        std::fs::write(&path, "[EmuCore/GS]\nupscale_multiplier=1\n").unwrap();
        let file = SettingsFile::Ini(path.clone());
        apply(&file, &[setting("EmuCore/GS", "upscale_multiplier", "3")]).unwrap();
        // The game crashed and Patina never restored; the next game has none.
        apply(&file, &[]).unwrap();
        let ini = Ini::parse(&std::fs::read_to_string(&path).unwrap());
        assert_eq!(ini.get("EmuCore/GS", "upscale_multiplier"), Some("1"));
        assert!(!restore_path(&path).exists());
    }

    #[test]
    fn typed_settings_read_back_the_same() {
        let text = "[Renderer]\nresolution_setup = 3\n; a note\n[Core]\nuse_multi_core=true\n";
        let settings = parse_settings(text).unwrap();
        assert_eq!(
            settings,
            [
                setting("Renderer", "resolution_setup", "3"),
                setting("Core", "use_multi_core", "true"),
            ]
        );
        assert_eq!(
            parse_settings(&render_settings(&settings)).unwrap(),
            settings
        );
        assert_eq!(
            parse_settings("video_shader_enable = \"true\"").unwrap(),
            [setting("", "video_shader_enable", "true")]
        );
        assert_eq!(parse_settings("[Renderer]\nno equals sign"), Err(2));
        assert_eq!(parse_settings("a\"b = 1"), Err(1));
    }

    #[test]
    fn retroarch_gets_its_own_file_and_unsafe_settings_are_refused() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join(RETROARCH_GAME_CONFIG_FILE);
        let file = SettingsFile::RetroArch(path.clone());
        apply(
            &file,
            &[
                setting("", "video_shader_enable", "true"),
                setting("Renderer", "ignored", "1"),
            ],
        )
        .unwrap();
        assert_eq!(
            std::fs::read_to_string(&path).unwrap(),
            "video_shader_enable = \"true\"\n"
        );
        restore(&file).unwrap();
        assert_eq!(std::fs::read_to_string(&path).unwrap(), "");
        assert!(apply(&file, &[setting("", "video_driver", "gl\"\nx = \"y")]).is_err());
    }

    #[test]
    fn a_resolution_scale_replaces_the_shared_config_value() {
        let shared = vec![
            setting("EmuCore/GS", "upscale_multiplier", "2"),
            setting("EmuCore/GS", "Renderer", "14"),
        ];
        let scale = resolution_scale_setting("pcsx2", 3).unwrap();
        let settings = with_setting(shared, scale);
        assert_eq!(settings.len(), 2);
        assert!(settings.contains(&setting("EmuCore/GS", "upscale_multiplier", "3")));
        assert!(settings.iter().all(is_valid_setting));
        assert!(resolution_scale_setting("eden", 3).is_none());
        assert!(resolution_scale_setting("pcsx2", 0).is_none());
    }
}
