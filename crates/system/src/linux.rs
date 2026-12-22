//! KDE's `kscreen-doctor` for modes and HDR, power-profiles-daemon's
//! `powerprofilesctl` for the power profile, and amdgpu's hwmon
//! `power1_cap` for the power limit.

use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::time::{Duration, Instant};

use serde_json::Value;

use crate::{
    Capabilities, DisplayMode, DisplayRestore, HdrRestore, PowerLimit, PowerLimitRestore,
    PowerRestore, Result, SystemError,
};

const KSCREEN: &str = "kscreen-doctor";
const POWER: &str = "powerprofilesctl";
const PERFORMANCE: &str = "performance";
const TOOL_TIMEOUT: Duration = Duration::from_secs(10);
const POLL: Duration = Duration::from_millis(50);
/// Above this, tool output is not what Patina expects.
const MAX_OUTPUT_BYTES: usize = 4 * 1024 * 1024;
const HWMON_ROOT: &str = "/sys/class/hwmon";
const AMDGPU_HWMON: &str = "amdgpu";
const POWER_CAP: &str = "power1_cap";
const MICROWATTS_PER_WATT: u64 = 1_000_000;
/// A hwmon number file holds a few digits; more is not one.
const MAX_HWMON_FILE_BYTES: u64 = 64;

/// Runs a tool with a timeout and returns its standard output.
fn run(tool: &'static str, arguments: &[&str]) -> Result<String> {
    let failed = |detail: String| SystemError::Tool { tool, detail };
    let mut child = crate::appimage::leave(&mut Command::new(tool))
        .args(arguments)
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .map_err(|error| match error.kind() {
            std::io::ErrorKind::NotFound => SystemError::Unavailable(tool),
            _ => failed(error.to_string()),
        })?;
    let started = Instant::now();
    loop {
        if child
            .try_wait()
            .map_err(|error| failed(error.to_string()))?
            .is_some()
        {
            break;
        }
        if started.elapsed() > TOOL_TIMEOUT {
            let _ = child.kill();
            let _ = child.wait();
            return Err(failed("timed out".to_owned()));
        }
        std::thread::sleep(POLL);
    }
    let output = child
        .wait_with_output()
        .map_err(|error| failed(error.to_string()))?;
    if !output.status.success() {
        let detail = String::from_utf8_lossy(&output.stderr);
        return Err(failed(detail.lines().next().unwrap_or("failed").to_owned()));
    }
    if output.stdout.len() > MAX_OUTPUT_BYTES {
        return Err(failed("too much output".to_owned()));
    }
    Ok(String::from_utf8_lossy(&output.stdout).into_owned())
}

/// kscreen-doctor only drives KDE Plasma. Inside gamescope the session
/// owns the display.
fn is_kscreen_desktop() -> bool {
    let is_gamescope = std::env::var_os("GAMESCOPE_WAYLAND_DISPLAY").is_some();
    let is_kde = std::env::var("XDG_CURRENT_DESKTOP").is_ok_and(|desktop| {
        desktop
            .split(':')
            .any(|part| part.eq_ignore_ascii_case("kde"))
    });
    is_kde && !is_gamescope
}

/// One output from `kscreen-doctor -j`, as Patina uses it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Output {
    pub name: String,
    pub current_mode_id: Option<String>,
    pub modes: Vec<(String, DisplayMode)>,
    /// `None` when the output cannot do HDR.
    pub is_hdr_enabled: Option<bool>,
}

/// Mode ids are strings in libkscreen; accept numbers too.
fn id_text(value: &Value) -> Option<String> {
    match value {
        Value::String(text) => Some(text.clone()),
        Value::Number(number) => Some(number.to_string()),
        _ => None,
    }
}

