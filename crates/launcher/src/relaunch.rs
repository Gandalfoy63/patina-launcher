//! Starting the new Patina after an update, inside its AppImage.
//!
//! Tauri's own restart starts the file with this process's environment and
//! arguments. Both are wrong here: the environment points at the libraries of
//! the version being replaced, and `--minimized` would bring Patina back
//! hidden in the tray. This one replaces the process, which also keeps the
//! login session alive: that session ends with the program it started.
//!
//! The process becomes a supervisor first: the old version's own code, still
//! readable from the files it runs from, which starts the new version and
//! brings the old one back when that fails (`update_supervisor`).

use std::ffi::OsString;
use std::os::unix::process::CommandExt;
use std::path::{Path, PathBuf};
use std::process::Command;

use tauri::{AppHandle, Manager};

use crate::big_picture::BIG_PICTURE_FLAG;
use crate::state::AppState;

/// `patina --supervise-update <update folder> <AppImage> [--big-picture]`.
pub const SUPERVISE_FLAG: &str = "--supervise-update";

/// AppImageLauncher can open AppImages in place of the system. It would hide
/// how the new version ends, and may ask a question first.
const SKIP_LAUNCHER_VARIABLE: &str = "APPIMAGELAUNCHER_DISABLE";
/// Any value works; this one tells Patina's own from the player's.
const SKIP_LAUNCHER_VALUE: &str = "patina";

pub fn skip_launcher(command: &mut Command) {
    if std::env::var_os(SKIP_LAUNCHER_VARIABLE).is_none() {
        command.env(SKIP_LAUNCHER_VARIABLE, SKIP_LAUNCHER_VALUE);
    }
}

/// The AppImage this process runs from.
pub fn app_image() -> Option<PathBuf> {
    std::env::var_os("APPIMAGE")
        .map(PathBuf::from)
        .filter(|path| path.is_absolute())
}

/// What to start the new version with. Everything this process was started
/// for is done: a link is not opened twice, and the window shows.
fn arguments(is_big_picture: bool) -> Vec<OsString> {
    if is_big_picture {
        vec![BIG_PICTURE_FLAG.into()]
    } else {
        Vec::new()
    }
}

/// Which open files the next program gets.
#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Keep {
    /// The old version's files stay in use for as long as anything holds them
    /// open, and the AppImage's start program leaves such a handle behind.
    None,
    /// That handle: a program that runs from this AppImage still needs it.
    /// It is a pipe, and the only one not already marked to close.
    MountPipe,
}

pub fn close_files_on_exec(keep: Keep) -> std::io::Result<()> {
    for entry in std::fs::read_dir("/proc/self/fd")? {
        let entry = entry?;
        let Some(number) = entry
            .file_name()
            .to_str()
            .and_then(|name| name.parse::<i32>().ok())
        else {
            continue;
        };
        if number <= 2 {
            continue;
        }
        let is_pipe = std::fs::read_link(entry.path())
            .is_ok_and(|target| target.as_os_str().as_encoded_bytes().starts_with(b"pipe:"));
        if keep == Keep::MountPipe && is_pipe {
            continue;
        }
        // SAFETY: only used for this one call. A handle another thread closed
        // meanwhile makes it fail, which changes nothing.
        let handle = unsafe { std::os::fd::BorrowedFd::borrow_raw(number) };
        if let Err(error) = rustix::io::fcntl_setfd(handle, rustix::io::FdFlags::CLOEXEC) {
            tracing::debug!(number, %error, "could not mark a file to close");
        }
    }
    Ok(())
}

/// A command that starts an AppImage as if from the menu.
pub fn app_image_command(file: &Path, is_big_picture: bool) -> Command {
    let mut command = crate::host::command(file);
    command.args(arguments(is_big_picture));
    skip_launcher(&mut command);
    for (name, value) in crate::web_engine::chosen_by_the_player() {
        command.env(name, value);
    }
    if let Some(home) = dirs::home_dir() {
        command.current_dir(home);
    }
    command
}

/// Replaces this process with an AppImage. Returns only when that failed.
pub fn become_app_image(file: &Path, is_big_picture: bool) -> std::io::Error {
    if let Err(error) = file.metadata() {
        return error;
    }
    let mut command = app_image_command(file, is_big_picture);
    if let Err(error) = close_files_on_exec(Keep::None) {
        tracing::warn!(%error, "could not list the open files");
    }
    command.exec()
}

/// Replaces this process with the new version, watched over by this one's own
/// code. Returns only when neither could start.
pub fn into_new_version(app: &AppHandle, folder: &Path, file: &Path) -> std::io::Error {
    let is_big_picture = app.state::<AppState>().big_picture.is_on();
    app.cleanup_before_exit();
    match std::env::current_exe() {
        Ok(program) => {
            let mut command = Command::new(program);
            command.arg(SUPERVISE_FLAG).arg(folder).arg(file);
            command.args(arguments(is_big_picture));
            if let Err(error) = close_files_on_exec(Keep::MountPipe) {
                tracing::warn!(%error, "could not list the open files");
            }
            tracing::info!("handing over to the new version");
            let error = command.exec();
            tracing::error!(%error, "could not watch over the new version");
        }
        Err(error) => tracing::error!(%error, "could not find this program"),
    }
    become_app_image(file, is_big_picture)
}

/// Call first in `main`, while the process has one thread. The variable was
/// for this start only: AppImages the person opens from Patina open as usual.
pub fn forget_start_variables() {
    if std::env::var_os(SKIP_LAUNCHER_VARIABLE).is_some_and(|value| value == SKIP_LAUNCHER_VALUE) {
        // SAFETY: called before any other thread exists, as documented.
        unsafe { std::env::remove_var(SKIP_LAUNCHER_VARIABLE) };
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn comes_back_visible_and_in_the_same_mode() {
        assert!(arguments(false).is_empty());
        assert_eq!(arguments(true), [BIG_PICTURE_FLAG]);
    }
}
