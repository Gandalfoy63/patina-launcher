//! Launcher settings, stored as one JSON value. Unknown or missing fields
//! fall back to their defaults, so old settings survive an update.

use std::collections::BTreeMap;

use patina_core::platform::Platform;
use serde::{Deserialize, Serialize};
use ts_rs::TS;

pub const DEFAULT_AUTO_SCAN_MINUTES: u32 = 15;
/// 01:00 to 07:00 local time.
pub const DEFAULT_WINDOW_START: u32 = 60;
pub const DEFAULT_WINDOW_END: u32 = 7 * 60;
pub const MINUTES_PER_DAY: u32 = 24 * 60;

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

/// The base colours; an imported theme can change some of them.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "snake_case")]
#[ts(export)]
pub enum ThemeBase {
    Dark,
    Light,
    HighContrast,
}

/// The accent scale for focus, selection and links. Never green, which is Play.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "snake_case")]
#[ts(export)]
pub enum Accent {
    Sky,
    Violet,
    Rose,
    Teal,
}

/// Which launcher releases to update to.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "snake_case")]
#[ts(export)]
pub enum UpdateChannel {
    Stable,
    /// Stable releases and the betas before them.
    Beta,
}

/// How far the screen is in Big Picture: farther means larger.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "snake_case")]
#[ts(export)]
pub enum ViewingDistance {
    Near,
    Normal,
    Far,
}

pub const MIN_CLIP_SECONDS: u32 = 10;
pub const MAX_CLIP_SECONDS: u32 = 300;
pub const DEFAULT_CLIP_SECONDS: u32 = 30;
pub const DEFAULT_CLIP_HOTKEY: &str = "Alt+F10";
pub const DEFAULT_OVERLAY_HOTKEY: &str = "Alt+F9";
/// OBS WebSocket's default address and port.
pub const DEFAULT_OBS_URL: &str = "ws://127.0.0.1:4455";
pub const MAX_SCENE_NAME_CHARS: usize = 256;

/// The largest menu sound volume and rumble strength.
pub const MAX_FEEDBACK_LEVEL: u8 = 100;

/// The owner's choice (`docs/decisions.md`, 2026-12-22): no driver by
/// default, or ViGEmBus, which the person installs themselves.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize, TS)]
#[serde(rename_all = "snake_case")]
#[ts(export)]
pub enum GamepadDriver {
    #[default]
    None,
    VigemBus,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(default)]
