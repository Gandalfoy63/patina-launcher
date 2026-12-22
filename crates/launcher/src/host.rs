//! Programs outside Patina: games, emulators, scripts, the browser. On Linux
//! they must not inherit the variables of the AppImage Patina runs from.

use std::process::Command;

use tauri::AppHandle;
use tauri_plugin_opener::OpenerExt;

type OpenResult = Result<(), tauri_plugin_opener::Error>;

/// A command that starts with the system's own environment.
pub fn command(program: impl AsRef<std::ffi::OsStr>) -> Command {
    #[cfg_attr(not(target_os = "linux"), expect(unused_mut))]
    let mut command = Command::new(program);
    #[cfg(target_os = "linux")]
    patina_system::appimage::leave(&mut command);
    command
}

/// The same, awaited by tokio.
pub fn async_command(program: impl AsRef<std::ffi::OsStr>) -> tokio::process::Command {
    command(program).into()
}

/// Opens an address, or a store link such as `steam://`, with the system's
/// default program.
pub fn open_url(app: &AppHandle, url: &str) -> OpenResult {
    #[cfg(target_os = "linux")]
    if patina_system::appimage::is_running() {
        return xdg_open(url.as_ref());
    }
    app.opener().open_url(url, None::<&str>)?;
    Ok(())
}

/// Opens a file or a folder with the system's default program.
pub fn open_path(app: &AppHandle, path: &std::path::Path) -> OpenResult {
    #[cfg(target_os = "linux")]
    if patina_system::appimage::is_running() {
        return xdg_open(path.as_os_str());
    }
    app.opener()
        .open_path(path.to_string_lossy(), None::<&str>)?;
    Ok(())
}

/// The opener plugin starts `xdg-open` with this process's environment, so
/// inside an AppImage Patina starts it itself.
#[cfg(target_os = "linux")]
fn xdg_open(target: &std::ffi::OsStr) -> OpenResult {
    use std::process::Stdio;

    let mut child = command("xdg-open")
        .arg(target)
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn()?;
    // Reaps it: xdg-open may stay as long as the program it opened.
    std::thread::spawn(move || {
        if let Err(error) = child.wait() {
            tracing::warn!(?error, "could not wait for xdg-open");
        }
    });
    Ok(())
}
