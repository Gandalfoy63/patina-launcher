//! PCSX2 settings Patina manages: skip the first-run wizard, point at the
//! imported BIOS, map the first controller and the hotkey combos.
//!
//! Only missing keys are written, so changes the user makes in PCSX2 stay.

use std::path::Path;

use crate::{Result, io_error};

/// Bindings for PCSX2's DualShock 2 pad on the first SDL controller, using the
/// setting names from PCSX2 v2.8 (`SIO/Pad/PadDualshock2.cpp`, `SDLInputSource.cpp`).
const PAD_BINDINGS: &[(&str, &str)] = &[
    ("Type", "DualShock2"),
    ("Up", "SDL-0/DPadUp"),
    ("Right", "SDL-0/DPadRight"),
    ("Down", "SDL-0/DPadDown"),
    ("Left", "SDL-0/DPadLeft"),
    ("Triangle", "SDL-0/FaceNorth"),
    ("Circle", "SDL-0/FaceEast"),
    ("Cross", "SDL-0/FaceSouth"),
    ("Square", "SDL-0/FaceWest"),
    ("Select", "SDL-0/Back"),
    ("Start", "SDL-0/Start"),
    ("L1", "SDL-0/LeftShoulder"),
    ("L2", "SDL-0/+LeftTrigger"),
    ("R1", "SDL-0/RightShoulder"),
    ("R2", "SDL-0/+RightTrigger"),
    ("L3", "SDL-0/LeftStick"),
    ("R3", "SDL-0/RightStick"),
    ("Analog", "SDL-0/Guide"),
    ("LUp", "SDL-0/-LeftY"),
    ("LRight", "SDL-0/+LeftX"),
    ("LDown", "SDL-0/+LeftY"),
    ("LLeft", "SDL-0/-LeftX"),
    ("RUp", "SDL-0/-RightY"),
    ("RRight", "SDL-0/+RightX"),
    ("RDown", "SDL-0/+RightY"),
    ("RLeft", "SDL-0/-RightX"),
    ("LargeMotor", "SDL-0/LargeMotor"),
    ("SmallMotor", "SDL-0/SmallMotor"),
];

/// Patina's default combos (section 8.14): Select+Start quits, Select+R1
/// saves, Select+L1 loads, Select+Y takes a screenshot.
const HOTKEYS: &[(&str, &str)] = &[
    ("ShutdownVM", "SDL-0/Back & SDL-0/Start"),
    ("SaveStateToSlot", "SDL-0/Back & SDL-0/RightShoulder"),
    ("LoadStateFromSlot", "SDL-0/Back & SDL-0/LeftShoulder"),
    ("Screenshot", "SDL-0/Back & SDL-0/FaceNorth"),
];

/// Writes the managed settings into `<data>/inis/PCSX2.ini`.
pub fn configure(data_dir: &Path, bios_file: Option<&str>) -> Result<()> {
    let path = data_dir.join("inis").join("PCSX2.ini");
    let existing = std::fs::read_to_string(&path).unwrap_or_default();
    let mut ini = Ini::parse(&existing);

    ini.set("UI", "SetupWizardIncomplete", "false");
    ini.set_if_missing("Folders", "Bios", "bios");
    if let Some(bios_file) = bios_file {
        ini.set("Filenames", "BIOS", bios_file);
    }
    ini.set_if_missing("InputSources", "SDL", "true");
    // Map the pad only when it has no bindings, so a user's own mapping stays.
    if ini.get("Pad1", "Cross").is_none() {
        for (key, value) in PAD_BINDINGS {
            ini.set("Pad1", key, value);
        }
    }
    for (key, value) in HOTKEYS {
        ini.set_if_missing("Hotkeys", key, value);
    }

    if let Some(parent) = path.parent() {
        std::fs::create_dir_all(parent).map_err(io_error(parent))?;
    }
    std::fs::write(&path, ini.render()).map_err(io_error(&path))
}

/// The folder PCSX2 loads a game's replacement textures from.
pub fn texture_replacements_dir(data_dir: &Path, serial: &str) -> std::path::PathBuf {
    data_dir.join("textures").join(serial).join("replacements")
}

/// Turns on texture replacements, which PCSX2 leaves off by default.
pub fn enable_texture_replacements(data_dir: &Path) -> Result<()> {
    let path = data_dir.join("inis").join("PCSX2.ini");
    let existing = std::fs::read_to_string(&path).unwrap_or_default();
    let mut ini = Ini::parse(&existing);
    if ini.get("EmuCore/GS", "LoadTextureReplacements") == Some("true") {
        return Ok(());
    }
    ini.set("EmuCore/GS", "LoadTextureReplacements", "true");
    if let Some(parent) = path.parent() {
        std::fs::create_dir_all(parent).map_err(io_error(parent))?;
    }
    std::fs::write(&path, ini.render()).map_err(io_error(&path))
}

