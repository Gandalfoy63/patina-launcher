//! Starting programs from inside an AppImage. Its start script points the
//! library, Python and GTK variables at the files it bundles, which are older
//! than the system's: a game, Proton or `xdg-open` that inherits them loads
//! the wrong libraries and fails. [`leave`] gives a program the variables it
//! would have had without the AppImage.

use std::ffi::{OsStr, OsString};
use std::os::unix::ffi::{OsStrExt, OsStringExt};
use std::process::Command;

/// Set by the AppImage's start scripts, or by Patina for the AppImage's web
/// engine, without naming its folder.
const OWN_VARIABLES: [&str; 13] = [
    "APPDIR",
    "APPIMAGE",
    // Read by the AppImage's start program: which file to open instead.
    "REDIRECT_APPIMAGE",
    "TARGET_APPIMAGE",
    "ARGV0",
    "OWD",
    "GTK_THEME",
    "GST_REGISTRY_REUSE_PLUGIN_SCANNER",
    // Games keep explicit sync.
    "__NV_DISABLE_EXPLICIT_SYNC",
    "WEBKIT_FORCE_DMABUF_RENDERER",
    "WEBKIT_GST_DISABLE_GL_SINK",
    "WEBKIT_SKIA_ENABLE_CPU_RENDERING",
    "PYTHONDONTWRITEBYTECODE",
];

/// Whether this process runs from an AppImage.
pub fn is_running() -> bool {
    std::env::var_os("APPDIR").is_some_and(|folder| !folder.is_empty())
}

/// Takes the AppImage's variables out of `command`'s environment. Variables
/// already set on the command stay. Does nothing outside an AppImage.
pub fn leave(command: &mut Command) -> &mut Command {
    let Some(folder) = std::env::var_os("APPDIR").filter(|folder| !folder.is_empty()) else {
        return command;
    };
    let already_set: Vec<OsString> = command
        .get_envs()
        .map(|(name, _)| name.to_owned())
        .collect();
    for (name, value) in changes(&folder, std::env::vars_os()) {
        if already_set.contains(&name) {
            continue;
        }
        match value {
            Some(value) => command.env(name, value),
            None => command.env_remove(name),
        };
    }
    command
}

/// The variables to change: a new value, or none to remove it.
fn changes(
    folder: &OsStr,
    variables: impl Iterator<Item = (OsString, OsString)>,
) -> Vec<(OsString, Option<OsString>)> {
    let folder = folder.as_bytes();
    let is_inside = |entry: &[u8]| {
        entry
            .strip_prefix(folder)
            .is_some_and(|rest| rest.is_empty() || rest.starts_with(b"/"))
    };
    variables
        .filter_map(|(name, value)| {
            if OWN_VARIABLES.iter().any(|own| name == *own) {
                return Some((name, None));
            }
            let entries: Vec<&[u8]> = value.as_bytes().split(|byte| *byte == b':').collect();
            if !entries.iter().any(|entry| is_inside(entry)) {
                return None;
            }
            // The scripts leave an empty entry when the variable was unset,
            // which would mean the current folder.
            let kept: Vec<&[u8]> = entries
                .into_iter()
                .filter(|entry| !entry.is_empty() && !is_inside(entry))
                .collect();
            let value = (!kept.is_empty()).then(|| OsString::from_vec(kept.join(&b':')));
            Some((name, value))
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn cleaned(name: &str, value: &str) -> Option<Option<String>> {
        changes(
            OsStr::new("/tmp/.mount_PatinaX"),
            [(name.into(), value.into())].into_iter(),
        )
        .pop()
        .map(|(_, value)| value.map(|value| value.into_string().unwrap()))
    }

    #[test]
    fn drops_the_bundled_folders_and_keeps_the_rest() {
        assert_eq!(
            cleaned(
                "LD_LIBRARY_PATH",
                "/tmp/.mount_PatinaX/usr/lib/:/tmp/.mount_PatinaX/lib/:/opt/cuda/lib"
            ),
            Some(Some("/opt/cuda/lib".to_owned()))
        );
        assert_eq!(
            cleaned(
                "PATH",
                "/tmp/.mount_PatinaX/usr/bin/:/usr/local/bin:/usr/bin"
            ),
            Some(Some("/usr/local/bin:/usr/bin".to_owned()))
        );
    }

    #[test]
    fn removes_what_only_the_appimage_set() {
        assert_eq!(
            cleaned("PYTHONHOME", "/tmp/.mount_PatinaX/usr/"),
            Some(None)
        );
        // Unset before, so the script left an empty entry at the end.
        assert_eq!(
            cleaned("LD_LIBRARY_PATH", "/tmp/.mount_PatinaX/usr/lib/:"),
            Some(None)
        );
        assert_eq!(cleaned("GTK_THEME", "Adwaita:dark"), Some(None));
        assert_eq!(cleaned("APPDIR", "/tmp/.mount_PatinaX"), Some(None));
    }

    #[test]
    fn leaves_other_variables_alone() {
        assert_eq!(cleaned("HOME", "/home/player"), None);
        assert_eq!(cleaned("LD_LIBRARY_PATH", "/opt/lib:"), None);
        assert_eq!(cleaned("PATH", "/tmp/.mount_PatinaXY/bin"), None);
    }
}
