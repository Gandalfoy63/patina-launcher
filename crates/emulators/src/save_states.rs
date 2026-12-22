//! The user's own save states for a game, to send to a friend, and a free
//! slot to put a received one in (section 8.16). Quick-resume states are
//! left out: they are Patina's own.
//!
//! - RetroArch: `<rom stem>.state` (slot 0) and `<rom stem>.state<N>`, in
//!   the states folder or a folder RetroArch sorts them into.
//! - PCSX2: `<serial> (<CRC>).<NN>.p2s` in its save state folder.

use std::path::{Path, PathBuf};

use crate::{EmulatorError, Result};

const RETROARCH_STATES_DIR: &str = "states";
const RETROARCH_STATE_DEPTH: usize = 2;
/// RetroArch's slots 1 to 9 take received states; slot 0 stays the user's.
const RETROARCH_FREE_SLOTS: std::ops::RangeInclusive<u32> = 1..=9;
/// PCSX2's numbered slots.
const PCSX2_SLOTS: std::ops::RangeInclusive<u32> = 1..=10;
const PCSX2_STATE_SUFFIX: &str = ".p2s";
const CRC_HEX_DIGITS: usize = 8;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LocalState {
    pub path: PathBuf,
    /// The file name, which names it to the UI.
    pub file_name: String,
}

fn files_in(folder: &Path, depth: usize, found: &mut Vec<PathBuf>) {
    let Ok(entries) = std::fs::read_dir(folder) else {
        return;
    };
    for entry in entries.flatten() {
        let Ok(kind) = entry.file_type() else {
            continue;
        };
        if kind.is_dir() && depth > 0 {
            files_in(&entry.path(), depth - 1, found);
        } else if kind.is_file() {
            found.push(entry.path());
        }
    }
}

fn local(path: PathBuf) -> Option<LocalState> {
    let file_name = path.file_name()?.to_str()?.to_owned();
    Some(LocalState { path, file_name })
}

/// `<stem>.state` or `<stem>.state<digits>`.
fn is_retroarch_slot(name: &str, stem: &str) -> bool {
    let Some(rest) = name
        .strip_prefix(stem)
        .and_then(|rest| rest.strip_prefix(".state"))
    else {
        return false;
    };
    rest.chars().all(|character| character.is_ascii_digit())
}

pub fn retroarch_states(data_dir: &Path, rom: &Path) -> Vec<LocalState> {
    let Some(stem) = rom.file_stem().and_then(|stem| stem.to_str()) else {
        return Vec::new();
    };
    let mut found = Vec::new();
    files_in(
        &data_dir.join(RETROARCH_STATES_DIR),
        RETROARCH_STATE_DEPTH,
        &mut found,
    );
    let mut states: Vec<LocalState> = found
        .into_iter()
        .filter_map(local)
        .filter(|state| is_retroarch_slot(&state.file_name, stem))
        .collect();
    states.sort_by(|left, right| left.file_name.cmp(&right.file_name));
    states
}

/// The first empty RetroArch slot for the game, beside its other states.
pub fn retroarch_free_slot(data_dir: &Path, rom: &Path) -> Result<PathBuf> {
    let stem = rom
        .file_stem()
        .and_then(|stem| stem.to_str())
        .ok_or(EmulatorError::WrongFile("game file with a name"))?;
    let existing = retroarch_states(data_dir, rom);
    let folder = existing
        .first()
        .and_then(|state| state.path.parent().map(Path::to_path_buf))
        .unwrap_or_else(|| data_dir.join(RETROARCH_STATES_DIR));
    RETROARCH_FREE_SLOTS
        .map(|slot| folder.join(format!("{stem}.state{slot}")))
        .find(|path| !path.exists())
        .ok_or(EmulatorError::WrongFile("free save state slot"))
}

fn pcsx2_states_dir(data_dir: &Path) -> PathBuf {
    crate::quick_resume::pcsx2_states_dir(data_dir)
}

/// The disc CRC in `<serial> (<CRC>).`, from a name already on disk.
fn pcsx2_crc<'a>(name: &'a str, serial: &str) -> Option<&'a str> {
    let rest = name.strip_prefix(serial)?.strip_prefix(" (")?;
    let crc = rest.get(..CRC_HEX_DIGITS)?;
    let is_hex = crc.chars().all(|character| character.is_ascii_hexdigit());
    (is_hex && rest[CRC_HEX_DIGITS..].starts_with(").")).then_some(crc)
}