/// The main output: connected and enabled, the lowest `priority` first
/// (1 is the primary in Plasma), else the first one.
pub fn main_output(json: &str) -> Option<Output> {
    let config: Value = serde_json::from_str(json).ok()?;
    let outputs = config.get("outputs")?.as_array()?;
    let is_used = |output: &&Value| {
        output.get("connected").and_then(Value::as_bool) == Some(true)
            && output.get("enabled").and_then(Value::as_bool) != Some(false)
    };
    let output = outputs.iter().filter(is_used).min_by_key(|output| {
        output
            .get("priority")
            .and_then(Value::as_u64)
            .filter(|priority| *priority > 0)
            .unwrap_or(u64::MAX)
    })?;
    let modes = output
        .get("modes")
        .and_then(Value::as_array)
        .map(|modes| {
            modes
                .iter()
                .filter_map(|mode| {
                    let id = id_text(mode.get("id")?)?;
                    let size = mode.get("size")?;
                    let width = u32::try_from(size.get("width")?.as_u64()?).ok()?;
                    let height = u32::try_from(size.get("height")?.as_u64()?).ok()?;
                    let refresh = mode.get("refreshRate")?.as_f64()?;
                    if !(refresh.is_finite() && refresh > 0.0 && refresh < 1000.0) {
                        return None;
                    }
                    // Plasma matches WxH@R by the rounded rate, as here.
                    #[expect(
                        clippy::cast_possible_truncation,
                        clippy::cast_sign_loss,
                        reason = "checked to be in 0..1000"
                    )]
                    let refresh_hz = refresh.round() as u32;
                    Some((
                        id,
                        DisplayMode {
                            width,
                            height,
                            refresh_hz,
                        },
                    ))
                })
                .collect()
        })
        .unwrap_or_default();
    Some(Output {
        name: output.get("name")?.as_str()?.to_owned(),
        current_mode_id: output.get("currentModeId").and_then(id_text),
        modes,
        is_hdr_enabled: output.get("hdr").and_then(Value::as_bool),
    })
}

/// A name kscreen-doctor's dotted arguments can carry.
fn is_safe_output_name(name: &str) -> bool {
    !name.is_empty()
        && name
            .chars()
            .all(|character| character.is_ascii_alphanumeric() || "-_".contains(character))
}

fn read_output() -> Result<Output> {
    if !is_kscreen_desktop() {
        return Err(SystemError::Unavailable(
            "display settings outside KDE Plasma",
        ));
    }
    let json = run(KSCREEN, &["-j"])?;
    let output = main_output(&json).ok_or(SystemError::Tool {
        tool: KSCREEN,
        detail: "no connected display".to_owned(),
    })?;
    if !is_safe_output_name(&output.name) {
        return Err(SystemError::Tool {
            tool: KSCREEN,
            detail: "unexpected output name".to_owned(),
        });
    }
    Ok(output)
}

pub fn capabilities() -> Capabilities {
    let output = read_output().ok();
    let mut modes: Vec<DisplayMode> = output
        .as_ref()
        .map(|output| output.modes.iter().map(|(_, mode)| *mode).collect())
        .unwrap_or_default();
    modes.sort_by(|a, b| b.cmp(a));
    modes.dedup();
    let current_mode = output.as_ref().and_then(|output| {
        let current = output.current_mode_id.as_ref()?;
        output
            .modes
            .iter()
            .find(|(id, _)| id == current)
            .map(|(_, mode)| *mode)
    });
    Capabilities {
        modes,
        current_mode,
        can_set_hdr: output.is_some_and(|output| output.is_hdr_enabled.is_some()),
        can_set_power: run(POWER, &["get"]).is_ok(),
        power_limit: power_cap_in(Path::new(HWMON_ROOT)).and_then(|cap| read_limit(&cap)),
    }
}

