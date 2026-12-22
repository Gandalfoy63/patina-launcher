//! Starting the new Patina after an update, inside its AppImage.
//!
//! Tauri's own restart starts the file with this process's environment and
//! arguments. Both are wrong here: the environment points at the libraries of
//! the version being replaced, and `--minimized` would bring Patina back
//! hidden in the tray. This one replaces the process, which also keeps the
//! login session alive: that session ends with the program it started.

use std::ffi::OsString;
use std::os::unix::process::CommandExt;
use std::path::PathBuf;

use tauri::{AppHandle, Manager};

use crate::big_picture::BIG_PICTURE_FLAG;
use crate::state::AppState;

/// The AppImage this process runs from.
fn app_image() -> Option<PathBuf> {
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

/// The old version's files stay in use for as long as anything holds them
/// open, and the AppImage's start program leaves such a handle behind.
fn close_files_on_exec() -> std::io::Result<()> {
    for entry in std::fs::read_dir("/proc/self/fd")? {
        let Some(number) = entry?
            .file_name()
            .to_str()
            .and_then(|name| name.parse::<i32>().ok())
        else {
            continue;
        };
        if number <= 2 {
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

/// Replaces this process with the AppImage now at its path. Returns only when
/// that failed.
pub fn into_new_version(app: &AppHandle) -> std::io::Error {
    let Some(file) = app_image() else {
        return std::io::Error::new(std::io::ErrorKind::NotFound, "not started from an AppImage");
    };
    if let Err(error) = file.metadata() {
        return error;
    }
    let mut command = crate::host::command(&file);
    command.args(arguments(app.state::<AppState>().big_picture.is_on()));
    for (name, value) in crate::web_engine::chosen_by_the_player() {
        command.env(name, value);
    }
    if let Ok(home) = app.path().home_dir() {
        command.current_dir(home);
    }
    if let Err(error) = close_files_on_exec() {
        tracing::warn!(%error, "could not list the open files");
    }
    tracing::info!(file = %file.display(), "starting the new version");
    app.cleanup_before_exit();
    command.exec()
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
