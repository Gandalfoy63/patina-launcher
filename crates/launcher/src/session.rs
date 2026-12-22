//! The computer around Patina: the Big Picture power menu, the Linux login
//! session that runs Patina in gamescope, the app menu entries an AppImage
//! needs, and the Steam Deck.

use std::path::{Path, PathBuf};
use std::time::Duration;

use serde::{Deserialize, Serialize};
use tauri::{AppHandle, Manager};
use ts_rs::TS;

use crate::big_picture::BIG_PICTURE_FLAG;
use crate::error::{CommandError, CommandResult, ErrorCode};

const POWER_TIMEOUT: Duration = Duration::from_secs(15);
/// pkexec waits for the password.
const INSTALL_TIMEOUT: Duration = Duration::from_secs(180);
const SESSION_SCRIPT: &str = "/usr/local/bin/patina-session";
const WAYLAND_SESSIONS: &str = "/usr/share/wayland-sessions";
const SESSION_FILE_NAME: &str = "patina.desktop";
/// Present in the session script while Switch to desktop is pending.
const DESKTOP_MARKER: &str = "patina-switch-to-desktop";
const DMI_DIR: &str = "/sys/devices/virtual/dmi/id";
/// LCD and OLED models.
const STEAM_DECK_PRODUCTS: [&str; 2] = ["Jupiter", "Galileo"];
const APP_MENU_ENTRIES: [(&str, &str, bool); 2] = [
    ("patina.desktop", "Patina", false),
    ("patina-big-picture.desktop", "Patina Big Picture", true),
];
const APP_ICON: &[u8] = include_bytes!("../icons/128x128.png");

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "snake_case")]
#[ts(export)]
pub enum PowerAction {
    SwitchToDesktop,
    Sleep,
    Restart,
    ShutDown,
}

#[derive(Debug, Clone, Serialize, TS)]
#[ts(export)]
pub struct SystemInfo {
    pub is_steam_deck: bool,
    /// Running from an AppImage, which installs no app menu entry itself.
    pub is_appimage: bool,
    pub has_app_menu_entries: bool,
    pub session: SessionStatus,
}

#[derive(Debug, Clone, Serialize, TS)]
#[ts(export)]
pub struct SessionStatus {
    /// Linux only.
    pub is_supported: bool,
    pub has_gamescope: bool,
    pub is_installed: bool,
    /// The installed session starts this copy of Patina.
    pub is_current: bool,
}

pub fn system_info(app: &AppHandle) -> SystemInfo {
    SystemInfo {
        is_steam_deck: is_steam_deck(),
        is_appimage: appimage_path().is_some(),
        has_app_menu_entries: app_menu_dir(app)
            .is_some_and(|dir| dir.join(APP_MENU_ENTRIES[0].0).is_file()),
        session: session_status(),
    }
}

pub(crate) fn is_steam_deck() -> bool {
    let read = |name: &str| std::fs::read_to_string(Path::new(DMI_DIR).join(name));
    let (Ok(vendor), Ok(product)) = (read("board_vendor"), read("product_name")) else {
        return false;
    };
    vendor.trim() == "Valve" && STEAM_DECK_PRODUCTS.contains(&product.trim())
}

fn appimage_path() -> Option<PathBuf> {
    std::env::var_os("APPIMAGE").map(PathBuf::from)
}

/// The file the session and menu entries start: the AppImage itself, not
/// the copy it unpacks at each start.
pub(crate) fn patina_executable() -> CommandResult<PathBuf> {
    match appimage_path() {
        Some(path) => Ok(path),
        None => Ok(std::env::current_exe()?),
    }
}

fn session_status() -> SessionStatus {
    if !cfg!(target_os = "linux") {
        return SessionStatus {
            is_supported: false,
            has_gamescope: false,
            is_installed: false,
            is_current: false,
        };
    }
    let script = std::fs::read_to_string(SESSION_SCRIPT).ok();
    let is_current = match (&script, patina_executable()) {
        (Some(script), Ok(executable)) => {
            script.contains(&shell_quote(&executable.to_string_lossy()))
        }
        _ => false,
    };
    SessionStatus {
        is_supported: true,
        has_gamescope: which("gamescope"),
        is_installed: script.is_some()
            && Path::new(WAYLAND_SESSIONS)
                .join(SESSION_FILE_NAME)
                .is_file(),
        is_current,
    }
}

