//! Controller remapping (section 8.14): the layout rules in `mapper`, and a
//! backend per platform that grabs the pad and replays it through virtual
//! devices. Layouts are data only, never code.

pub mod mapper;

#[cfg(target_os = "linux")]
pub mod linux;
#[cfg(windows)]
pub mod windows;

#[derive(Debug, thiserror::Error)]
pub enum InputError {
    /// The device node cannot be opened by this user.
    #[error("no access to {0}")]
    NoAccess(String),
    #[error("the controller was disconnected")]
    DeviceGone,
    #[error("remapping is not available on this system")]
    Unsupported,
    #[error(transparent)]
    Io(#[from] std::io::Error),
}
