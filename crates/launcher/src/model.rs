//! Types the launcher UI receives from Tauri commands. TypeScript versions
//! are generated into `packages/bindings` by `cargo test -p patina-launcher`.

use std::collections::BTreeMap;

use patina_core::game::{Runner, Store};
use patina_core::platform::Platform;
use serde::{Deserialize, Serialize};
use ts_rs::TS;

use crate::settings::Settings;

#[derive(Debug, Clone, Serialize, TS)]
#[ts(export)]
pub struct GameSummary {
    pub id: String,
    /// The game across computers and stores, as the Depot knows it.
    pub game_key: String,
    pub title: String,
    pub sort_title: String,
    pub platform: Platform,
    pub stores: Vec<Store>,
    pub is_installed: bool,
    pub cover_path: Option<String>,
    pub hero_path: Option<String>,
    /// The hero at twice the size, for a full screen. `None` when there is
    /// none, or while Sharper pictures is off.
    pub large_hero_path: Option<String>,
    /// Wide store capsule, used in search results.
    pub header_path: Option<String>,
    /// Small square icon for the game list.
    pub icon_path: Option<String>,
    /// The youngest age the game is rated for, in years.
    pub age_rating: Option<i32>,
    pub playtime_minutes: i32,
    /// Unix seconds.
    #[ts(type = "number | null")]
    pub last_played: Option<i64>,
    #[ts(type = "number")]
    pub added_at: i64,
    #[ts(type = "number | null")]
    pub size_bytes: Option<i64>,
    pub genres: Vec<String>,
    pub release_year: Option<i32>,
    /// From the user's own sessions, once there are a few of them.
    pub average_session_minutes: Option<i32>,
    /// `None` until a source says how the game is played together.
    pub multiplayer: Option<patina_core::multiplayer::Multiplayer>,
    /// Series and franchises, by name.
    pub series: Vec<String>,
}

#[derive(Debug, Clone, Serialize, TS)]
#[ts(export)]
pub struct GameDetail {
    pub summary: GameSummary,
    pub description: Option<String>,
    pub developer: Option<String>,
    pub publisher: Option<String>,
    pub tags: Vec<String>,
    /// Remakes, remasters and ports, with the library game of that name.
    pub related: Vec<RelatedEntry>,
    pub logo_path: Option<String>,
    pub sources: Vec<GameSource>,
    pub launch_options: LaunchOptions,
    pub stats: PlayStats,
    pub is_running: bool,
    /// A newer build on the linked Depot, for a game installed from it.
    pub depot_update: Option<crate::updates::GameUpdate>,
    /// Fields the user changed, which metadata refreshes leave alone.
    pub edited: Vec<crate::customize::EditedField>,
}

#[derive(Debug, Clone, Serialize, TS)]
#[ts(export)]
pub struct RelatedEntry {
    pub game: patina_core::multiplayer::RelatedGame,
    /// The game in this library with that title, when there is one.
    pub library_id: Option<String>,
}

#[derive(Debug, Clone, Serialize, TS)]
#[ts(export)]
pub struct GameSource {
    #[ts(type = "number")]
    pub id: i64,
    pub store: Store,
    pub external_id: String,
    pub is_installed: bool,
    pub install_path: Option<String>,
    #[ts(type = "number | null")]
    pub size_bytes: Option<i64>,
    pub version: Option<String>,
    pub launch_kind: Option<String>,
    /// For ROMs and disc images: `iso`, `nsp`, `chd`.
    pub file_format: Option<String>,
    pub serial: Option<String>,
    /// The No-Intro or Redump name of a verified dump.
    pub verified_name: Option<String>,
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(default)]
#[ts(export)]
pub struct LaunchOptions {
    pub arguments: Vec<String>,
    pub environment: BTreeMap<String, String>,
    /// `None` uses the default: native, or the newest Proton for a Windows game on Linux.
    pub runner: Option<Runner>,
    pub working_directory: Option<String>,
    pub emulator_id: Option<String>,
    #[ts(type = "number | null")]
    pub preferred_source_id: Option<i64>,
}

#[derive(Debug, Clone, Default, Serialize, TS)]
#[ts(export)]
pub struct PlayStats {
    pub session_count: i32,
    pub total_minutes: i32,
    pub average_session_minutes: i32,
    #[ts(type = "number | null")]
    pub first_played: Option<i64>,
}

#[derive(Debug, Clone, Serialize, TS)]
#[ts(export)]
pub struct Profile {
    pub id: String,
    pub name: String,
    pub age_limit: Option<i32>,
    pub is_child: bool,
    /// Switching into this profile from a child profile asks for its PIN.
    pub has_pin: bool,
}

#[derive(Debug, Clone, Serialize, TS)]
#[ts(export)]
pub struct LibraryFolder {
    #[ts(type = "number")]
    pub id: i64,
    pub path: String,
    pub is_available: bool,
    #[ts(type = "number | null")]
    pub free_bytes: Option<i64>,
}

#[derive(Debug, Clone, Serialize, TS)]
#[ts(export)]
pub struct Bootstrap {
    pub profiles: Vec<Profile>,
    pub active_profile_id: String,
    pub settings: Settings,
    pub version: String,
    pub platform: String,
    /// This build can show the game being played on Discord.
    pub has_discord: bool,
    /// This build can update itself (release builds with an update address).
    pub can_self_update: bool,
    /// A package manager installed Patina and updates it.
    pub is_package_managed: bool,
}

#[derive(Debug, Clone, Default, Serialize, TS)]
#[ts(export)]
pub struct ImportReport {
    pub added: i32,
    pub updated: i32,
    pub sources: Vec<SourceReport>,
}

#[derive(Debug, Clone, Serialize, TS)]
#[ts(export)]
pub struct SourceReport {
    pub store: Store,
    pub location: String,
    pub game_count: i32,
    /// Set when this source could not be read; the others still import.
    pub error: Option<String>,
}

#[derive(Debug, Clone, Serialize, TS)]
#[ts(export)]
pub struct RunnerInfo {
    pub runner: Runner,
    pub name: String,
    pub path: String,
}

#[derive(Debug, Clone, Serialize, Deserialize, TS)]
#[ts(export)]
pub struct ProtonDbSummary {
    pub tier: String,
    pub confidence: Option<String>,
    pub total_reports: Option<i32>,
}

#[derive(Debug, Clone, Serialize, TS)]
#[ts(export)]
pub struct Drive {
    pub name: String,
    pub mount_point: String,
    #[ts(type = "number")]
    pub total_bytes: i64,
    #[ts(type = "number")]
    pub free_bytes: i64,
    pub is_removable: bool,
}

#[derive(Debug, Clone, Serialize, TS)]
#[ts(export)]
pub struct DetectedStore {
    pub store: Store,
    pub location: String,
    pub game_count: Option<i32>,
}

#[derive(Debug, Clone, Serialize, TS)]
#[ts(export)]
pub struct SystemScan {
    pub drives: Vec<Drive>,
    pub stores: Vec<DetectedStore>,
    pub suggested_library_path: Option<String>,
}

#[derive(Debug, Clone, Serialize, TS)]
#[serde(tag = "state", rename_all = "snake_case")]
#[ts(export)]
pub enum SessionEvent {
    Started {
        game_id: String,
    },
    Stopped {
        game_id: String,
        duration_seconds: i32,
    },
}