fn which(program: &str) -> bool {
    std::env::var_os("PATH")
        .is_some_and(|path| std::env::split_paths(&path).any(|dir| dir.join(program).is_file()))
}

/// Runs a power action. Switch to desktop leaves the Patina session, whose
/// script then starts the desktop it was installed from.
pub async fn power(app: &AppHandle, action: PowerAction) -> CommandResult<()> {
    if action == PowerAction::SwitchToDesktop {
        if !crate::big_picture::is_session() {
            return Err(CommandError::new(
                ErrorCode::InvalidInput,
                "not in the Patina session",
            ));
        }
        std::fs::write(desktop_marker()?, b"")?;
        app.exit(0);
        return Ok(());
    }
    let (program, arguments) = power_command(action);
    run(program, &arguments, POWER_TIMEOUT).await
}

#[cfg(not(windows))]
fn power_command(action: PowerAction) -> (&'static str, Vec<String>) {
    let verb = match action {
        PowerAction::Sleep => "suspend",
        PowerAction::Restart => "reboot",
        PowerAction::ShutDown | PowerAction::SwitchToDesktop => "poweroff",
    };
    ("systemctl", vec![verb.to_owned()])
}

#[cfg(windows)]
fn power_command(action: PowerAction) -> (&'static str, Vec<String>) {
    match action {
        // SetSuspendState through .NET sleeps; rundll32 would hibernate when
        // hibernation is on.
        PowerAction::Sleep => (
            "powershell.exe",
            vec![
                "-NoProfile".to_owned(),
                "-Command".to_owned(),
                "Add-Type -AssemblyName System.Windows.Forms; [System.Windows.Forms.Application]::SetSuspendState('Suspend', $false, $false)".to_owned(),
            ],
        ),
        PowerAction::Restart => ("shutdown.exe", vec!["/r".to_owned(), "/t".to_owned(), "0".to_owned()]),
        PowerAction::ShutDown | PowerAction::SwitchToDesktop => {
            ("shutdown.exe", vec!["/s".to_owned(), "/t".to_owned(), "0".to_owned()])
        }
    }
}

async fn run(program: &str, arguments: &[String], timeout: Duration) -> CommandResult<()> {
    let child = tokio::process::Command::new(program)
        .args(arguments)
        .kill_on_drop(true)
        .output();
    let output = tokio::time::timeout(timeout, child).await.map_err(|_| {
        CommandError::new(ErrorCode::Internal, format!("{program} took too long"))
    })??;
    if output.status.success() {
        return Ok(());
    }
    tracing::warn!(program, status = %output.status, "a system command failed");
    Err(CommandError::new(
        ErrorCode::Internal,
        format!("{program} failed"),
    ))
}

/// Where Switch to desktop leaves its mark for the session script. The
/// script computes the same path.
fn desktop_marker() -> CommandResult<PathBuf> {
    if let Some(runtime) = std::env::var_os("XDG_RUNTIME_DIR") {
        return Ok(PathBuf::from(runtime).join(DESKTOP_MARKER));
    }
    let home = std::env::var_os("HOME")
        .ok_or_else(|| CommandError::new(ErrorCode::Internal, "no home folder"))?;
    Ok(PathBuf::from(home).join(".cache").join(DESKTOP_MARKER))
}

/// A value for a POSIX shell, inside single quotes.
fn shell_quote(value: &str) -> String {
    format!("'{}'", value.replace('\'', r"'\''"))
}

/// The session script: Patina full screen in gamescope, then the desktop
/// when Patina left through Switch to desktop.
fn session_script(executable: &str, desktop_command: Option<&str>) -> String {
    format!(
        r#"#!/bin/sh
# The Patina session, written by Patina: Patina full screen in gamescope.
# Switch to desktop in its power menu starts the desktop below instead of
# going back to the login screen.
patina={patina}
desktop={desktop}
marker="${{XDG_RUNTIME_DIR:-$HOME/.cache}}/{marker}"
rm -f "$marker"
PATINA_SESSION=1 GDK_BACKEND=x11 gamescope -f -- "$patina" {flag}
if [ -f "$marker" ]; then
  rm -f "$marker"
  [ -n "$desktop" ] && exec sh -c "$desktop"
fi
"#,
        patina = shell_quote(executable),
        desktop = shell_quote(desktop_command.unwrap_or("")),
        marker = DESKTOP_MARKER,
        flag = BIG_PICTURE_FLAG,
    )
}