#[ts(export)]
pub struct Settings {
    pub language: Language,
    pub is_onboarded: bool,
    /// Home no longer offers to set up accounts.
    pub is_account_setup_hidden: bool,
    pub start_with_os: bool,
    pub close_to_tray: bool,
    pub auto_scan: bool,
    pub auto_scan_minutes: u32,
    pub grid_density: GridDensity,
    pub theme: ThemeBase,
    pub accent: Accent,
    /// An imported theme over the base, by id.
    pub custom_theme_id: Option<String>,
    /// Keep every screenshot on the linked Depot. Off until turned on.
    pub sync_screenshots: bool,
    pub hide_adult_content: bool,
    /// The emulator each platform uses, by id. Missing platforms use the default.
    pub emulators: BTreeMap<Platform, String>,
    /// Ask Steam, IGDB, SteamGridDB and libretro for missing details and artwork.
    pub fetch_metadata: bool,
    /// Start emulated games in full screen.
    pub emulators_fullscreen: bool,
    /// Background downloads run only in this window, in minutes after local
    /// midnight. Equal values mean any time.
    pub download_window_start: u32,
    pub download_window_end: u32,
    /// Background downloads wait while a game runs.
    pub pause_downloads_while_playing: bool,
    /// KiB per second, 0 for no limit.
    pub download_speed_limit: u32,
    /// Download new Depot builds of installed games in the background.
    pub predownload_updates: bool,
    /// Desktop notifications, per kind. The notification center keeps
    /// every entry either way.
    pub notify_requests: bool,
    pub notify_updates: bool,
    pub notify_alerts: bool,
    /// Snapshot a PC game's saves after each session.
    pub back_up_saves: bool,
    /// Send snapshots to the linked Depot and restore newer ones before a launch.
    pub sync_saves: bool,
    /// Serve installed Depot games to other launchers on the network.
    pub lan_sharing: bool,
    /// Who may download from this launcher when sharing.
    pub lan_scope: patina_core::lan::LanScope,
    /// The controller's Home button opens Big Picture when no game runs.
    pub big_picture_home_button: bool,
    /// Holding Select and Start opens Big Picture when no game runs, for
    /// systems that keep the Home button for themselves. On by default on
    /// Windows, whose controller API (Windows.Gaming.Input) never reports
    /// the Guide button to apps.
    pub big_picture_combo: bool,
    /// Start in Big Picture when Patina starts with the OS.
    pub big_picture_at_login: bool,
    /// Switch to Big Picture when another display becomes the main one,
    /// and back when it goes away.
    pub big_picture_on_new_display: bool,
    /// Come back in Big Picture after sleep when it was open.
    pub big_picture_after_sleep: bool,
    pub big_picture_distance: ViewingDistance,
    /// A slow pan on the focused game's art, Big Picture only.
    pub big_picture_motion: bool,
    /// What the pill on a hovered or focused Big Picture card shows.
    pub big_picture_card_playtime: bool,
    pub big_picture_card_age: bool,
    pub big_picture_card_players: bool,
    /// Games with no cover art wait in a "No artwork" folder instead of
    /// the library grid and list.
    pub hide_games_without_art: bool,
    /// Fetch and show covers, backgrounds, logos and icons at twice the size.
    pub sharp_pictures: bool,
    /// 0 to 100, 0 for off.
    pub menu_sound_volume: u8,
    /// 0 to 100, 0 for off.
    pub rumble_strength: u8,
    /// Play without recording playtime, presence or activity.
    pub pause_tracking: bool,
    /// Keep a replay buffer while a game runs. Off until the user turns it on.
    pub clips_enabled: bool,
    /// Seconds the replay buffer holds, `MIN_CLIP_SECONDS` to `MAX_CLIP_SECONDS`.
    pub clip_seconds: u32,
    /// Save a clip when a tracked achievement unlocks.
    pub clip_on_achievement: bool,
    /// Global shortcut that saves a clip, such as `Alt+F10`; empty for none.
    pub clip_hotkey: String,
    /// Controller combos for emulated games, unless a game has its own.
    pub controller_combos: patina_core::controller::HotkeyCombos,
    /// Windows: the virtual gamepad driver remapping uses; none turns it off.
    pub windows_gamepad_driver: GamepadDriver,
    /// The display filter (shader and frame) of each emulated platform.
    pub display_filters: Vec<patina_core::display::PlatformDisplayFilter>,
    /// Install native ports from their projects' GitHub releases. Off until
    /// the user turns it on.
    pub native_ports_enabled: bool,
    /// Switch OBS scenes when a game starts and ends.
    pub obs_enabled: bool,
    /// OBS WebSocket's address, such as `ws://127.0.0.1:4455`.
    pub obs_url: String,
    /// The scene while a game runs; empty leaves the scene alone.
    pub obs_game_scene: String,
    /// The scene after a game ends; empty leaves the scene alone.
    pub obs_idle_scene: String,
    /// Write the current game's name to `now-playing.txt` for overlays.
    pub now_playing_file: bool,
    /// Starts or splits the speedrun timer; empty is off.
    pub split_hotkey: String,
    /// Where price history is from: ISO 3166-1 alpha-2, uppercase.
    pub price_country: String,
    /// Record the game's sound with the clip, where the recorder can.
    pub clip_audio: bool,
    /// The in-game overlay opens on its shortcut or the Home button.
    pub overlay_enabled: bool,
    pub overlay_hotkey: String,
    /// Linux: show MangoHud's frame rate overlay in games Patina starts.
    pub performance_overlay: bool,
    /// Linux: log each session through MangoHud and keep a report of it.
    pub performance_reports: bool,
    pub notify_friends: bool,
    /// Desktop notifications for chat messages.
    pub notify_chat: bool,
    /// Show the game being played on Discord. Off until turned on.
    pub discord_presence: bool,
    pub update_channel: UpdateChannel,
    /// Look for a new Patina at start and once a day.
    pub check_app_updates: bool,
    /// Turn off the onboarding scenes, the launch scene and other motion,
    /// on top of the system's own reduced motion setting.
    pub reduce_motion: bool,
    /// Settings shows the developer options. Unlocked by pressing the logo in About.
    pub developer_options: bool,
}

