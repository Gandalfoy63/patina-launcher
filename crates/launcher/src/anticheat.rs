//! Finds anti-cheat in a game's install folder. Patina never injects its
//! overlay into such a game (`docs/decisions.md`): anti-cheat treats a
//! foreign module in the game process as cheating and can ban the account.

use std::path::Path;

use serde::Serialize;
use ts_rs::TS;

/// Folders below the install folder that are looked at.
const MAX_DEPTH: usize = 4;
/// Big installs stop being searched past this many entries.
const MAX_ENTRIES: usize = 50_000;
/// The Steam store category some anti-cheat games carry in their tags.
const VAC_TAG: &str = "Valve Anti-Cheat enabled";

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, TS)]
#[serde(rename_all = "snake_case")]
#[ts(export)]
pub enum AntiCheat {
    EasyAntiCheat,
    BattlEye,
    EaAntiCheat,
    PunkBuster,
    Xigncode,
    GameGuard,
    AntiCheatExpert,
    MihoyoProtect,
    ValveAntiCheat,
}

/// The anti-cheat a file or folder name belongs to, case ignored.
fn from_name(name: &str) -> Option<AntiCheat> {
    let name = name.to_ascii_lowercase();
    let starts = |prefix: &str| name.starts_with(prefix);
    if starts("easyanticheat") {
        Some(AntiCheat::EasyAntiCheat)
    } else if name == "battleye" || starts("beservice") || starts("beclient") {
        Some(AntiCheat::BattlEye)
    } else if starts("eaanticheat") {
        Some(AntiCheat::EaAntiCheat)
    } else if starts("pnkbstr") {
        Some(AntiCheat::PunkBuster)
    } else if starts("xigncode") {
        Some(AntiCheat::Xigncode)
    } else if name == "gameguard" {
        Some(AntiCheat::GameGuard)
    } else if starts("anticheatexpert") {
        Some(AntiCheat::AntiCheatExpert)
    } else if starts("mhyprot") {
        Some(AntiCheat::MihoyoProtect)
    } else {
        None
    }
}

/// The first anti-cheat found under `install_dir`. Runs on a blocking thread.
pub fn detect(install_dir: &Path) -> Option<AntiCheat> {
    walkdir::WalkDir::new(install_dir)
        .max_depth(MAX_DEPTH)
        .follow_links(false)
        .into_iter()
        .take(MAX_ENTRIES)
        .filter_map(Result::ok)
        .find_map(|entry| from_name(&entry.file_name().to_string_lossy()))
}

/// Anti-cheat known from a game's store tags.
pub fn from_tags(tags: &[String]) -> Option<AntiCheat> {
    tags.iter()
        .any(|tag| tag.eq_ignore_ascii_case(VAC_TAG))
        .then_some(AntiCheat::ValveAntiCheat)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn names_map_to_their_anti_cheat() {
        assert_eq!(from_name("EasyAntiCheat"), Some(AntiCheat::EasyAntiCheat));
        assert_eq!(
            from_name("EasyAntiCheat_EOS_Setup.exe"),
            Some(AntiCheat::EasyAntiCheat)
        );
        assert_eq!(from_name("BattlEye"), Some(AntiCheat::BattlEye));
        assert_eq!(from_name("BEService_x64.exe"), Some(AntiCheat::BattlEye));
        assert_eq!(from_name("PnkBstrA.exe"), Some(AntiCheat::PunkBuster));
        assert_eq!(from_name("mhyprot3.sys"), Some(AntiCheat::MihoyoProtect));
        assert_eq!(from_name("battleyes_guide.txt"), None);
        assert_eq!(from_name("Game.exe"), None);
    }

    #[test]
    fn finds_anti_cheat_in_an_install_folder() {
        let folder = tempfile::tempdir().unwrap();
        std::fs::create_dir_all(folder.path().join("Binaries/Win64")).unwrap();
        std::fs::write(folder.path().join("Binaries/Win64/Game.exe"), b"").unwrap();
        assert_eq!(detect(folder.path()), None);
        std::fs::create_dir_all(folder.path().join("EasyAntiCheat/Certificates")).unwrap();
        assert_eq!(detect(folder.path()), Some(AntiCheat::EasyAntiCheat));
    }

    #[test]
    fn steam_tags_can_tell_vac() {
        assert_eq!(
            from_tags(&["Action".to_owned(), "Valve Anti-Cheat enabled".to_owned()]),
            Some(AntiCheat::ValveAntiCheat)
        );
        assert_eq!(from_tags(&["Action".to_owned()]), None);
    }
}
