//! Global shortcuts: save a clip, open the overlay, split the speedrun timer. Global shortcuts do not
//! reach apps on Wayland: there, desktop shortcuts start Patina with
//! `--save-clip` or `--overlay`.

use std::sync::Mutex;

use tauri::AppHandle;
use tauri_plugin_global_shortcut::{GlobalShortcutExt, Shortcut, ShortcutState};

use crate::clips::ClipTrigger;
use crate::error::{CommandError, CommandResult, ErrorCode};
use crate::settings::Settings;

#[derive(Default, Clone, Copy)]
struct Registered {
    clip: Option<Shortcut>,
    overlay: Option<Shortcut>,
    split: Option<Shortcut>,
}

/// What each registered shortcut does; the plugin hands back only the shortcut.
static REGISTERED: Mutex<Registered> = Mutex::new(Registered {
    clip: None,
    overlay: None,
    split: None,
});

fn parse(hotkey: &str) -> CommandResult<Option<Shortcut>> {
    if hotkey.is_empty() {
        return Ok(None);
    }
    hotkey
        .parse::<Shortcut>()
        .map(Some)
        .map_err(|_| CommandError::new(ErrorCode::InvalidInput, "unknown shortcut"))
}

/// Settings shortcuts must parse and differ; empty means none.
pub fn check(settings: &Settings) -> CommandResult<()> {
    let clip = parse(&settings.clip_hotkey)?;
    let overlay = parse(&settings.overlay_hotkey)?;
    let split = parse(&settings.split_hotkey)?;
    let set: Vec<Shortcut> = [clip, overlay, split].into_iter().flatten().collect();
    let has_duplicate = set
        .iter()
        .enumerate()
        .any(|(index, shortcut)| set[index + 1..].contains(shortcut));
    if has_duplicate {
        return Err(CommandError::new(
            ErrorCode::InvalidInput,
            "two shortcuts are the same",
        ));
    }
    Ok(())
}

/// Registers the shortcuts the settings turn on, replacing the previous ones.
pub fn apply(app: &AppHandle, settings: &Settings) {
    let shortcuts = app.global_shortcut();
    if let Err(error) = shortcuts.unregister_all() {
        tracing::warn!(%error, "could not clear the global shortcuts");
    }
    let wanted = Registered {
        clip: settings
            .clips_enabled
            .then(|| parse(&settings.clip_hotkey).ok().flatten())
            .flatten(),
        overlay: settings
            .overlay_enabled
            .then(|| parse(&settings.overlay_hotkey).ok().flatten())
            .flatten(),
        split: parse(&settings.split_hotkey).ok().flatten(),
    };
    for shortcut in [wanted.clip, wanted.overlay, wanted.split]
        .into_iter()
        .flatten()
    {
        if let Err(error) = shortcuts.register(shortcut) {
            tracing::warn!(%error, "could not register a global shortcut");
        }
    }
    *REGISTERED.lock().expect("shortcut lock is never poisoned") = wanted;
}

/// The global shortcut plugin, which runs what each shortcut stands for.
pub fn plugin() -> tauri::plugin::TauriPlugin<tauri::Wry> {
    tauri_plugin_global_shortcut::Builder::new()
        .with_handler(|app, shortcut, event| {
            if event.state != ShortcutState::Pressed {
                return;
            }
            let registered = *REGISTERED.lock().expect("shortcut lock is never poisoned");
            if registered.clip.as_ref() == Some(shortcut) {
                crate::clips::request_save(app, ClipTrigger::Hotkey);
            } else if registered.overlay.as_ref() == Some(shortcut) {
                crate::overlay::toggle(app);
            } else if registered.split.as_ref() == Some(shortcut) {
                crate::speedrun::hotkey_split(app);
            }
        })
        .build()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn shortcuts_must_parse_and_differ() {
        let mut settings = Settings {
            clip_hotkey: "Alt+F10".to_owned(),
            overlay_hotkey: "Alt+F9".to_owned(),
            ..Settings::default()
        };
        assert!(check(&settings).is_ok());
        settings.overlay_hotkey = String::new();
        assert!(check(&settings).is_ok());
        settings.overlay_hotkey = "Banana+Q".to_owned();
        assert!(check(&settings).is_err());
        settings.overlay_hotkey = "Alt+F10".to_owned();
        assert!(check(&settings).is_err());
    }

    #[test]
    fn the_split_shortcut_cannot_reuse_another() {
        let mut settings = Settings {
            clip_hotkey: "Alt+F10".to_owned(),
            overlay_hotkey: "Alt+F9".to_owned(),
            split_hotkey: "Alt+F8".to_owned(),
            ..Settings::default()
        };
        assert!(check(&settings).is_ok());
        settings.split_hotkey = "Alt+F9".to_owned();
        assert!(check(&settings).is_err());
    }
}
