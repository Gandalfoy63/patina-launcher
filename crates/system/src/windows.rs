//! Win32: `ChangeDisplaySettingsExW` for the main display's mode, the
//! advanced colour state of the main display for HDR, and the active power
//! scheme, switched to High performance.

use std::mem::size_of;
use std::ptr::{null, null_mut};

use windows_sys::Win32::Devices::Display::{
    DISPLAYCONFIG_DEVICE_INFO_GET_ADVANCED_COLOR_INFO,
    DISPLAYCONFIG_DEVICE_INFO_SET_ADVANCED_COLOR_STATE, DISPLAYCONFIG_GET_ADVANCED_COLOR_INFO,
    DISPLAYCONFIG_MODE_INFO, DISPLAYCONFIG_MODE_INFO_TYPE_SOURCE, DISPLAYCONFIG_PATH_INFO,
    DISPLAYCONFIG_SET_ADVANCED_COLOR_STATE, DisplayConfigGetDeviceInfo, DisplayConfigSetDeviceInfo,
    GetDisplayConfigBufferSizes, QDC_ONLY_ACTIVE_PATHS, QueryDisplayConfig,
};
use windows_sys::Win32::Foundation::{ERROR_SUCCESS, LUID, LocalFree};
use windows_sys::Win32::Graphics::Gdi::{
    CDS_FULLSCREEN, CDS_TEST, ChangeDisplaySettingsExW, DEVMODEW, DISP_CHANGE_SUCCESSFUL,
    DM_DISPLAYFREQUENCY, DM_PELSHEIGHT, DM_PELSWIDTH, ENUM_CURRENT_SETTINGS, EnumDisplaySettingsW,
};
use windows_sys::Win32::System::Power::{PowerGetActiveScheme, PowerSetActiveScheme};
use windows_sys::Win32::System::SystemServices::GUID_MIN_POWER_SAVINGS;
use windows_sys::core::GUID;

use crate::{
    Capabilities, DisplayMode, DisplayRestore, HdrRestore, PowerRestore, Result, SystemError,
};

/// `DISPLAYCONFIG_GET_ADVANCED_COLOR_INFO` bit fields (wingdi.h).
const ADVANCED_COLOR_SUPPORTED: u32 = 1;
const ADVANCED_COLOR_ENABLED: u32 = 1 << 1;
/// `DISPLAYCONFIG_SET_ADVANCED_COLOR_STATE`: `enableAdvancedColor`.
const ENABLE_ADVANCED_COLOR: u32 = 1;

fn failed(tool: &'static str, code: impl std::fmt::Display) -> SystemError {
    SystemError::Tool {
        tool,
        detail: format!("error {code}"),
    }
}

fn empty_devmode() -> DEVMODEW {
    // SAFETY: DEVMODEW is plain data; all zeroes is a valid value.
    let mut mode: DEVMODEW = unsafe { std::mem::zeroed() };
    mode.dmSize = u16::try_from(size_of::<DEVMODEW>()).expect("DEVMODEW fits in u16");
    mode
}

/// Mode `index` of the main display, or the current one.
fn devmode(index: u32) -> Option<DEVMODEW> {
    let mut mode = empty_devmode();
    // SAFETY: a null device name is the main display, and `mode` is a
    // DEVMODEW with dmSize set, which the call fills in.
    let is_found = unsafe { EnumDisplaySettingsW(null(), index, &mut mode) } != 0;
    is_found.then_some(mode)
}

fn mode_of(devmode: &DEVMODEW) -> DisplayMode {
    DisplayMode {
        width: devmode.dmPelsWidth,
        height: devmode.dmPelsHeight,
        refresh_hz: devmode.dmDisplayFrequency,
    }
}

pub fn capabilities() -> Capabilities {
    let mut modes = Vec::new();
    let mut index = 0;
    while let Some(mode) = devmode(index) {
        modes.push(mode_of(&mode));
        index += 1;
    }
    modes.sort_by(|a, b| b.cmp(a));
    modes.dedup();
    Capabilities {
        modes,
        current_mode: devmode(ENUM_CURRENT_SETTINGS).map(|mode| mode_of(&mode)),
        can_set_hdr: main_target()
            .and_then(|(adapter, target)| advanced_color(adapter, target))
            .is_ok_and(|value| value & ADVANCED_COLOR_SUPPORTED != 0),
        can_set_power: active_scheme().is_ok(),
        // No documented Windows interface sets a processor or graphics
        // power limit without a vendor driver.
        power_limit: None,
    }
}

pub fn set_power_limit(_: u32) -> Result<Option<crate::PowerLimitRestore>> {
    Err(SystemError::Unavailable("power limits"))
}

pub fn restore_power_limit(_: &crate::PowerLimitRestore) -> Result<()> {
    Ok(())
}

