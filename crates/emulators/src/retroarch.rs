//! RetroArch: its cores, its configuration and its netplay arguments.
//!
//! ```text
//! <emulators>/retroarch/data/retroarch.cfg  RetroArch's own settings, kept between updates
//! <emulators>/retroarch/data/patina.cfg     the folders below, rewritten on every launch
//! <emulators>/retroarch/data/cores/         cores from the nightly buildbot
//! <emulators>/retroarch/data/{system,saves,states,screenshots}/
//! ```

use std::collections::HashMap;
use std::ffi::OsString;
use std::io::Read;
use std::path::{Path, PathBuf};

use patina_core::netplay::{NetplayRole, NetplaySession};

use crate::archive::unpack_zip;
use crate::{EmulatorError, Os, Result, io_error};

pub const CONFIG_FILE: &str = "retroarch.cfg";
pub const PATINA_CONFIG_FILE: &str = "patina.cfg";
/// Settings for one launch: quick resume and the display filter.
pub const LAUNCH_CONFIG_FILE: &str = "patina-launch.cfg";
pub const CORES_DIR: &str = "cores";
const BUILDBOT: &str = "https://buildbot.libretro.com/nightly";
const UNPACK_DIR: &str = "core.unpacking";
const FOLDERS: [(&str, &str); 4] = [
    ("system_directory", "system"),
    ("savefile_directory", "saves"),
    ("savestate_directory", "states"),
    ("screenshot_directory", "screenshots"),
];

fn buildbot_folder(os: Os) -> &'static str {
    match os {
        Os::Linux => "linux/x86_64/latest",
        Os::Windows => "windows/x86_64/latest",
    }
}

/// `mgba_libretro.so` or `mgba_libretro.dll`.
pub fn core_file_name(core: &str, os: Os) -> String {
    match os {
        Os::Linux => format!("{core}_libretro.so"),
        Os::Windows => format!("{core}_libretro.dll"),
    }
}

pub fn core_url(core: &str, os: Os) -> String {
    format!(
        "{BUILDBOT}/{}/{}.zip",
        buildbot_folder(os),
        core_file_name(core, os)
    )
}

/// The buildbot's list of cores, with the CRC-32 of the file in each zip.
pub fn index_url(os: Os) -> String {
    format!("{BUILDBOT}/{}/.index-extended", buildbot_folder(os))
}

/// Reads `<date> <crc32 hex> <zip name>` lines into zip name to CRC-32.
pub fn parse_index(text: &str) -> HashMap<String, u32> {
    text.lines()
        .filter_map(|line| {
            let mut parts = line.split_whitespace();
            let _date = parts.next()?;
            let crc = u32::from_str_radix(parts.next()?, 16).ok()?;
            let name = parts.next()?;
            Some((name.to_owned(), crc))
        })
        .collect()
}

pub fn core_path(data_dir: &Path, core: &str, os: Os) -> PathBuf {
    data_dir.join(CORES_DIR).join(core_file_name(core, os))
}

fn crc32_of(path: &Path) -> Result<u32> {
    let mut file = std::fs::File::open(path).map_err(io_error(path))?;
    let mut hasher = crc32fast::Hasher::new();
    let mut buffer = vec![0_u8; 256 * 1024];
    loop {
        let read = file.read(&mut buffer).map_err(io_error(path))?;
        if read == 0 {
            return Ok(hasher.finalize());
        }
        hasher.update(&buffer[..read]);
    }
}

/// Unpacks a downloaded core zip, checks the core against the index's CRC-32
/// and moves it into the cores folder, replacing an older copy.
pub fn install_core(
    zip: &Path,
    core: &str,
    os: Os,
    expected_crc: u32,
    data_dir: &Path,
) -> Result<PathBuf> {
    let cores = data_dir.join(CORES_DIR);
    let unpacking = cores.join(UNPACK_DIR);
    if unpacking.exists() {
        std::fs::remove_dir_all(&unpacking).map_err(io_error(&unpacking))?;
    }
    std::fs::create_dir_all(&unpacking).map_err(io_error(&unpacking))?;
    let result = (|| {
        unpack_zip(zip, &unpacking)?;
        let file_name = core_file_name(core, os);
        let unpacked = unpacking.join(&file_name);
        if !unpacked.is_file() {
            return Err(EmulatorError::ExecutableMissing(file_name));
        }
        if crc32_of(&unpacked)? != expected_crc {
            return Err(EmulatorError::ChecksumMismatch);
        }
        let target = cores.join(&file_name);
        std::fs::rename(&unpacked, &target).map_err(io_error(&target))?;
        Ok(target)
    })();
    std::fs::remove_dir_all(&unpacking).map_err(io_error(&unpacking))?;
    result
}

