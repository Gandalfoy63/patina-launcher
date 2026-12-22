//! The AppImage's own entry in the desktop menu.
//!
//! An AppImage has no installer. Tools such as AppImageLauncher add an entry,
//! but name a second one "Patina (1)", and menus already open do not find the
//! icon they add. Patina gives that entry its name and an icon by full path,
//! or writes an entry when nothing else did.

use std::io;
use std::path::{Path, PathBuf};
use std::time::Duration;

use tauri::{AppHandle, Manager};

const OWN_FILE_NAME: &str = "patina.desktop";
const ICON_FILE_NAME: &str = "icon.png";
const ICON: &[u8] = include_bytes!("../icons/icon.png");
/// AppImageLauncher writes its entry some 15 seconds after an update.
const SECOND_LOOK: Duration = Duration::from_secs(45);

/// Keeps the entry right: now, and once more after other tools had their turn.
pub fn start(app: &AppHandle) {
    let Some(appimage) = std::env::var_os("APPIMAGE").map(PathBuf::from) else {
        return;
    };
    if cfg!(debug_assertions) || !patina_system::appimage::is_running() {
        return;
    }
    let (Some(applications), Ok(data)) = (
        dirs::data_dir().map(|dir| dir.join("applications")),
        app.path().app_local_data_dir(),
    ) else {
        return;
    };
    tauri::async_runtime::spawn(async move {
        for wait in [Duration::ZERO, SECOND_LOOK] {
            tokio::time::sleep(wait).await;
            let (applications, appimage) = (applications.clone(), appimage.clone());
            let icon = data.join(ICON_FILE_NAME);
            let result =
                tokio::task::spawn_blocking(move || refresh(&applications, &appimage, &icon)).await;
            match result {
                Ok(Ok(())) => {}
                Ok(Err(error)) => tracing::warn!(%error, "could not update the menu entry"),
                Err(error) => tracing::warn!(%error, "the menu entry update stopped"),
            }
        }
    });
}

fn refresh(applications: &Path, appimage: &Path, icon: &Path) -> io::Result<()> {
    write_if_changed(icon, ICON)?;
    std::fs::create_dir_all(applications)?;
    let own = applications.join(OWN_FILE_NAME);
    let mut has_other = false;
    for entry in std::fs::read_dir(applications)? {
        let path = entry?.path();
        if path == own
            || path
                .extension()
                .is_none_or(|extension| extension != "desktop")
        {
            continue;
        }
        // Entries that are not text, or gone meanwhile, are not ours to fix.
        let Ok(content) = std::fs::read_to_string(&path) else {
            continue;
        };
        if starts_app(&content, appimage) {
            has_other = true;
            write_if_changed(&path, with_name_and_icon(&content, icon).as_bytes())?;
        }
    }
    if !has_other {
        return write_if_changed(&own, own_entry(appimage, icon).as_bytes());
    }
    // One entry is enough. A file of that name for another program stays.
    match std::fs::read_to_string(&own) {
        Ok(content) if starts_app(&content, appimage) => std::fs::remove_file(&own),
        _ => Ok(()),
    }
}

/// Whether this is a visible entry that opens Patina itself, not a game's
/// shortcut or the hidden handler of patina:// links.
fn starts_app(content: &str, appimage: &Path) -> bool {
    let appimage = appimage.to_string_lossy();
    let mut starts = false;
    for line in main_section(content) {
        if line.trim() == "NoDisplay=true" {
            return false;
        }
        if let Some(command) = line.strip_prefix("Exec=") {
            starts = command.contains(appimage.as_ref()) && !command.contains("patina://");
        }
    }
    starts
}

/// The lines of `[Desktop Entry]`, without the actions after it.
fn main_section(content: &str) -> impl Iterator<Item = &str> {
    content
        .lines()
        .skip_while(|line| line.trim() != "[Desktop Entry]")
        .skip(1)
        .take_while(|line| !line.starts_with('['))
}

