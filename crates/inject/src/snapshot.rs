//! What the launcher tells the overlay drawn inside a game, through files in
//! the overlay folder (the folder that holds the DLL): the launcher writes
//! [`SNAPSHOT_FILE`]; the DLL writes a hook file per game process to say
//! whether it could draw.

use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};

pub const SNAPSHOT_FILE: &str = "overlay-state.json";
/// The DLL's file name, as built from `crates/overlay-hook`.
pub const LIBRARY_FILE: &str = "patina_overlay.dll";
/// Asks the running launcher to save a clip.
pub const SAVE_CLIP_FLAG: &str = "--save-clip";
/// Asks the running launcher to take a screenshot.
pub const SCREENSHOT_FLAG: &str = "--screenshot";

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Snapshot {
    /// The game process this is for; any other process ignores it.
    pub process_id: u32,
    /// Grows by one each time the person asks for the overlay: a change
    /// shows or hides it.
    pub toggles: u64,
    pub title: String,
    /// Unix seconds.
    pub started_at: i64,
    pub friends: Vec<FriendLine>,
    pub can_clip: bool,
    /// The Patina program the overlay's buttons start, with a flag above.
    pub launcher: PathBuf,
    pub labels: Labels,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct FriendLine {
    pub name: String,
    /// What they are doing, already in the person's language.
    pub activity: String,
}

/// Text already in the person's language.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Labels {
    /// Holds `{time}`, replaced by the session length as `h:mm`.
    pub playing_for: String,
    pub friends: String,
    pub no_friends: String,
    pub save_clip: String,
    pub screenshot: String,
    pub close: String,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum HookStatus {
    /// The overlay hooked the game's renderer and draws on request.
    Active,
    /// The game renders with something the overlay cannot hook (Vulkan).
    Unsupported,
}

/// The file the DLL writes in game process `process_id`.
pub fn hook_file(folder: &Path, process_id: u32) -> PathBuf {
    folder.join(format!("hook-{process_id}.json"))
}

/// `{time}` in `template` replaced by `seconds` as `h:mm`.
pub fn playing_for(template: &str, seconds: i64) -> String {
    let minutes = seconds.max(0) / 60;
    template.replace("{time}", &format!("{}:{:02}", minutes / 60, minutes % 60))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn session_time_reads_as_hours_and_minutes() {
        assert_eq!(
            playing_for("Playing for {time}", 3 * 3600 + 7 * 60 + 59),
            "Playing for 3:07"
        );
        assert_eq!(playing_for("{time}", -5), "0:00");
    }

    #[test]
    fn hook_files_are_per_process() {
        assert_eq!(
            hook_file(Path::new("overlay"), 42),
            Path::new("overlay").join("hook-42.json")
        );
    }
}