/// RetroArch values are quoted with no escapes, so a quote cannot be written.
fn config_value(path: &Path) -> Result<String> {
    let text = path.to_string_lossy();
    if text.contains('"') || text.contains('\n') {
        return Err(EmulatorError::WrongFile("folder name RetroArch can read"));
    }
    Ok(text.into_owned())
}

/// Points RetroArch at Patina's folders. Rewritten before each launch, and
/// loaded last, so these win over anything saved in `retroarch.cfg`.
pub fn write_patina_config(data_dir: &Path) -> Result<()> {
    let mut lines = vec![
        format!(
            "libretro_directory = \"{}\"",
            config_value(&data_dir.join(CORES_DIR))?
        ),
        // Patina sends the controller combos as commands on standard input,
        // which stays on this computer, unlike the network commands.
        "stdin_cmd_enable = \"true\"".to_owned(),
    ];
    for (key, folder) in FOLDERS {
        let path = data_dir.join(folder);
        std::fs::create_dir_all(&path).map_err(io_error(&path))?;
        lines.push(format!("{key} = \"{}\"", config_value(&path)?));
    }
    let cores = data_dir.join(CORES_DIR);
    std::fs::create_dir_all(&cores).map_err(io_error(&cores))?;
    let path = data_dir.join(PATINA_CONFIG_FILE);
    std::fs::write(&path, lines.join("\n") + "\n").map_err(io_error(&path))
}

/// The line RetroArch reads on standard input for a combo. Quitting this
/// way, rather than ending the process, lets RetroArch write the
/// quick-resume state and the game's saves.
pub fn stdin_command(action: patina_core::controller::ComboAction) -> Option<&'static str> {
    use patina_core::controller::ComboAction;
    match action {
        ComboAction::Quit => Some("QUIT\n"),
        ComboAction::SaveState => Some("SAVE_STATE\n"),
        ComboAction::LoadState => Some("LOAD_STATE\n"),
        ComboAction::Screenshot => Some("SCREENSHOT\n"),
    }
}

/// What a launch does with RetroArch's shader.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ShaderChoice {
    /// The user's own RetroArch setting stays.
    Keep,
    /// No shader for this game.
    Off,
    /// This preset.
    Preset(PathBuf),
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LaunchConfig {
    pub resume: crate::quick_resume::ResumeMode,
    pub shader: ShaderChoice,
}

/// Writes this launch's settings, appended last so they win over the user's
/// own settings.
pub fn write_launch_config(data_dir: &Path, config: &LaunchConfig) -> Result<()> {
    use crate::quick_resume::ResumeMode;
    let (save, load) = match config.resume {
        ResumeMode::Off => (false, false),
        ResumeMode::SaveOnQuit => (true, false),
        ResumeMode::LoadAndSave => (true, true),
    };
    let mut lines = vec![
        format!("savestate_auto_save = \"{save}\""),
        format!("savestate_auto_load = \"{load}\""),
        // Patina quits with one QUIT command, so the automatic state is written.
        "quit_press_twice = \"false\"".to_owned(),
    ];
    match &config.shader {
        ShaderChoice::Keep => {}
        ShaderChoice::Off => lines.push("video_shader_enable = \"false\"".to_owned()),
        ShaderChoice::Preset(preset) => {
            lines.push("video_shader_enable = \"true\"".to_owned());
            lines.push(format!("video_shader = \"{}\"", config_value(preset)?));
        }
    }
    let path = data_dir.join(LAUNCH_CONFIG_FILE);
    std::fs::write(&path, lines.join("\n") + "\n").map_err(io_error(&path))
}

/// `--host` or `--connect <address>`, with the port and nickname.
pub fn netplay_arguments(session: &NetplaySession) -> Vec<OsString> {
    let mut arguments: Vec<OsString> = match &session.role {
        NetplayRole::Host => vec!["--host".into()],
        NetplayRole::Join { address } => vec!["--connect".into(), address.into()],
    };
    arguments.push("--port".into());
    arguments.push(session.port.to_string().into());
    arguments.push("--nick".into());
    arguments.push(session.nickname.clone().into());
    arguments
}

#[cfg(test)]
mod tests {
    use std::io::Write;

    use super::*;

    #[test]
    fn reads_the_buildbot_index() {
        let index = parse_index(
            "2026-12-21 613c5f37 mgba_libretro.so.zip\n\
             broken line\n\
             2026-12-21 zzzz mesen_libretro.so.zip\n",
        );
        assert_eq!(index.get("mgba_libretro.so.zip"), Some(&0x613c_5f37));
        assert_eq!(index.len(), 1);
        assert_eq!(
            core_url("mgba", Os::Windows),
            "https://buildbot.libretro.com/nightly/windows/x86_64/latest/mgba_libretro.dll.zip"
        );
    }

