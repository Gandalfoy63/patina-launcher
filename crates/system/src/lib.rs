//! Display and system per game (section 8.16): a display mode, HDR and the
//! performance power profile while a game runs, and a [`Restore`] record
//! that puts everything back when it ends. The record serializes, so the
//! launcher keeps it on disk and still restores after a crash.
//!
//! Linux uses KDE's `kscreen-doctor` and `powerprofilesctl`
//! (power-profiles-daemon); other desktops, and gamescope sessions, get
//! power profiles only. The power limit (TDP on handhelds) is amdgpu's
//! `power1_cap`, only when the person made it writable: Patina never asks
//! for more rights. Windows uses the Win32 display, advanced colour and
//! power scheme APIs on the main display.
//!
//! Every function blocks: call them from a blocking thread.

use serde::{Deserialize, Serialize};

#[cfg(target_os = "linux")]
pub mod appimage;
#[cfg(target_os = "linux")]
mod linux;
#[cfg(any(target_os = "linux", windows))]
pub mod open_windows;
#[cfg(windows)]
mod windows;

#[cfg(target_os = "linux")]
use linux as platform;
#[cfg(windows)]
use windows as platform;

#[derive(Debug, thiserror::Error)]
pub enum SystemError {
    #[error("{0} is not available here")]
    Unavailable(&'static str),
    #[error("{tool} failed: {detail}")]
    Tool { tool: &'static str, detail: String },
    #[error("the display has no {0} mode")]
    NoSuchMode(String),
}

pub type Result<T> = std::result::Result<T, SystemError>;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize, PartialOrd, Ord)]
pub struct DisplayMode {
    pub width: u32,
    pub height: u32,
    /// Whole hertz: tools round fractional rates such as 59.94.
    pub refresh_hz: u32,
}

impl std::fmt::Display for DisplayMode {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(
            formatter,
            "{}x{}@{}",
            self.width, self.height, self.refresh_hz
        )
    }
}

/// What this computer lets Patina change.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize)]
pub struct Capabilities {
    /// The main display's modes, largest first; empty when modes cannot change.
    pub modes: Vec<DisplayMode>,
    pub current_mode: Option<DisplayMode>,
    pub can_set_hdr: bool,
    pub can_set_power: bool,
    pub power_limit: Option<PowerLimit>,
}

/// The power limit the hardware takes, in whole watts.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
pub struct PowerLimit {
    pub min_watts: u32,
    pub max_watts: u32,
    pub current_watts: u32,
}

/// What a game asks for. `None` leaves that part alone.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Request {
    pub mode: Option<DisplayMode>,
    pub hdr: Option<bool>,
    pub performance_power: bool,
    pub power_limit_watts: Option<u32>,
}

impl Request {
    pub fn is_empty(&self) -> bool {
        self.mode.is_none()
            && self.hdr.is_none()
            && !self.performance_power
            && self.power_limit_watts.is_none()
    }
}

/// How to put back what [`apply`] changed. Only the parts that changed
/// are set.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Restore {
    pub display: Option<DisplayRestore>,
    pub hdr: Option<HdrRestore>,
    pub power: Option<PowerRestore>,
    /// Missing from records written before power limits.
    #[serde(default)]
    pub power_limit: Option<PowerLimitRestore>,
}

