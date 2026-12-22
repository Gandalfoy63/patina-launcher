//! This computer's hardware as shared emulator data cares about: the GPU
//! family (driver-specific shader caches match on it) and the kind of
//! computer (settings presets: Steam Deck, low end, high end).

use patina_core::emulator_data::{GpuFamily, GpuVendor, HardwarePreset};
use serde::Serialize;
use ts_rs::TS;

/// Below either, a PC gets the low-end preset.
const LOW_END_MAX_RAM_BYTES: u64 = 12 * 1024 * 1024 * 1024;
const LOW_END_MAX_THREADS: usize = 6;

#[derive(Debug, Clone, PartialEq, Eq, Serialize, TS)]
#[ts(export)]
pub struct HardwareInfo {
    pub cpu: String,
    pub cpu_threads: u32,
    #[ts(type = "number")]
    pub ram_bytes: u64,
    /// The display adapter's name, when the system gives one.
    pub gpu_name: Option<String>,
    pub gpu: Option<GpuFamily>,
    pub preset: HardwarePreset,
}

fn vendor_from_pci_id(id: u32) -> GpuVendor {
    match id {
        0x10de => GpuVendor::Nvidia,
        0x1002 | 0x1022 => GpuVendor::Amd,
        0x8086 => GpuVendor::Intel,
        _ => GpuVendor::Other,
    }
}

/// This computer's hardware, read once per run. Blocking the first time.
pub fn cached() -> &'static HardwareInfo {
    static HARDWARE: std::sync::OnceLock<HardwareInfo> = std::sync::OnceLock::new();
    HARDWARE.get_or_init(detect)
}

/// Blocking: reads the system's hardware lists.
fn detect() -> HardwareInfo {
    let (cpu, threads, ram_bytes) = match sysinfo::System::new() {
        Ok(mut system) => {
            system.refresh_cpu_list(sysinfo::CpuRefreshKind::nothing());
            system.refresh_memory();
            let cpu = system
                .cpus()
                .first()
                .map(|cpu| cpu.brand().trim().to_owned())
                .unwrap_or_default();
            (cpu, system.cpus().len(), system.total_memory())
        }
        Err(error) => {
            // Unknown hardware gets the high-end preset: nothing is held back.
            tracing::warn!(?error, "could not read this computer's CPU and memory");
            (String::new(), usize::MAX, u64::MAX)
        }
    };
    let (gpu_name, gpu) = detect_gpu();
    let preset = preset_for(
        crate::session::is_steam_deck(),
        ram_bytes,
        threads,
        gpu.as_ref(),
    );
    HardwareInfo {
        cpu,
        cpu_threads: u32::try_from(threads).unwrap_or(0),
        ram_bytes,
        gpu_name,
        gpu,
        preset,
    }
}

/// The settings preset for this computer. Intel graphics count as low end:
/// emulators that need presets struggle on integrated GPUs.
fn preset_for(
    is_steam_deck: bool,
    ram_bytes: u64,
    threads: usize,
    gpu: Option<&GpuFamily>,
) -> HardwarePreset {
    if is_steam_deck {
        return HardwarePreset::SteamDeck;
    }
    let is_integrated = gpu.is_some_and(|gpu| gpu.vendor == GpuVendor::Intel);
    if ram_bytes < LOW_END_MAX_RAM_BYTES || threads < LOW_END_MAX_THREADS || is_integrated {
        HardwarePreset::LowEnd
    } else {
        HardwarePreset::HighEnd
    }
}