    fn core_zip(folder: &Path, name: &str, contents: &[u8]) -> PathBuf {
        let path = folder.join("core.zip");
        let mut writer = zip::ZipWriter::new(std::fs::File::create(&path).unwrap());
        writer
            .start_file(name, zip::write::SimpleFileOptions::default())
            .unwrap();
        writer.write_all(contents).unwrap();
        writer.finish().unwrap();
        path
    }

    #[test]
    fn installs_a_core_that_matches_the_index() {
        let folder = tempfile::tempdir().unwrap();
        let data = folder.path().join("data");
        let contents = b"core bytes";
        let zip = core_zip(folder.path(), "mgba_libretro.so", contents);
        let installed =
            install_core(&zip, "mgba", Os::Linux, crc32fast::hash(contents), &data).unwrap();
        assert_eq!(std::fs::read(installed).unwrap(), contents);
        assert!(!data.join(CORES_DIR).join(UNPACK_DIR).exists());
    }

    #[test]
    fn refuses_a_core_that_does_not_match() {
        let folder = tempfile::tempdir().unwrap();
        let data = folder.path().join("data");
        let zip = core_zip(folder.path(), "mgba_libretro.so", b"core bytes");
        assert!(matches!(
            install_core(&zip, "mgba", Os::Linux, 1, &data),
            Err(EmulatorError::ChecksumMismatch)
        ));
        assert!(!core_path(&data, "mgba", Os::Linux).exists());
        let wrong = core_zip(folder.path(), "other_libretro.so", b"x");
        assert!(matches!(
            install_core(&wrong, "mgba", Os::Linux, crc32fast::hash(b"x"), &data),
            Err(EmulatorError::ExecutableMissing(_))
        ));
    }

    #[test]
    fn writes_patina_folders() {
        let folder = tempfile::tempdir().unwrap();
        write_patina_config(folder.path()).unwrap();
        let text = std::fs::read_to_string(folder.path().join(PATINA_CONFIG_FILE)).unwrap();
        assert!(text.contains("libretro_directory = \""));
        assert!(text.contains("savefile_directory = \""));
        assert!(folder.path().join("states").is_dir());
    }

    #[test]
    fn launch_config_sets_resume_and_the_shader() {
        use crate::quick_resume::ResumeMode;
        let folder = tempfile::tempdir().unwrap();
        let read = || std::fs::read_to_string(folder.path().join(LAUNCH_CONFIG_FILE)).unwrap();
        let write = |resume, shader| {
            write_launch_config(folder.path(), &LaunchConfig { resume, shader }).unwrap();
        };
        write(ResumeMode::Off, ShaderChoice::Keep);
        assert!(
            read().contains("savestate_auto_save = \"false\"\nsavestate_auto_load = \"false\"")
        );
        assert!(!read().contains("video_shader"));
        write(ResumeMode::SaveOnQuit, ShaderChoice::Off);
        assert!(read().contains("savestate_auto_save = \"true\"\nsavestate_auto_load = \"false\""));
        assert!(read().contains("video_shader_enable = \"false\""));
        write(
            ResumeMode::LoadAndSave,
            ShaderChoice::Preset(PathBuf::from(
                "/d/shaders/shaders_slang/crt/crt-geom.slangp",
            )),
        );
        assert!(read().contains("savestate_auto_load = \"true\""));
        assert!(read().contains(
            "video_shader_enable = \"true\"\nvideo_shader = \"/d/shaders/shaders_slang/crt/crt-geom.slangp\""
        ));
    }

    #[test]
    fn netplay_arguments_follow_the_role() {
        let host = NetplaySession {
            role: NetplayRole::Host,
            port: 55435,
            nickname: "Sam".to_owned(),
        };
        let strings = |session: &NetplaySession| -> Vec<String> {
            netplay_arguments(session)
                .iter()
                .map(|argument| argument.to_string_lossy().into_owned())
                .collect()
        };
        assert_eq!(
            strings(&host),
            ["--host", "--port", "55435", "--nick", "Sam"]
        );
        let join = NetplaySession {
            role: NetplayRole::Join {
                address: "100.64.0.2".to_owned(),
            },
            ..host
        };
        assert_eq!(
            strings(&join),
            [
                "--connect",
                "100.64.0.2",
                "--port",
                "55435",
                "--nick",
                "Sam"
            ]
        );
    }
}
