//! Emulators: which ones Patina knows, where their official releases live,
//! how they are installed and kept apart from each other, which system files
//! they need, and how a game is started with them.
//!
//! Network access stays in the launcher; this crate is pure and testable.

pub mod archive;
pub mod compat_list;
pub mod game_settings;
mod ini;
pub mod install;
pub mod launch;
pub mod pcsx2;
pub mod quick_resume;
pub mod registry;
pub mod release;
pub mod requirements;
pub mod retroarch;
pub mod rom_patch;
pub mod save_states;
pub mod shader_cache;
pub mod shaders;
pub mod switch_content;
pub mod system_files;

pub use registry::{EMULATORS, EmulatorInfo};

/// The operating systems Patina ships on.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Os {
    Linux,
    Windows,
}

impl Os {
    pub const fn current() -> Self {
        if cfg!(windows) {
            Self::Windows
        } else {
            Self::Linux
        }
    }
}

#[derive(Debug, thiserror::Error)]
pub enum EmulatorError {
    #[error("{0} has no official download for this system")]
    NoPackage(String),
    #[error("could not read or write {path}")]
    Io {
        path: std::path::PathBuf,
        #[source]
        source: std::io::Error,
    },
    #[error("the archive is damaged or unsupported: {0}")]
    Archive(String),
    #[error("the archive tries to write outside its folder: {0}")]
    UnsafeEntry(String),
    #[error("the download does not match the published checksum")]
    ChecksumMismatch,
    #[error("the download size does not match the published size")]
    SizeMismatch,
    #[error("could not find {0} in the downloaded files")]
    ExecutableMissing(String),
    #[error("the file is not a {0}")]
    WrongFile(&'static str),
}

pub type Result<T> = std::result::Result<T, EmulatorError>;

pub(crate) fn io_error(path: &std::path::Path) -> impl FnOnce(std::io::Error) -> EmulatorError {
    let path = path.to_owned();
    move |source| EmulatorError::Io { path, source }
}
