//! The processes that have a window on screen, so the launcher can tell a
//! game that started from one a person can see. Linux lists X11 windows,
//! which Proton and Wine games use; native Wayland windows are not visible
//! to other apps.

/// Process ids that own a visible top-level window, or `None` when this
/// desktop does not tell.
#[cfg(target_os = "linux")]
pub fn owners() -> Option<Vec<u32>> {
    use x11rb::connection::Connection;
    use x11rb::protocol::xproto::{AtomEnum, ConnectionExt};

    /// More windows than any desktop shows at once.
    const MAX_WINDOWS: u32 = 1024;

    let (connection, screen) = x11rb::connect(None).ok()?;
    let atom = |name: &[u8]| Some(connection.intern_atom(false, name).ok()?.reply().ok()?.atom);
    let client_list = atom(b"_NET_CLIENT_LIST")?;
    let window_pid = atom(b"_NET_WM_PID")?;
    let root = connection.setup().roots.get(screen)?.root;
    let windows = connection
        .get_property(false, root, client_list, AtomEnum::WINDOW, 0, MAX_WINDOWS)
        .ok()?
        .reply()
        .ok()?;
    let owners = windows
        .value32()?
        .filter_map(|window| {
            // A window may close meanwhile: it is skipped.
            connection
                .get_property(false, window, window_pid, AtomEnum::CARDINAL, 0, 1)
                .ok()?
                .reply()
                .ok()?
                .value32()?
                .next()
        })
        .collect();
    Some(owners)
}

#[cfg(windows)]
pub fn owners() -> Option<Vec<u32>> {
    use windows_sys::Win32::Foundation::{HWND, LPARAM};
    use windows_sys::Win32::UI::WindowsAndMessaging::{
        EnumWindows, GetWindowThreadProcessId, IsWindowVisible,
    };
    use windows_sys::core::BOOL;

    unsafe extern "system" fn collect(window: HWND, owners: LPARAM) -> BOOL {
        // SAFETY: `owners` is the vector below, alive and unshared for the
        // whole `EnumWindows` call.
        let owners = unsafe { &mut *(owners as *mut Vec<u32>) };
        // SAFETY: plain queries on the handle Windows just gave.
        if unsafe { IsWindowVisible(window) } != 0 {
            let mut process = 0;
            // SAFETY: `process` is valid for the write.
            unsafe { GetWindowThreadProcessId(window, &mut process) };
            owners.push(process);
        }
        1
    }

    let mut owners: Vec<u32> = Vec::new();
    // SAFETY: the callback only runs during this call.
    let is_listed =
        unsafe { EnumWindows(Some(collect), std::ptr::from_mut(&mut owners) as LPARAM) } != 0;
    is_listed.then_some(owners)
}
