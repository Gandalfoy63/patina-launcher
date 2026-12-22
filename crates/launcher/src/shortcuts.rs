//! Desktop and start menu shortcuts that launch a game through Patina
//! (`patina://launch/<id>`), so playtime is still tracked.

use std::path::{Path, PathBuf};

use crate::error::{CommandError, CommandResult, ErrorCode};

pub const LAUNCH_URL_PREFIX: &str = "patina://launch/";

pub fn launch_url(game_id: &str) -> String {
    format!("{LAUNCH_URL_PREFIX}{game_id}")
}

/// The game id from a `patina://launch/<id>` link, if it is one.
pub fn game_id_from_url(url: &str) -> Option<&str> {
    let id = url.strip_prefix(LAUNCH_URL_PREFIX)?.trim_end_matches('/');
    let is_valid = !id.is_empty()
        && id
            .chars()
            .all(|character| character.is_ascii_alphanumeric() || character == '-');
    is_valid.then_some(id)
}

/// The program that opens Patina: the AppImage itself when Patina runs
/// from one (its mount folder changes on every start), else this executable.
pub fn launcher_program() -> CommandResult<PathBuf> {
    if let Some(appimage) = std::env::var_os("APPIMAGE").map(PathBuf::from)
        && appimage.is_absolute()
        && appimage.is_file()
    {
        return Ok(appimage);
    }
    Ok(std::env::current_exe()?)
}

/// Creates the shortcuts and returns their paths.
pub fn create(game_id: &str, title: &str, icon: Option<&Path>) -> CommandResult<Vec<PathBuf>> {
    let launcher = launcher_program()?;
    let file_stem = safe_file_name(title);
    let mut created = Vec::new();

    if cfg!(windows) {
        let desktop = dirs::desktop_dir()
            .ok_or_else(|| CommandError::new(ErrorCode::Storage, "no desktop folder"))?;
        let path = desktop.join(format!("{file_stem}.url"));
        let content = format!(
            "[InternetShortcut]\r\nURL={}\r\nIconFile={}\r\nIconIndex=0\r\n",
            launch_url(game_id),
            launcher.display()
        );
        std::fs::write(&path, content)?;
        created.push(path);
        return Ok(created);
    }

    let entry = desktop_entry(&launcher, game_id, title, icon);
    let applications = dirs::data_dir()
        .ok_or_else(|| CommandError::new(ErrorCode::Storage, "no applications folder"))?
        .join("applications");
    std::fs::create_dir_all(&applications)?;
    let menu_path = applications.join(format!("patina-{game_id}.desktop"));
    std::fs::write(&menu_path, &entry)?;
    created.push(menu_path);

    if let Some(desktop) = dirs::desktop_dir().filter(|dir| dir.is_dir()) {
        let path = desktop.join(format!("{file_stem}.desktop"));
        std::fs::write(&path, &entry)?;
        set_executable(&path)?;
        created.push(path);
    }
    Ok(created)
}

fn desktop_entry(launcher: &Path, game_id: &str, title: &str, icon: Option<&Path>) -> String {
    let icon = icon
        .map(|path| path.display().to_string())
        .unwrap_or_else(|| "patina".to_owned());
    format!(
        "[Desktop Entry]\nType=Application\nName={title}\nExec=\"{}\" \"{}\"\nIcon={icon}\nCategories=Game;\nTerminal=false\n",
        launcher.display(),
        launch_url(game_id)
    )
}

fn safe_file_name(title: &str) -> String {
    let cleaned: String = title
        .chars()
        .map(|character| {
            if character.is_alphanumeric() || " -_".contains(character) {
                character
            } else {
                ' '
            }
        })
        .collect();
    let cleaned = cleaned.split_whitespace().collect::<Vec<_>>().join(" ");
    if cleaned.is_empty() {
        "Game".to_owned()
    } else {
        cleaned
    }
}

#[cfg(unix)]
fn set_executable(path: &Path) -> std::io::Result<()> {
    use std::os::unix::fs::PermissionsExt;
    std::fs::set_permissions(path, std::fs::Permissions::from_mode(0o755))
}

#[cfg(not(unix))]
fn set_executable(_path: &Path) -> std::io::Result<()> {
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_launch_links() {
        assert_eq!(
            game_id_from_url("patina://launch/0b6f2c1e-6a0e"),
            Some("0b6f2c1e-6a0e")
        );
        assert_eq!(game_id_from_url("patina://launch/abc/"), Some("abc"));
        assert_eq!(game_id_from_url("patina://launch/"), None);
        assert_eq!(game_id_from_url("patina://launch/a;rm -rf"), None);
        assert_eq!(game_id_from_url("https://example.com"), None);
    }

    #[test]
    fn file_names_are_safe() {
        assert_eq!(
            safe_file_name("Half-Life 2: Episode One"),
            "Half-Life 2 Episode One"
        );
        assert_eq!(safe_file_name("../../etc"), "etc");
        assert_eq!(safe_file_name("???"), "Game");
    }

    #[test]
    fn desktop_entry_quotes_the_command() {
        let entry = desktop_entry(Path::new("/opt/Patina App/patina"), "id-1", "Hades", None);
        assert!(entry.contains("Exec=\"/opt/Patina App/patina\" \"patina://launch/id-1\""));
        assert!(entry.contains("Name=Hades"));
    }
}