impl Restore {
    pub fn is_empty(&self) -> bool {
        self.display.is_none()
            && self.hdr.is_none()
            && self.power.is_none()
            && self.power_limit.is_none()
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum PowerLimitRestore {
    /// amdgpu's `power1_cap` file back to this many microwatts.
    Hwmon {
        path: std::path::PathBuf,
        microwatts: u64,
    },
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum DisplayRestore {
    /// kscreen-doctor: this output back to this mode id.
    Kscreen { output: String, mode_id: String },
    /// Windows: back to the mode saved in the registry.
    RegistryMode,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum HdrRestore {
    Kscreen {
        output: String,
        is_enabled: bool,
    },
    Windows {
        adapter_low: u32,
        adapter_high: i32,
        target_id: u32,
        is_enabled: bool,
    },
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum PowerRestore {
    PowerProfiles {
        profile: String,
    },
    /// The power scheme GUID as 32 hex digits.
    Windows {
        scheme: String,
    },
}

/// What can change here.
pub fn capabilities() -> Capabilities {
    platform::capabilities()
}

/// Applies `request`, each part on its own: a part that fails is reported
/// and the rest still applies. Returns what to restore and the failures.
pub fn apply(request: &Request) -> (Restore, Vec<SystemError>) {
    let mut restore = Restore::default();
    let mut failures = Vec::new();
    if let Some(mode) = request.mode {
        match platform::set_mode(mode) {
            Ok(previous) => restore.display = previous,
            Err(error) => failures.push(error),
        }
    }
    if let Some(is_enabled) = request.hdr {
        match platform::set_hdr(is_enabled) {
            Ok(previous) => restore.hdr = previous,
            Err(error) => failures.push(error),
        }
    }
    if request.performance_power {
        match platform::set_performance_power() {
            Ok(previous) => restore.power = previous,
            Err(error) => failures.push(error),
        }
    }
    if let Some(watts) = request.power_limit_watts {
        match platform::set_power_limit(watts) {
            Ok(previous) => restore.power_limit = previous,
            Err(error) => failures.push(error),
        }
    }
    (restore, failures)
}

/// Puts back everything in `restore`, reporting the parts that failed.
pub fn restore(restore: &Restore) -> Vec<SystemError> {
    let mut failures = Vec::new();
    if let Some(display) = &restore.display
        && let Err(error) = platform::restore_mode(display)
    {
        failures.push(error);
    }
    if let Some(hdr) = &restore.hdr
        && let Err(error) = platform::restore_hdr(hdr)
    {
        failures.push(error);
    }
    if let Some(power) = &restore.power
        && let Err(error) = platform::restore_power(power)
    {
        failures.push(error);
    }
    if let Some(power_limit) = &restore.power_limit
        && let Err(error) = platform::restore_power_limit(power_limit)
    {
        failures.push(error);
    }
    failures
}

#[cfg(not(any(target_os = "linux", windows)))]
mod platform {
    use super::*;

    pub fn capabilities() -> Capabilities {
        Capabilities::default()
    }
    pub fn set_mode(_: DisplayMode) -> Result<Option<DisplayRestore>> {
        Err(SystemError::Unavailable("display modes"))
    }
    pub fn set_hdr(_: bool) -> Result<Option<HdrRestore>> {
        Err(SystemError::Unavailable("HDR"))
    }
    pub fn set_performance_power() -> Result<Option<PowerRestore>> {
        Err(SystemError::Unavailable("power profiles"))
    }
    pub fn restore_mode(_: &DisplayRestore) -> Result<()> {
        Ok(())
    }
    pub fn restore_hdr(_: &HdrRestore) -> Result<()> {
        Ok(())
    }
    pub fn restore_power(_: &PowerRestore) -> Result<()> {
        Ok(())
    }
    pub fn set_power_limit(_: u32) -> Result<Option<PowerLimitRestore>> {
        Err(SystemError::Unavailable("power limits"))
    }
    pub fn restore_power_limit(_: &PowerLimitRestore) -> Result<()> {
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_restore_record_survives_a_round_trip_to_disk() {
        let restore = Restore {
            display: Some(DisplayRestore::Kscreen {
                output: "DP-1".to_owned(),
                mode_id: "3".to_owned(),
            }),
            hdr: None,
            power: Some(PowerRestore::Windows {
                scheme: "381b4222f69441f09685ff5bb260df2e".to_owned(),
            }),
            power_limit: Some(PowerLimitRestore::Hwmon {
                path: "/sys/class/hwmon/hwmon3/power1_cap".into(),
                microwatts: 15_000_000,
            }),
        };
        let text = serde_json::to_string(&restore).unwrap();
        assert_eq!(serde_json::from_str::<Restore>(&text).unwrap(), restore);
        assert!(Request::default().is_empty());
    }

    #[test]
    fn a_record_from_before_power_limits_still_reads() {
        let old =
            r#"{"display":null,"hdr":null,"power":{"kind":"power_profiles","profile":"balanced"}}"#;
        let restore: Restore = serde_json::from_str(old).unwrap();
        assert!(restore.power_limit.is_none());
        assert!(!restore.is_empty());
    }
}