pub fn set_mode(mode: DisplayMode) -> Result<Option<DisplayRestore>> {
    let current =
        devmode(ENUM_CURRENT_SETTINGS).ok_or(SystemError::Unavailable("display modes"))?;
    if mode_of(&current) == mode {
        return Ok(None);
    }
    let mut wanted = current;
    wanted.dmPelsWidth = mode.width;
    wanted.dmPelsHeight = mode.height;
    wanted.dmDisplayFrequency = mode.refresh_hz;
    wanted.dmFields = DM_PELSWIDTH | DM_PELSHEIGHT | DM_DISPLAYFREQUENCY;
    for flags in [CDS_TEST, CDS_FULLSCREEN] {
        // SAFETY: a null device name is the main display; `wanted` is a
        // valid DEVMODEW copied from the current settings.
        let result =
            unsafe { ChangeDisplaySettingsExW(null(), &wanted, null_mut(), flags, null()) };
        if result != DISP_CHANGE_SUCCESSFUL {
            return Err(if flags == CDS_TEST {
                SystemError::NoSuchMode(mode.to_string())
            } else {
                failed("ChangeDisplaySettingsExW", result)
            });
        }
    }
    Ok(Some(DisplayRestore::RegistryMode))
}

pub fn restore_mode(restore: &DisplayRestore) -> Result<()> {
    if *restore != DisplayRestore::RegistryMode {
        return Ok(());
    }
    // SAFETY: a null mode tells Windows to return to the registry's mode.
    let result = unsafe { ChangeDisplaySettingsExW(null(), null(), null_mut(), 0, null()) };
    if result != DISP_CHANGE_SUCCESSFUL {
        return Err(failed("ChangeDisplaySettingsExW", result));
    }
    Ok(())
}

/// The adapter and target of the display at the desktop origin, the main one.
fn main_target() -> Result<(LUID, u32)> {
    let (mut path_count, mut mode_count) = (0_u32, 0_u32);
    // SAFETY: both counts are valid out pointers.
    let status = unsafe {
        GetDisplayConfigBufferSizes(QDC_ONLY_ACTIVE_PATHS, &mut path_count, &mut mode_count)
    };
    if status != ERROR_SUCCESS {
        return Err(failed("GetDisplayConfigBufferSizes", status));
    }
    let mut paths = vec![DISPLAYCONFIG_PATH_INFO::default(); path_count as usize];
    let mut modes = vec![DISPLAYCONFIG_MODE_INFO::default(); mode_count as usize];
    // SAFETY: the arrays hold the element counts passed with them, and a
    // null topology is required with QDC_ONLY_ACTIVE_PATHS.
    let status = unsafe {
        QueryDisplayConfig(
            QDC_ONLY_ACTIVE_PATHS,
            &mut path_count,
            paths.as_mut_ptr(),
            &mut mode_count,
            modes.as_mut_ptr(),
            null_mut(),
        )
    };
    if status != ERROR_SUCCESS {
        return Err(failed("QueryDisplayConfig", status));
    }
    paths.truncate(path_count as usize);
    modes.truncate(mode_count as usize);
    let is_at_origin = |path: &DISPLAYCONFIG_PATH_INFO| {
        // SAFETY: modeInfoIdx is the union member QueryDisplayConfig fills
        // without QDC_VIRTUAL_MODE_AWARE.
        let index = unsafe { path.sourceInfo.Anonymous.modeInfoIdx } as usize;
        modes.get(index).is_some_and(|mode| {
            // SAFETY: an entry of type SOURCE holds a source mode.
            mode.infoType == DISPLAYCONFIG_MODE_INFO_TYPE_SOURCE
                && unsafe {
                    mode.Anonymous.sourceMode.position.x == 0
                        && mode.Anonymous.sourceMode.position.y == 0
                }
        })
    };
    let path = paths
        .iter()
        .find(|path| is_at_origin(path))
        .or_else(|| paths.first())
        .ok_or(SystemError::Unavailable("a display"))?;
    Ok((path.targetInfo.adapterId, path.targetInfo.id))
}

fn header_size<T>() -> u32 {
    u32::try_from(size_of::<T>()).expect("packets are small")
}

fn advanced_color(adapter: LUID, target: u32) -> Result<u32> {
    let mut info = DISPLAYCONFIG_GET_ADVANCED_COLOR_INFO::default();
    info.header.r#type = DISPLAYCONFIG_DEVICE_INFO_GET_ADVANCED_COLOR_INFO;
    info.header.size = header_size::<DISPLAYCONFIG_GET_ADVANCED_COLOR_INFO>();
    info.header.adapterId = adapter;
    info.header.id = target;
    // SAFETY: the header names this packet's type and size.
    let status = unsafe { DisplayConfigGetDeviceInfo(&mut info.header) };
    if status != 0 {
        return Err(failed("DisplayConfigGetDeviceInfo", status));
    }
    // SAFETY: `value` covers the whole bit field union.
    Ok(unsafe { info.Anonymous.value })
}