/// The GPU the desktop runs on: the boot VGA device first, else the first
/// one with a driver. The kernel driver's name is the family.
#[cfg(target_os = "linux")]
fn detect_gpu() -> (Option<String>, Option<GpuFamily>) {
    let Ok(entries) = std::fs::read_dir("/sys/class/drm") else {
        return (None, None);
    };
    let mut cards: Vec<(bool, GpuFamily)> = entries
        .filter_map(|entry| entry.ok())
        .filter(|entry| {
            let name = entry.file_name();
            let name = name.to_string_lossy();
            // `card0`, not connectors such as `card0-DP-1`.
            name.strip_prefix("card")
                .is_some_and(|number| number.chars().all(|character| character.is_ascii_digit()))
        })
        .filter_map(|entry| {
            let device = entry.path().join("device");
            let vendor = std::fs::read_to_string(device.join("vendor")).ok()?;
            let vendor = u32::from_str_radix(vendor.trim().trim_start_matches("0x"), 16).ok()?;
            let driver = std::fs::read_link(device.join("driver")).ok()?;
            let driver = driver.file_name()?.to_string_lossy().to_ascii_lowercase();
            let is_boot = std::fs::read_to_string(device.join("boot_vga"))
                .is_ok_and(|text| text.trim() == "1");
            Some((
                is_boot,
                GpuFamily {
                    vendor: vendor_from_pci_id(vendor),
                    driver: driver.replace('_', "-"),
                },
            ))
        })
        .filter(|(_, family)| patina_core::emulator_data::is_valid_gpu_driver(&family.driver))
        .collect();
    cards.sort_by_key(|(is_boot, _)| !is_boot);
    (None, cards.into_iter().next().map(|(_, family)| family))
}

/// The first display adapter in the registry. Windows drivers ship per
/// vendor, so the vendor names the family.
#[cfg(windows)]
fn detect_gpu() -> (Option<String>, Option<GpuFamily>) {
    const DISPLAY_CLASS: &str =
        r"SYSTEM\CurrentControlSet\Control\Class\{4d36e968-e325-11ce-bfc1-08002be10318}";
    let Ok(class) = windows_registry::LOCAL_MACHINE.open(DISPLAY_CLASS) else {
        return (None, None);
    };
    let Ok(names) = class.keys() else {
        return (None, None);
    };
    for name in names {
        let Ok(adapter) = class.open(&name) else {
            continue;
        };
        let Ok(device_id) = adapter.get_string("MatchingDeviceId") else {
            continue;
        };
        let device_id = device_id.to_ascii_lowercase();
        let Some(vendor) = device_id
            .split_once("ven_")
            .and_then(|(_, rest)| u32::from_str_radix(rest.get(..4)?, 16).ok())
        else {
            continue;
        };
        let vendor = vendor_from_pci_id(vendor);
        // Microsoft's basic display driver is no GPU.
        if vendor == GpuVendor::Other {
            continue;
        }
        let gpu_name = adapter
            .get_string("DriverDesc")
            .ok()
            .map(|name| name.trim().to_owned());
        return (
            gpu_name,
            Some(GpuFamily {
                vendor,
                driver: vendor.as_str().to_owned(),
            }),
        );
    }
    (None, None)
}

#[cfg(not(any(target_os = "linux", windows)))]
fn detect_gpu() -> (Option<String>, Option<GpuFamily>) {
    (None, None)
}

#[cfg(test)]
mod tests {
    use super::*;

    const GIB: u64 = 1024 * 1024 * 1024;

    #[test]
    fn presets_follow_the_hardware() {
        let amd = GpuFamily {
            vendor: GpuVendor::Amd,
            driver: "amdgpu".to_owned(),
        };
        let intel = GpuFamily {
            vendor: GpuVendor::Intel,
            driver: "i915".to_owned(),
        };
        assert_eq!(
            preset_for(true, 16 * GIB, 8, Some(&amd)),
            HardwarePreset::SteamDeck
        );
        assert_eq!(
            preset_for(false, 32 * GIB, 16, Some(&amd)),
            HardwarePreset::HighEnd
        );
        assert_eq!(
            preset_for(false, 8 * GIB, 16, Some(&amd)),
            HardwarePreset::LowEnd
        );
        assert_eq!(
            preset_for(false, 32 * GIB, 4, Some(&amd)),
            HardwarePreset::LowEnd
        );
        assert_eq!(
            preset_for(false, 32 * GIB, 16, Some(&intel)),
            HardwarePreset::LowEnd
        );
        assert_eq!(
            preset_for(false, 32 * GIB, 16, None),
            HardwarePreset::HighEnd
        );
    }

    #[test]
    fn vendors_come_from_pci_ids() {
        assert_eq!(vendor_from_pci_id(0x10de), GpuVendor::Nvidia);
        assert_eq!(vendor_from_pci_id(0x1002), GpuVendor::Amd);
        assert_eq!(vendor_from_pci_id(0x8086), GpuVendor::Intel);
        assert_eq!(vendor_from_pci_id(0x1af4), GpuVendor::Other);
    }
}
