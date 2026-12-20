//! Launcher settings, stored as one JSON value. Unknown or missing fields
//! fall back to their defaults, so old settings survive an update.

use std::collections::BTreeMap;

use patina_core::platform::Platform;
use serde::{Deserialize, Serialize};
use ts_rs::TS;

pub const DEFAULT_AUTO_SCAN_MINUTES: u32 = 15;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "snake_case")]
#[ts(export)]
pub enum Language {
    System,
    En,
    Fr,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "snake_case")]
#[ts(export)]
pub enum GridDensity {
    Compact,
    Comfortable,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(default)]
#[ts(export)]
pub struct Settings {
    pub language: Language,
    pub is_onboarded: bool,
    pub start_with_os: bool,
    pub close_to_tray: bool,
    pub auto_scan: bool,
    pub auto_scan_minutes: u32,
    pub grid_density: GridDensity,
    pub hide_adult_content: bool,
    /// The emulator each platform uses, by id. Missing platforms use the default.
    pub emulators: BTreeMap<Platform, String>,
    /// Ask Steam, IGDB, SteamGridDB and libretro for missing details and artwork.
    pub fetch_metadata: bool,
    /// Start emulated games in full screen.
    pub emulators_fullscreen: bool,
}

impl Default for Settings {
    fn default() -> Self {
        Self {
            language: Language::System,
            is_onboarded: false,
            start_with_os: true,
            close_to_tray: true,
            auto_scan: true,
            auto_scan_minutes: DEFAULT_AUTO_SCAN_MINUTES,
            grid_density: GridDensity::Comfortable,
            hide_adult_content: true,
            emulators: BTreeMap::new(),
            fetch_metadata: true,
            emulators_fullscreen: true,
        }
    }
}

impl Settings {
    /// The language to show: the setting, or the OS language when it is
    /// French, else English.
    pub fn resolved_language(&self) -> Language {
        match self.language {
            Language::System => {
                let os_language = sys_locale::get_locale().unwrap_or_default().to_lowercase();
                if os_language.starts_with("fr") {
                    Language::Fr
                } else {
                    Language::En
                }
            }
            chosen => chosen,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn missing_fields_take_defaults() {
        let settings: Settings = serde_json::from_str(r#"{"is_onboarded":true}"#).expect("valid");
        assert!(settings.is_onboarded);
        assert_eq!(settings.auto_scan_minutes, DEFAULT_AUTO_SCAN_MINUTES);
        assert!(settings.hide_adult_content);
    }

    #[test]
    fn unknown_fields_are_ignored() {
        let settings: Settings = serde_json::from_str(r#"{"removed_option":1}"#).expect("valid");
        assert_eq!(settings, Settings::default());
    }
}