fn with_name_and_icon(content: &str, icon: &Path) -> String {
    let mut is_main = false;
    let mut result = String::with_capacity(content.len());
    for line in content.lines() {
        if line.starts_with('[') {
            is_main = line.trim() == "[Desktop Entry]";
        }
        if is_main && line.starts_with("Name=") {
            result.push_str("Name=Patina");
        } else if is_main && line.starts_with("Icon=") {
            result.push_str(&format!("Icon={}", icon.display()));
        } else {
            result.push_str(line);
        }
        result.push('\n');
    }
    result
}

fn own_entry(appimage: &Path, icon: &Path) -> String {
    format!(
        "[Desktop Entry]\nType=Application\nName=Patina\nComment=Every game you own, in one library\nExec=\"{}\" %U\nIcon={}\nStartupWMClass=patina\nCategories=Game;\nTerminal=false\n",
        appimage.display(),
        icon.display()
    )
}

/// Leaves a right file alone, so menus do not reload for nothing.
fn write_if_changed(path: &Path, content: &[u8]) -> io::Result<()> {
    if std::fs::read(path).is_ok_and(|current| current == content) {
        return Ok(());
    }
    std::fs::write(path, content)
}

#[cfg(test)]
mod tests {
    use super::*;

    const APPIMAGE: &str = "/home/player/Applications/Patina_1.AppImage";
    const ICON_PATH: &str = "/home/player/icon.png";

    fn other_entry() -> String {
        format!(
            "[Desktop Entry]\nExec={APPIMAGE} %U\nIcon=appimagekit_1_patina\nName=Patina (1)\n\n[Desktop Action Remove]\nName=Delete this AppImage\nIcon=AppImageLauncher\nExec=/usr/bin/remove \"{APPIMAGE}\"\n"
        )
    }

    #[test]
    fn fixes_the_name_and_icon_and_nothing_else() {
        assert_eq!(
            with_name_and_icon(&other_entry(), Path::new(ICON_PATH)),
            other_entry()
                .replace("Patina (1)", "Patina")
                .replace("appimagekit_1_patina", ICON_PATH)
        );
    }

    #[test]
    fn leaves_shortcuts_and_the_link_handler_alone() {
        let path = Path::new(APPIMAGE);
        assert!(starts_app(&other_entry(), path));
        assert!(!starts_app(
            &format!("[Desktop Entry]\nExec=\"{APPIMAGE}\" \"patina://launch/1\"\n"),
            path
        ));
        assert!(!starts_app(
            &format!("[Desktop Entry]\nExec=\"{APPIMAGE}\" %u\nNoDisplay=true\n"),
            path
        ));
        assert!(!starts_app("[Desktop Entry]\nExec=firefox\n", path));
    }

    #[test]
    fn keeps_one_entry() {
        let folder = tempfile::tempdir().unwrap();
        let applications = folder.path().join("applications");
        let icon = folder.path().join("icon.png");
        let own = applications.join(OWN_FILE_NAME);
        refresh(&applications, Path::new(APPIMAGE), &icon).unwrap();
        assert!(own.exists() && icon.exists());

        let other = applications.join("appimagekit_1-Patina.desktop");
        std::fs::write(&other, other_entry()).unwrap();
        refresh(&applications, Path::new(APPIMAGE), &icon).unwrap();
        assert!(!own.exists());
        assert!(
            std::fs::read_to_string(&other)
                .unwrap()
                .contains("Name=Patina\n")
        );
    }

    #[test]
    fn keeps_another_programs_file() {
        let folder = tempfile::tempdir().unwrap();
        let own = folder.path().join(OWN_FILE_NAME);
        std::fs::write(&own, "[Desktop Entry]\nExec=/usr/bin/patina\n").unwrap();
        std::fs::write(folder.path().join("other.desktop"), other_entry()).unwrap();
        refresh(folder.path(), Path::new(APPIMAGE), &folder.path().join("i")).unwrap();
        assert!(own.exists());
    }
}