/// The first amdgpu power cap under `root` this user may write. Root owns
/// it unless a udev rule or the distribution gave it away; Patina never
/// asks for more rights. Gamescope sessions leave it to the session, as
/// Steam's quick access menu sets it there.
fn power_cap_in(root: &Path) -> Option<PathBuf> {
    if std::env::var_os("GAMESCOPE_WAYLAND_DISPLAY").is_some() && root == Path::new(HWMON_ROOT) {
        return None;
    }
    let mut folders: Vec<PathBuf> = std::fs::read_dir(root)
        .ok()?
        .filter_map(|entry| entry.ok().map(|entry| entry.path()))
        .collect();
    folders.sort();
    folders.into_iter().find_map(|folder| {
        let name = read_small(&folder.join("name"))?;
        let cap = folder.join(POWER_CAP);
        let is_writable = std::fs::OpenOptions::new().write(true).open(&cap).is_ok();
        (name.trim() == AMDGPU_HWMON && is_writable).then_some(cap)
    })
}

fn read_small(path: &Path) -> Option<String> {
    use std::io::Read;
    let mut text = String::new();
    std::fs::File::open(path)
        .ok()?
        .take(MAX_HWMON_FILE_BYTES + 1)
        .read_to_string(&mut text)
        .ok()?;
    (text.len() as u64 <= MAX_HWMON_FILE_BYTES).then_some(text)
}

fn read_microwatts(path: &Path) -> Option<u64> {
    read_small(path)?.trim().parse().ok()
}

fn watts(microwatts: u64) -> u32 {
    u32::try_from(microwatts / MICROWATTS_PER_WATT).unwrap_or(u32::MAX)
}

fn read_limit(cap: &Path) -> Option<PowerLimit> {
    let sibling = |suffix: &str| cap.with_file_name(format!("{POWER_CAP}{suffix}"));
    let current = read_microwatts(cap)?;
    let min = read_microwatts(&sibling("_min")).unwrap_or(0);
    let max = read_microwatts(&sibling("_max"))?;
    (max > 0 && min <= max).then(|| PowerLimit {
        min_watts: watts(min),
        max_watts: watts(max),
        current_watts: watts(current),
    })
}

fn write_cap(cap: &Path, microwatts: u64) -> Result<()> {
    std::fs::write(cap, microwatts.to_string()).map_err(|error| SystemError::Tool {
        tool: "power limit",
        detail: error.kind().to_string(),
    })
}

fn set_power_limit_in(root: &Path, watts: u32) -> Result<Option<PowerLimitRestore>> {
    let cap = power_cap_in(root).ok_or(SystemError::Unavailable("a power limit"))?;
    let limit = read_limit(&cap).ok_or(SystemError::Unavailable("a power limit"))?;
    if !(limit.min_watts..=limit.max_watts).contains(&watts) {
        return Err(SystemError::Tool {
            tool: "power limit",
            detail: format!(
                "{watts} W is outside {} to {} W",
                limit.min_watts, limit.max_watts
            ),
        });
    }
    let previous = read_microwatts(&cap).ok_or(SystemError::Unavailable("a power limit"))?;
    let wanted = u64::from(watts) * MICROWATTS_PER_WATT;
    if previous == wanted {
        return Ok(None);
    }
    write_cap(&cap, wanted)?;
    Ok(Some(PowerLimitRestore::Hwmon {
        path: cap,
        microwatts: previous,
    }))
}

pub fn set_power_limit(watts: u32) -> Result<Option<PowerLimitRestore>> {
    set_power_limit_in(Path::new(HWMON_ROOT), watts)
}

/// Only a `power1_cap` file under the hwmon class: the record is on disk and
/// must not point a write anywhere else.
fn restore_power_limit_in(root: &Path, restore: &PowerLimitRestore) -> Result<()> {
    let PowerLimitRestore::Hwmon { path, microwatts } = restore;
    let is_hwmon_cap = path.file_name().is_some_and(|name| name == POWER_CAP)
        && path.parent().and_then(Path::parent) == Some(root);
    if !is_hwmon_cap {
        return Err(SystemError::Tool {
            tool: "power limit",
            detail: "unexpected restore record".to_owned(),
        });
    }
    write_cap(path, *microwatts)
}

pub fn restore_power_limit(restore: &PowerLimitRestore) -> Result<()> {
    restore_power_limit_in(Path::new(HWMON_ROOT), restore)
}

