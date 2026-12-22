//! Quick resume (section 8.16): quitting an emulated game saves an automatic
//! state, and **Resume** starts the game from it. One slot per game, apart
//! from the user's own save states, and never during netplay.
//!
//! - RetroArch: `savestate_auto_save` writes the automatic state when the
//!   content closes; `savestate_auto_load` loads it at start. Patina writes
//!   both into the launch config (`retroarch::write_launch_config`) and
//!   finds the state as the `.auto` file named after the game in the states
//!   folder.
//! - PCSX2: `SaveStateOnShutdown` in `[EmuCore]` writes
//!   `<serial> (<CRC>).resume.p2s` in the save state folder when the game
//!   shuts down; `-statefile` boots it.

use std::ffi::OsString;
use std::path::{Path, PathBuf};

use crate::ini::Ini;
use crate::{Result, io_error};

const RETROARCH_STATES_DIR: &str = "states";
const RETROARCH_AUTO_SUFFIX: &str = ".auto";
/// RetroArch may sort states into a folder per core or per content.
const RETROARCH_STATE_DEPTH: usize = 2;
const PCSX2_STATES_DIR: &str = "sstates";
const PCSX2_RESUME_SUFFIX: &str = ".resume.p2s";

/// What a launch does with the quick-resume slot.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ResumeMode {
    /// Netplay: no automatic state at all.
    Off,
    /// Play: start fresh, save on quit.
    SaveOnQuit,
    /// Resume: load the slot, save again on quit.
    LoadAndSave,
}

/// RetroArch's automatic state for `game`, if one was saved.
pub fn retroarch_state(data_dir: &Path, game: &Path) -> Option<PathBuf> {
    let stem = game.file_stem()?.to_str()?;
    let prefix = format!("{stem}.");
    find_file(
        &data_dir.join(RETROARCH_STATES_DIR),
        RETROARCH_STATE_DEPTH,
        &|name| name.starts_with(&prefix) && name.ends_with(RETROARCH_AUTO_SUFFIX),
    )
}

fn find_file(folder: &Path, depth: usize, is_wanted: &dyn Fn(&str) -> bool) -> Option<PathBuf> {
    let entries = std::fs::read_dir(folder).ok()?;
    let mut folders = Vec::new();
    for entry in entries.flatten() {
        let Ok(kind) = entry.file_type() else {
            continue;
        };
        let path = entry.path();
        if kind.is_dir() {
            folders.push(path);
            continue;
        }
        if kind.is_file() && entry.file_name().to_str().is_some_and(is_wanted) {
            return Some(path);
        }
    }
    if depth == 0 {
        return None;
    }
    folders
        .iter()
        .find_map(|folder| find_file(folder, depth - 1, is_wanted))
}

/// Turns PCSX2's save on shutdown on, so quitting writes the resume state.
pub fn enable_pcsx2_resume(data_dir: &Path) -> Result<()> {
    let path = data_dir.join("inis").join("PCSX2.ini");
    let existing = std::fs::read_to_string(&path).unwrap_or_default();
    let mut ini = Ini::parse(&existing);
    ini.set("EmuCore", "SaveStateOnShutdown", "true");
    if let Some(parent) = path.parent() {
        std::fs::create_dir_all(parent).map_err(io_error(parent))?;
    }
    std::fs::write(&path, ini.render()).map_err(io_error(&path))
}

/// PCSX2's save state folder: its own setting, else `sstates` in its data.
pub(crate) fn pcsx2_states_dir(data_dir: &Path) -> PathBuf {
    let text = std::fs::read_to_string(data_dir.join("inis").join("PCSX2.ini")).unwrap_or_default();
    match Ini::parse(&text).get("Folders", "Savestates") {
        Some(folder) if Path::new(folder).is_absolute() => PathBuf::from(folder),
        Some(folder) if !folder.is_empty() => data_dir.join(folder),
        _ => data_dir.join(PCSX2_STATES_DIR),
    }
}

/// PCSX2's resume state for the disc with this serial, if one was saved.
pub fn pcsx2_state(data_dir: &Path, serial: &str) -> Option<PathBuf> {
    if serial.is_empty() {
        return None;
    }
    let prefix = format!("{serial} (");
    find_file(&pcsx2_states_dir(data_dir), 0, &|name| {
        name.starts_with(&prefix) && name.ends_with(PCSX2_RESUME_SUFFIX)
    })
}

/// The arguments that boot PCSX2 from a state file.
pub fn pcsx2_arguments(state: &Path) -> Vec<OsString> {
    vec!["-statefile".into(), state.into()]
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn finds_the_automatic_state_beside_the_users_own() {
        let data = tempfile::tempdir().unwrap();
        let states = data.path().join("states").join("Snes9x");
        std::fs::create_dir_all(&states).unwrap();
        let game = Path::new("/roms/Chrono Trigger.sfc");
        assert_eq!(retroarch_state(data.path(), game), None);
        std::fs::write(states.join("Chrono Trigger.state1"), b"own").unwrap();
        std::fs::write(states.join("Chrono.state.auto"), b"another game").unwrap();
        assert_eq!(retroarch_state(data.path(), game), None);
        std::fs::write(states.join("Chrono Trigger.state.auto"), b"auto").unwrap();
        assert_eq!(
            retroarch_state(data.path(), game),
            Some(states.join("Chrono Trigger.state.auto"))
        );
    }

    #[test]
    fn pcsx2_resume_follows_the_serial_and_the_states_folder() {
        let data = tempfile::tempdir().unwrap();
        enable_pcsx2_resume(data.path()).unwrap();
        let ini = std::fs::read_to_string(data.path().join("inis/PCSX2.ini")).unwrap();
        assert!(ini.contains("SaveStateOnShutdown = true"));
        let states = data.path().join("sstates");
        std::fs::create_dir_all(&states).unwrap();
        std::fs::write(states.join("SLUS-20062 (A1B2C3D4).01.p2s"), b"own").unwrap();
        assert_eq!(pcsx2_state(data.path(), "SLUS-20062"), None);
        std::fs::write(states.join("SLUS-20062 (A1B2C3D4).resume.p2s"), b"auto").unwrap();
        assert_eq!(
            pcsx2_state(data.path(), "SLUS-20062"),
            Some(states.join("SLUS-20062 (A1B2C3D4).resume.p2s"))
        );
        assert_eq!(pcsx2_state(data.path(), ""), None);
    }
}