fn session_entry() -> String {
    format!(
        "[Desktop Entry]\nType=Application\nName=Patina\nComment=Patina Big Picture in gamescope\nExec={SESSION_SCRIPT}\nDesktopNames=Patina\n"
    )
}

/// The `Exec` and `DesktopNames` of a session or menu entry.
fn entry_fields(content: &str) -> (Option<String>, Vec<String>) {
    let mut exec = None;
    let mut names = Vec::new();
    let mut is_main_group = false;
    for line in content.lines().map(str::trim) {
        if line.starts_with('[') {
            is_main_group = line == "[Desktop Entry]";
            continue;
        }
        if !is_main_group {
            continue;
        }
        if let Some(value) = line.strip_prefix("Exec=") {
            exec = Some(value.trim().to_owned());
        } else if let Some(value) = line.strip_prefix("DesktopNames=") {
            names = value
                .split(';')
                .filter(|name| !name.is_empty())
                .map(str::to_owned)
                .collect();
        }
    }
    (exec, names)
}

/// The command of the desktop session this one runs in, so Switch to
/// desktop goes back to it. Commands with field codes are left out.
fn current_desktop_command() -> Option<String> {
    let current = std::env::var("XDG_CURRENT_DESKTOP").ok()?;
    let wanted: Vec<&str> = current.split(':').collect();
    let entries = std::fs::read_dir(WAYLAND_SESSIONS).ok()?;
    for entry in entries.flatten() {
        if entry.file_name() == SESSION_FILE_NAME {
            continue;
        }
        let Ok(content) = std::fs::read_to_string(entry.path()) else {
            continue;
        };
        let (exec, names) = entry_fields(&content);
        let is_match = names.iter().any(|name| wanted.contains(&name.as_str()));
        if let Some(exec) = exec.filter(|exec| is_match && !exec.contains('%')) {
            return Some(exec);
        }
    }
    None
}

/// Installs the session for every account, asking for the password through
/// polkit.
pub async fn install_session(app: &AppHandle) -> CommandResult<SessionStatus> {
    ensure_linux()?;
    let executable = patina_executable()?;
    let executable = executable.to_string_lossy();
    if executable.contains('\n') {
        return Err(CommandError::new(
            ErrorCode::InvalidInput,
            "the Patina path holds a line break",
        ));
    }
    let staging = app.path().app_cache_dir()?.join("session");
    std::fs::create_dir_all(&staging)?;
    let script = staging.join("patina-session");
    let entry = staging.join(SESSION_FILE_NAME);
    std::fs::write(
        &script,
        session_script(&executable, current_desktop_command().as_deref()),
    )?;
    std::fs::write(&entry, session_entry())?;
    let steps = format!(
        r#"install -Dm755 "$1" {SESSION_SCRIPT} && install -Dm644 "$2" {WAYLAND_SESSIONS}/{SESSION_FILE_NAME}"#
    );
    let arguments = [
        "sh".to_owned(),
        "-c".to_owned(),
        steps,
        "sh".to_owned(),
        script.to_string_lossy().into_owned(),
        entry.to_string_lossy().into_owned(),
    ];
    let result = run("pkexec", &arguments, INSTALL_TIMEOUT).await;
    let _ = std::fs::remove_dir_all(&staging);
    result?;
    Ok(session_status())
}

pub async fn remove_session() -> CommandResult<SessionStatus> {
    ensure_linux()?;
    let arguments = [
        "rm".to_owned(),
        "-f".to_owned(),
        SESSION_SCRIPT.to_owned(),
        format!("{WAYLAND_SESSIONS}/{SESSION_FILE_NAME}"),
    ];
    run("pkexec", &arguments, INSTALL_TIMEOUT).await?;
    Ok(session_status())
}