pub fn set_mode(mode: crate::DisplayMode) -> Result<Option<DisplayRestore>> {
    let output = read_output()?;
    let (id, _) = output
        .modes
        .iter()
        .find(|(_, candidate)| *candidate == mode)
        .ok_or_else(|| SystemError::NoSuchMode(mode.to_string()))?;
    if output.current_mode_id.as_ref() == Some(id) {
        return Ok(None);
    }
    let previous = output.current_mode_id.clone().ok_or(SystemError::Tool {
        tool: KSCREEN,
        detail: "no current mode".to_owned(),
    })?;
    run(KSCREEN, &[&format!("output.{}.mode.{id}", output.name)])?;
    Ok(Some(DisplayRestore::Kscreen {
        output: output.name,
        mode_id: previous,
    }))
}

pub fn set_hdr(is_enabled: bool) -> Result<Option<HdrRestore>> {
    let output = read_output()?;
    let current = output
        .is_hdr_enabled
        .ok_or(SystemError::Unavailable("HDR on this display"))?;
    if current == is_enabled {
        return Ok(None);
    }
    set_kscreen_hdr(&output.name, is_enabled)?;
    Ok(Some(HdrRestore::Kscreen {
        output: output.name,
        is_enabled: current,
    }))
}

fn set_kscreen_hdr(output: &str, is_enabled: bool) -> Result<()> {
    let value = if is_enabled { "enable" } else { "disable" };
    run(KSCREEN, &[&format!("output.{output}.hdr.{value}")]).map(|_| ())
}

pub fn set_performance_power() -> Result<Option<PowerRestore>> {
    let current = run(POWER, &["get"])?.trim().to_owned();
    if current == PERFORMANCE {
        return Ok(None);
    }
    run(POWER, &["set", PERFORMANCE])?;
    Ok(Some(PowerRestore::PowerProfiles { profile: current }))
}

pub fn restore_mode(restore: &DisplayRestore) -> Result<()> {
    match restore {
        DisplayRestore::Kscreen { output, mode_id } => {
            let is_safe_id = mode_id
                .chars()
                .all(|character| character.is_ascii_alphanumeric() || "-_x@.".contains(character));
            if !is_safe_output_name(output) || !is_safe_id {
                return Err(SystemError::Tool {
                    tool: KSCREEN,
                    detail: "unexpected restore record".to_owned(),
                });
            }
            run(KSCREEN, &[&format!("output.{output}.mode.{mode_id}")]).map(|_| ())
        }
        DisplayRestore::RegistryMode => Ok(()),
    }
}

pub fn restore_hdr(restore: &HdrRestore) -> Result<()> {
    match restore {
        HdrRestore::Kscreen { output, is_enabled } if is_safe_output_name(output) => {
            set_kscreen_hdr(output, *is_enabled)
        }
        _ => Ok(()),
    }
}