fn set_advanced_color(adapter: LUID, target: u32, is_enabled: bool) -> Result<()> {
    let mut state = DISPLAYCONFIG_SET_ADVANCED_COLOR_STATE::default();
    state.header.r#type = DISPLAYCONFIG_DEVICE_INFO_SET_ADVANCED_COLOR_STATE;
    state.header.size = header_size::<DISPLAYCONFIG_SET_ADVANCED_COLOR_STATE>();
    state.header.adapterId = adapter;
    state.header.id = target;
    state.Anonymous.value = if is_enabled { ENABLE_ADVANCED_COLOR } else { 0 };
    // SAFETY: the header names this packet's type and size.
    let status = unsafe { DisplayConfigSetDeviceInfo(&state.header) };
    if status != 0 {
        return Err(failed("DisplayConfigSetDeviceInfo", status));
    }
    Ok(())
}

pub fn set_hdr(is_enabled: bool) -> Result<Option<HdrRestore>> {
    let (adapter, target) = main_target()?;
    let value = advanced_color(adapter, target)?;
    if value & ADVANCED_COLOR_SUPPORTED == 0 {
        return Err(SystemError::Unavailable("HDR on this display"));
    }
    let was_enabled = value & ADVANCED_COLOR_ENABLED != 0;
    if was_enabled == is_enabled {
        return Ok(None);
    }
    set_advanced_color(adapter, target, is_enabled)?;
    Ok(Some(HdrRestore::Windows {
        adapter_low: adapter.LowPart,
        adapter_high: adapter.HighPart,
        target_id: target,
        is_enabled: was_enabled,
    }))
}

pub fn restore_hdr(restore: &HdrRestore) -> Result<()> {
    match restore {
        HdrRestore::Windows {
            adapter_low,
            adapter_high,
            target_id,
            is_enabled,
        } => {
            let adapter = LUID {
                LowPart: *adapter_low,
                HighPart: *adapter_high,
            };
            set_advanced_color(adapter, *target_id, *is_enabled)
        }
        HdrRestore::Kscreen { .. } => Ok(()),
    }
}

fn guid_to_hex(guid: &GUID) -> String {
    let tail = guid
        .data4
        .iter()
        .map(|byte| format!("{byte:02x}"))
        .collect::<String>();
    format!(
        "{:08x}{:04x}{:04x}{tail}",
        guid.data1, guid.data2, guid.data3
    )
}

fn guid_from_hex(text: &str) -> Option<GUID> {
    let is_hex = text.len() == 32 && text.chars().all(|character| character.is_ascii_hexdigit());
    is_hex.then(|| GUID::from_u128(u128::from_str_radix(text, 16).expect("checked to be hex")))
}

fn active_scheme() -> Result<GUID> {
    let mut scheme: *mut GUID = null_mut();
    // SAFETY: a null root key reads the system's schemes; `scheme` is an
    // out pointer the call sets to memory freed below with LocalFree.
    let status = unsafe { PowerGetActiveScheme(null_mut(), &mut scheme) };
    if status != ERROR_SUCCESS || scheme.is_null() {
        return Err(failed("PowerGetActiveScheme", status));
    }
    // SAFETY: on success `scheme` points to a GUID.
    let guid = unsafe { *scheme };
    // SAFETY: the buffer came from PowerGetActiveScheme, which says to free it with LocalFree.
    unsafe { LocalFree(scheme.cast()) };
    Ok(guid)
}

fn set_scheme(scheme: &GUID) -> Result<()> {
    // SAFETY: a null root key sets the system's scheme; `scheme` is a valid GUID.
    let status = unsafe { PowerSetActiveScheme(null_mut(), scheme) };
    if status != ERROR_SUCCESS {
        return Err(failed("PowerSetActiveScheme", status));
    }
    Ok(())
}

pub fn set_performance_power() -> Result<Option<PowerRestore>> {
    let current = active_scheme()?;
    let high_performance = GUID_MIN_POWER_SAVINGS;
    if guid_to_hex(&current) == guid_to_hex(&high_performance) {
        return Ok(None);
    }
    set_scheme(&high_performance)?;
    Ok(Some(PowerRestore::Windows {
        scheme: guid_to_hex(&current),
    }))
}

pub fn restore_power(restore: &PowerRestore) -> Result<()> {
    match restore {
        PowerRestore::Windows { scheme } => {
            let guid = guid_from_hex(scheme).ok_or(SystemError::Tool {
                tool: "PowerSetActiveScheme",
                detail: "unexpected restore record".to_owned(),
            })?;
            set_scheme(&guid)
        }
        PowerRestore::PowerProfiles { .. } => Ok(()),
    }
}