fn ensure_linux() -> CommandResult<()> {
    if cfg!(target_os = "linux") {
        Ok(())
    } else {
        Err(CommandError::new(
            ErrorCode::InvalidInput,
            "the session is for Linux",
        ))
    }
}

fn app_menu_dir(app: &AppHandle) -> Option<PathBuf> {
    app.path()
        .data_dir()
        .ok()
        .map(|dir| dir.join("applications"))
}

/// An `Exec` path in double quotes, escaped as the desktop entry spec asks.
fn exec_quote(path: &str) -> String {
    let mut quoted = String::from("\"");
    for character in path.chars() {
        if matches!(character, '"' | '`' | '$' | '\\') {
            quoted.push('\\');
        }
        quoted.push(character);
    }
    quoted.push('"');
    quoted
}

fn menu_entry(name: &str, executable: &str, is_big_picture: bool) -> String {
    let flag = if is_big_picture {
        format!(" {BIG_PICTURE_FLAG}")
    } else {
        String::new()
    };
    format!(
        "[Desktop Entry]\nType=Application\nName={name}\nExec={}{flag}\nIcon=patina\nCategories=Game;\nTerminal=false\n",
        exec_quote(executable)
    )
}

/// Adds Patina and Patina Big Picture to the app menu, so an AppImage shows
/// up there and in Steam's Add a non-Steam game list.
pub fn add_to_app_menu(app: &AppHandle) -> CommandResult<SystemInfo> {
    ensure_linux()?;
    let executable = appimage_path().ok_or_else(|| {
        CommandError::new(
            ErrorCode::InvalidInput,
            "Patina is not running from an AppImage",
        )
    })?;
    let data = app.path().data_dir()?;
    let icon = data.join("icons/hicolor/128x128/apps/patina.png");
    if let Some(parent) = icon.parent() {
        std::fs::create_dir_all(parent)?;
    }
    std::fs::write(&icon, APP_ICON)?;
    let applications = data.join("applications");
    std::fs::create_dir_all(&applications)?;
    for (file_name, name, is_big_picture) in APP_MENU_ENTRIES {
        std::fs::write(
            applications.join(file_name),
            menu_entry(name, &executable.to_string_lossy(), is_big_picture),
        )?;
    }
    Ok(system_info(app))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn shell_values_survive_quotes() {
        assert_eq!(
            shell_quote("/opt/Patina.AppImage"),
            "'/opt/Patina.AppImage'"
        );
        assert_eq!(shell_quote("/home/a'b/P"), r"'/home/a'\''b/P'");
    }

    #[test]
    fn the_session_script_starts_patina_then_the_desktop() {
        let script = session_script("/apps/Patina.AppImage", Some("startplasma-wayland"));
        assert!(script.starts_with("#!/bin/sh\n"));
        assert!(script.contains("patina='/apps/Patina.AppImage'"));
        assert!(script.contains("desktop='startplasma-wayland'"));
        assert!(script.contains(r#"gamescope -f -- "$patina" --big-picture"#));
        assert!(script.contains(&format!(
            "${{XDG_RUNTIME_DIR:-$HOME/.cache}}/{DESKTOP_MARKER}"
        )));
        let without = session_script("/apps/Patina.AppImage", None);
        assert!(without.contains("desktop=''"));
    }

    #[test]
    fn reads_the_desktop_session_command() {
        let entry = "[Desktop Entry]\nName=Plasma (Wayland)\nExec=/usr/lib/plasma-dbus-run-session-if-needed /usr/bin/startplasma-wayland\nDesktopNames=KDE\n\n[Desktop Action Other]\nExec=other\n";
        let (exec, names) = entry_fields(entry);
        assert_eq!(
            exec.as_deref(),
            Some("/usr/lib/plasma-dbus-run-session-if-needed /usr/bin/startplasma-wayland")
        );
        assert_eq!(names, vec!["KDE"]);
    }

    #[test]
    fn menu_entries_escape_the_path() {
        let entry = menu_entry(
            "Patina Big Picture",
            "/home/a$b/Patina \"x\".AppImage",
            true,
        );
        assert!(entry.contains(r#"Exec="/home/a\$b/Patina \"x\".AppImage" --big-picture"#));
        assert!(entry.contains("Categories=Game;"));
    }
}
