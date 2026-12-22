//! Mods: unpacking a mod into its own staging folder, load order and
//! conflicts between mods, and the overlay plan that shows the enabled mods
//! to a game without touching its folder (`docs/decisions.md`).

pub mod cheats;
pub mod command_line;
pub mod conflicts;
pub mod deploy;
#[cfg(target_os = "linux")]
pub mod linux;
pub mod plan;
pub mod staging;
#[cfg(windows)]
pub mod windows;

use std::path::PathBuf;

/// `patina --with-mods <plan> -- <command>` runs a command with the mods
/// of a plan, for games another app starts (a Steam launch option).
pub const WITH_MODS_FLAG: &str = "--with-mods";

#[derive(Debug, thiserror::Error)]
pub enum ModError {
    #[error("could not read or write {path}")]
    Io {
        path: PathBuf,
        #[source]
        source: std::io::Error,
    },
    #[error("{0}")]
    Archive(#[from] patina_importers::archive::ArchiveError),
    #[error("mods come as .zip or .7z archives")]
    UnsupportedArchive,
    #[error("the mod has no files")]
    Empty,
    #[error("the overlay plan is not valid: {0}")]
    InvalidPlan(String),
    #[error("could not show the mods to the game: {0}")]
    Mount(#[source] std::io::Error),
}

pub type Result<T> = std::result::Result<T, ModError>;

pub(crate) fn io_error(path: impl Into<PathBuf>) -> impl FnOnce(std::io::Error) -> ModError {
    let path = path.into();
    move |source| ModError::Io { path, source }
}