impl Default for Settings {
    fn default() -> Self {
        Self {
            language: Language::System,
            is_onboarded: false,
            is_account_setup_hidden: false,
            start_with_os: true,
            close_to_tray: true,
            auto_scan: true,
            auto_scan_minutes: DEFAULT_AUTO_SCAN_MINUTES,
            grid_density: GridDensity::Comfortable,
            theme: ThemeBase::Dark,
            accent: Accent::Sky,
            custom_theme_id: None,
            sync_screenshots: false,
            hide_adult_content: true,
            emulators: BTreeMap::new(),
            fetch_metadata: true,
            emulators_fullscreen: true,
            download_window_start: DEFAULT_WINDOW_START,
            download_window_end: DEFAULT_WINDOW_END,
            pause_downloads_while_playing: true,
            download_speed_limit: 0,
            predownload_updates: true,
            notify_requests: true,
            notify_updates: true,
            notify_alerts: true,
            back_up_saves: true,
            sync_saves: true,
            lan_sharing: false,
            lan_scope: patina_core::lan::LanScope::OwnDevices,
            big_picture_home_button: true,
            big_picture_combo: cfg!(windows),
            big_picture_at_login: false,
            big_picture_on_new_display: true,
            big_picture_after_sleep: true,
            big_picture_distance: ViewingDistance::Normal,
            big_picture_motion: true,
            big_picture_card_playtime: true,
            big_picture_card_age: true,
            big_picture_card_players: true,
            hide_games_without_art: true,
            sharp_pictures: true,
            menu_sound_volume: 40,
            rumble_strength: 40,
            pause_tracking: false,
            clips_enabled: false,
            clip_seconds: DEFAULT_CLIP_SECONDS,
            clip_on_achievement: true,
            clip_hotkey: DEFAULT_CLIP_HOTKEY.to_owned(),
            controller_combos: patina_core::controller::HotkeyCombos::default(),
            windows_gamepad_driver: GamepadDriver::None,
            display_filters: Vec::new(),
            native_ports_enabled: false,
            obs_enabled: false,
            obs_url: DEFAULT_OBS_URL.to_owned(),
            obs_game_scene: String::new(),
            obs_idle_scene: String::new(),
            now_playing_file: false,
            split_hotkey: String::new(),
            price_country: patina_core::prices::DEFAULT_COUNTRY.to_owned(),
            clip_audio: true,
            overlay_enabled: true,
            overlay_hotkey: DEFAULT_OVERLAY_HOTKEY.to_owned(),
            // Off until turned on: both load MangoHud into every game.
            performance_overlay: false,
            performance_reports: false,
            notify_friends: true,
            notify_chat: true,
            discord_presence: false,
            update_channel: UpdateChannel::Stable,
            check_app_updates: true,
            reduce_motion: false,
            developer_options: false,
        }
    }
}

impl Settings {
    /// True when `minute` (after local midnight) is inside the download
    /// window. A window may cross midnight.
    pub fn is_in_download_window(&self, minute: u32) -> bool {
        let (start, end) = (self.download_window_start, self.download_window_end);
        if start == end {
            return true;
        }
        if start < end {
            (start..end).contains(&minute)
        } else {
            minute >= start || minute < end
        }
    }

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
        assert!(!settings.reduce_motion);
    }

    #[test]
    fn unknown_fields_are_ignored() {
        let settings: Settings = serde_json::from_str(r#"{"removed_option":1}"#).expect("valid");
        assert_eq!(settings, Settings::default());
    }

    #[test]
    fn download_windows_may_cross_midnight() {
        let mut settings = Settings::default();
        assert!(settings.is_in_download_window(60));
        assert!(settings.is_in_download_window(6 * 60 + 59));
        assert!(!settings.is_in_download_window(7 * 60));
        assert!(!settings.is_in_download_window(30));

        settings.download_window_start = 23 * 60;
        settings.download_window_end = 2 * 60;
        assert!(settings.is_in_download_window(23 * 60 + 30));
        assert!(settings.is_in_download_window(60));
        assert!(!settings.is_in_download_window(12 * 60));

        settings.download_window_end = settings.download_window_start;
        assert!(settings.is_in_download_window(12 * 60));
    }
}