pub fn restore_power(restore: &PowerRestore) -> Result<()> {
    match restore {
        PowerRestore::PowerProfiles { profile }
            if ["performance", "balanced", "power-saver"].contains(&profile.as_str()) =>
        {
            run(POWER, &["set", profile]).map(|_| ())
        }
        _ => Ok(()),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Shaped like libkscreen's ConfigSerializer output.
    const CONFIG: &str = r#"{
        "outputs": [
            { "id": 1, "name": "eDP-1", "connected": true, "enabled": true, "priority": 2,
              "currentModeId": "1",
              "modes": [ { "id": "1", "name": "1280x800@60", "size": { "width": 1280, "height": 800 }, "refreshRate": 60.0 } ] },
            { "id": 2, "name": "HDMI-A-1", "connected": false, "enabled": false,
              "modes": [] },
            { "id": 3, "name": "DP-1", "connected": true, "enabled": true, "priority": 1,
              "currentModeId": "7", "hdr": false,
              "modes": [
                { "id": "7", "name": "2560x1440@144", "size": { "width": 2560, "height": 1440 }, "refreshRate": 143.912 },
                { "id": "8", "name": "1920x1080@60", "size": { "width": 1920, "height": 1080 }, "refreshRate": 59.94 },
                { "id": 9, "size": { "width": 1920, "height": 1080 }, "refreshRate": "fast" }
              ] }
        ]
    }"#;

    #[test]
    fn the_primary_output_and_its_modes_are_read() {
        let output = main_output(CONFIG).unwrap();
        assert_eq!(output.name, "DP-1");
        assert_eq!(output.current_mode_id.as_deref(), Some("7"));
        assert_eq!(output.is_hdr_enabled, Some(false));
        assert_eq!(
            output.modes,
            [
                (
                    "7".to_owned(),
                    DisplayMode {
                        width: 2560,
                        height: 1440,
                        refresh_hz: 144
                    }
                ),
                (
                    "8".to_owned(),
                    DisplayMode {
                        width: 1920,
                        height: 1080,
                        refresh_hz: 60
                    }
                ),
            ]
        );
    }

    #[test]
    fn output_names_that_could_split_an_argument_are_refused() {
        assert!(is_safe_output_name("HDMI-A-1"));
        assert!(!is_safe_output_name("DP-1.mode.3"));
        assert!(!is_safe_output_name(""));
    }

    /// A hwmon class folder with a CPU sensor and an amdgpu power cap.
    fn hwmon() -> tempfile::TempDir {
        let root = tempfile::tempdir().unwrap();
        let cpu = root.path().join("hwmon0");
        std::fs::create_dir(&cpu).unwrap();
        std::fs::write(cpu.join("name"), "k10temp\n").unwrap();
        let gpu = root.path().join("hwmon1");
        std::fs::create_dir(&gpu).unwrap();
        std::fs::write(gpu.join("name"), "amdgpu\n").unwrap();
        std::fs::write(gpu.join("power1_cap"), "15000000\n").unwrap();
        std::fs::write(gpu.join("power1_cap_min"), "4000000\n").unwrap();
        std::fs::write(gpu.join("power1_cap_max"), "30000000\n").unwrap();
        root
    }

    #[test]
    fn the_amdgpu_power_cap_is_found_and_read_in_watts() {
        let root = hwmon();
        let cap = power_cap_in(root.path()).unwrap();
        assert_eq!(cap, root.path().join("hwmon1").join("power1_cap"));
        assert_eq!(
            read_limit(&cap),
            Some(PowerLimit {
                min_watts: 4,
                max_watts: 30,
                current_watts: 15,
            })
        );
    }

    #[test]
    fn a_power_limit_is_set_in_range_and_put_back() {
        let root = hwmon();
        let cap = root.path().join("hwmon1").join("power1_cap");
        assert!(set_power_limit_in(root.path(), 31).is_err());
        assert!(set_power_limit_in(root.path(), 15).unwrap().is_none());
        let restore = set_power_limit_in(root.path(), 8).unwrap().unwrap();
        assert_eq!(std::fs::read_to_string(&cap).unwrap(), "8000000");
        restore_power_limit_in(root.path(), &restore).unwrap();
        assert_eq!(std::fs::read_to_string(&cap).unwrap(), "15000000");
    }

    #[test]
    fn a_restore_record_cannot_write_outside_the_hwmon_class() {
        let root = hwmon();
        let outside = tempfile::tempdir().unwrap();
        let target = outside.path().join("hwmon9").join("power1_cap");
        std::fs::create_dir(target.parent().unwrap()).unwrap();
        std::fs::write(&target, "1").unwrap();
        for path in [target.clone(), root.path().join("hwmon1").join("name")] {
            let restore = PowerLimitRestore::Hwmon {
                path,
                microwatts: 5,
            };
            assert!(restore_power_limit_in(root.path(), &restore).is_err());
        }
        assert_eq!(std::fs::read_to_string(&target).unwrap(), "1");
    }
}
