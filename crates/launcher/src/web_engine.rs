//! Settings for the AppImage's web engine, made before it starts.
//!
//! The AppImage carries Ubuntu's WebKitGTK, which Ubuntu patches to draw
//! without the graphics card on NVIDIA's own drivers, because older ones
//! crashed. Every frame then takes the processor: a trailer or a fade fills
//! a whole core. Recent drivers work, so the card is turned back on for them.

use std::path::Path;

const DRIVER_VERSION_FILE: &str = "/sys/module/nvidia/version";
/// The first driver line with explicit sync on Wayland.
const FIRST_GOOD_DRIVER: u32 = 555;

/// - The first undoes Ubuntu's patch.
/// - With it alone videos stay blank: their frames go through memory instead.
/// - Pictures and text are painted by the processor and put on screen by the
///   card. Painting them on the card too lost some of them now and then.
const VARIABLES: [&str; 3] = [
    "WEBKIT_FORCE_DMABUF_RENDERER",
    "WEBKIT_GST_DISABLE_GL_SINK",
    "WEBKIT_SKIA_ENABLE_CPU_RENDERING",
];

/// Set to "no" by the AppImage's start script: a new process for every media
/// plugin. The folder is new at each launch, so all are read each time, and
/// the window stands still meanwhile.
const REUSE_PLUGIN_SCANNER: &str = "GST_REGISTRY_REUSE_PLUGIN_SCANNER";

/// Call first in `main`, while the process has one thread. The graphics card
/// is left alone when one of its variables is already set, so a player can
/// turn this off with `WEBKIT_FORCE_DMABUF_RENDERER=0`.
pub fn prepare() {
    if !patina_system::appimage::is_running() {
        return;
    }
    // SAFETY: called before any other thread exists, as documented.
    unsafe { std::env::set_var(REUSE_PLUGIN_SCANNER, "yes") };
    if VARIABLES
        .iter()
        .any(|name| std::env::var_os(name).is_some())
    {
        return;
    }
    let Ok(version) = std::fs::read_to_string(Path::new(DRIVER_VERSION_FILE)) else {
        return;
    };
    if !is_good_driver(&version) {
        return;
    }
    for name in VARIABLES {
        // SAFETY: called before any other thread exists, as documented.
        unsafe { std::env::set_var(name, "1") };
    }
}

fn is_good_driver(version: &str) -> bool {
    version
        .trim()
        .split('.')
        .next()
        .and_then(|major| major.parse::<u32>().ok())
        .is_some_and(|major| major >= FIRST_GOOD_DRIVER)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_recent_drivers_use_the_card() {
        assert!(is_good_driver("620.85.02\n"));
        assert!(is_good_driver("555.42.02"));
        assert!(!is_good_driver("535.183.01"));
        assert!(!is_good_driver("470.256.02"));
        assert!(!is_good_driver(""));
        assert!(!is_good_driver("unknown"));
    }
}