/// `<serial> (<CRC>).<NN>.p2s`, without backups or the resume state.
fn is_pcsx2_slot(name: &str, serial: &str) -> bool {
    let Some(crc) = pcsx2_crc(name, serial) else {
        return false;
    };
    let prefix_length = serial.len() + 2 + crc.len() + 2;
    let Some(slot) = name
        .get(prefix_length..)
        .and_then(|rest| rest.strip_suffix(PCSX2_STATE_SUFFIX))
    else {
        return false;
    };
    !slot.is_empty() && slot.chars().all(|character| character.is_ascii_digit())
}

pub fn pcsx2_states(data_dir: &Path, serial: &str) -> Vec<LocalState> {
    if serial.is_empty() {
        return Vec::new();
    }
    let mut found = Vec::new();
    files_in(&pcsx2_states_dir(data_dir), 0, &mut found);
    let mut states: Vec<LocalState> = found
        .into_iter()
        .filter_map(local)
        .filter(|state| is_pcsx2_slot(&state.file_name, serial))
        .collect();
    states.sort_by(|left, right| left.file_name.cmp(&right.file_name));
    states
}

/// The first empty PCSX2 slot. The disc CRC in the name comes from a state
/// or resume file PCSX2 already wrote for this game, so the game must have
/// run once.
pub fn pcsx2_free_slot(data_dir: &Path, serial: &str) -> Result<PathBuf> {
    let folder = pcsx2_states_dir(data_dir);
    let mut found = Vec::new();
    files_in(&folder, 0, &mut found);
    let crc = found
        .iter()
        .filter_map(|path| path.file_name()?.to_str())
        .find_map(|name| pcsx2_crc(name, serial).map(str::to_owned))
        .ok_or(EmulatorError::WrongFile("state PCSX2 wrote for this game"))?;
    PCSX2_SLOTS
        .map(|slot| folder.join(format!("{serial} ({crc}).{slot:02}{PCSX2_STATE_SUFFIX}")))
        .find(|path| !path.exists())
        .ok_or(EmulatorError::WrongFile("free save state slot"))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn names(states: &[LocalState]) -> Vec<&str> {
        states
            .iter()
            .map(|state| state.file_name.as_str())
            .collect()
    }

    #[test]
    fn retroarch_slots_skip_the_automatic_state_and_other_games() {
        let data = tempfile::tempdir().unwrap();
        let states = data.path().join("states");
        std::fs::create_dir_all(&states).unwrap();
        for name in [
            "Chrono Trigger.state",
            "Chrono Trigger.state2",
            "Chrono Trigger.state.auto",
            "Chrono Trigger.state2.png",
            "Chrono.state1",
        ] {
            std::fs::write(states.join(name), b"x").unwrap();
        }
        let rom = Path::new("/roms/Chrono Trigger.sfc");
        assert_eq!(
            names(&retroarch_states(data.path(), rom)),
            ["Chrono Trigger.state", "Chrono Trigger.state2"]
        );
        assert_eq!(
            retroarch_free_slot(data.path(), rom).unwrap(),
            states.join("Chrono Trigger.state1")
        );
    }

    #[test]
    fn pcsx2_slots_take_the_disc_crc_from_its_own_files() {
        let data = tempfile::tempdir().unwrap();
        let states = data.path().join("sstates");
        std::fs::create_dir_all(&states).unwrap();
        assert!(pcsx2_free_slot(data.path(), "SLUS-20062").is_err());
        for name in [
            "SLUS-20062 (A1B2C3D4).resume.p2s",
            "SLUS-20062 (A1B2C3D4).01.p2s",
            "SLUS-20062 (A1B2C3D4).01.p2s.backup",
        ] {
            std::fs::write(states.join(name), b"x").unwrap();
        }
        assert_eq!(
            names(&pcsx2_states(data.path(), "SLUS-20062")),
            ["SLUS-20062 (A1B2C3D4).01.p2s"]
        );
        assert_eq!(
            pcsx2_free_slot(data.path(), "SLUS-20062").unwrap(),
            states.join("SLUS-20062 (A1B2C3D4).02.p2s")
        );
    }
}