/// A small INI document that keeps section and key order.
#[derive(Debug, Default)]
struct Ini {
    sections: Vec<(String, Vec<(String, String)>)>,
}

impl Ini {
    fn parse(text: &str) -> Self {
        let mut ini = Self::default();
        for line in text.lines() {
            let line = line.trim();
            if line.is_empty() || line.starts_with(';') || line.starts_with('#') {
                continue;
            }
            if let Some(name) = line
                .strip_prefix('[')
                .and_then(|rest| rest.strip_suffix(']'))
            {
                ini.sections.push((name.to_owned(), Vec::new()));
                continue;
            }
            let Some((key, value)) = line.split_once('=') else {
                continue;
            };
            if ini.sections.is_empty() {
                ini.sections.push((String::new(), Vec::new()));
            }
            let section = ini.sections.last_mut().expect("a section was just ensured");
            section
                .1
                .push((key.trim().to_owned(), value.trim().to_owned()));
        }
        ini
    }

    fn get(&self, section: &str, key: &str) -> Option<&str> {
        self.sections
            .iter()
            .find(|(name, _)| name == section)?
            .1
            .iter()
            .find(|(name, _)| name == key)
            .map(|(_, value)| value.as_str())
    }

    fn set(&mut self, section: &str, key: &str, value: &str) {
        let index = match self.sections.iter().position(|(name, _)| name == section) {
            Some(index) => index,
            None => {
                self.sections.push((section.to_owned(), Vec::new()));
                self.sections.len() - 1
            }
        };
        let entries = &mut self.sections[index].1;
        match entries.iter_mut().find(|(name, _)| name == key) {
            Some(entry) => entry.1 = value.to_owned(),
            None => entries.push((key.to_owned(), value.to_owned())),
        }
    }

    fn set_if_missing(&mut self, section: &str, key: &str, value: &str) {
        if self.get(section, key).is_none() {
            self.set(section, key, value);
        }
    }

    fn render(&self) -> String {
        let mut out = String::new();
        for (name, entries) in &self.sections {
            if !name.is_empty() {
                out.push_str(&format!("[{name}]\n"));
            }
            for (key, value) in entries {
                out.push_str(&format!("{key} = {value}\n"));
            }
            out.push('\n');
        }
        out
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn read(dir: &Path) -> Ini {
        Ini::parse(&std::fs::read_to_string(dir.join("inis/PCSX2.ini")).unwrap())
    }

    #[test]
    fn texture_packs_turn_on_replacements() {
        let dir = tempfile::tempdir().unwrap();
        configure(dir.path(), None).unwrap();
        enable_texture_replacements(dir.path()).unwrap();
        let ini = read(dir.path());
        assert_eq!(
            ini.get("EmuCore/GS", "LoadTextureReplacements"),
            Some("true")
        );
        assert_eq!(ini.get("UI", "SetupWizardIncomplete"), Some("false"));
    }

    #[test]
    fn writes_a_fresh_config() {
        let dir = tempfile::tempdir().unwrap();
        configure(dir.path(), Some("scph.bin")).unwrap();
        let ini = read(dir.path());
        assert_eq!(ini.get("UI", "SetupWizardIncomplete"), Some("false"));
        assert_eq!(ini.get("Filenames", "BIOS"), Some("scph.bin"));
        assert_eq!(ini.get("Pad1", "Cross"), Some("SDL-0/FaceSouth"));
        assert_eq!(ini.get("Pad1", "L2"), Some("SDL-0/+LeftTrigger"));
        assert_eq!(
            ini.get("Hotkeys", "ShutdownVM"),
            Some("SDL-0/Back & SDL-0/Start")
        );
    }

    #[test]
    fn keeps_the_users_own_mapping_and_other_settings() {
        let dir = tempfile::tempdir().unwrap();
        let inis = dir.path().join("inis");
        std::fs::create_dir_all(&inis).unwrap();
        std::fs::write(
            inis.join("PCSX2.ini"),
            "[EmuCore]\nEnableCheats = true\n\n[Pad1]\nType = DualShock2\nCross = Keyboard/Z\n\n[Hotkeys]\nShutdownVM = Keyboard/Escape\n",
        )
        .unwrap();
        configure(dir.path(), None).unwrap();
        let ini = read(dir.path());
        assert_eq!(ini.get("EmuCore", "EnableCheats"), Some("true"));
        assert_eq!(ini.get("Pad1", "Cross"), Some("Keyboard/Z"));
        assert_eq!(ini.get("Pad1", "Circle"), None);
        assert_eq!(ini.get("Hotkeys", "ShutdownVM"), Some("Keyboard/Escape"));
        assert_eq!(
            ini.get("Hotkeys", "SaveStateToSlot"),
            Some("SDL-0/Back & SDL-0/RightShoulder")
        );
    }
}
