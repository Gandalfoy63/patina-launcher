//! The command that starts a game in an emulator.

use std::ffi::OsString;
use std::path::{Path, PathBuf};

use patina_core::netplay::NetplaySession;

use crate::registry::{DataLayout, EmulatorInfo};
use crate::retroarch;

/// Where the emulator program comes from.
#[derive(Debug, Clone)]
pub enum Installation {
    /// Installed by Patina, with its own data folder.
    Managed {
        root: PathBuf,
        program: PathBuf,
        data_dir: PathBuf,
    },
    /// A copy the user installed; it keeps its own settings.
    System { program: PathBuf },
}

impl Installation {
    pub fn program(&self) -> &Path {
        match self {
            Self::Managed { program, .. } | Self::System { program } => program,
        }
    }
}

/// Patina's folders, the game's own settings, then quick resume: RetroArch
/// loads the files given to `--appendconfig` in order, separated by `|`.
fn append_configs(data_dir: &Path) -> OsString {
    let patina = data_dir.join(retroarch::PATINA_CONFIG_FILE);
    if data_dir.to_string_lossy().contains('|') {
        // A `|` in the folder would split the list: Patina's file only.
        return patina.into_os_string();
    }
    let mut list = patina.into_os_string();
    for file in [
        crate::game_settings::RETROARCH_GAME_CONFIG_FILE,
        crate::quick_resume::RETROARCH_RESUME_CONFIG_FILE,
    ] {
        list.push("|");
        list.push(data_dir.join(file));
    }
    list
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct EmulatorCommand {
    pub program: PathBuf,
    pub arguments: Vec<OsString>,
    pub working_directory: Option<PathBuf>,
}

/// One game to start, and how.
#[derive(Debug, Clone, Copy)]
pub struct GameLaunch<'a> {
    pub game: &'a Path,
    pub is_fullscreen: bool,
    /// RetroArch: the core for the game's platform, installed beforehand.
    pub core: Option<&'a Path>,
    pub netplay: Option<&'a NetplaySession>,
    /// PCSX2: the quick-resume state to boot.
    pub state_file: Option<&'a Path>,
}

pub fn game_command(
    emulator: &EmulatorInfo,
    installation: &Installation,
    launch: &GameLaunch<'_>,
) -> EmulatorCommand {
    let GameLaunch {
        game,
        is_fullscreen,
        core,
        netplay,
        state_file,
    } = *launch;
    let mut arguments: Vec<OsString> = Vec::new();
    let mut working_directory = installation.program().parent().map(Path::to_path_buf);

    if let Installation::Managed { root, data_dir, .. } = installation {
        match emulator.data_layout {
            // Eden finds its `user` folder in the working directory.
            DataLayout::PortableUserFolder => {
                if cfg!(not(windows)) {
                    working_directory = Some(root.clone());
                }
            }
            DataLayout::RootDataArgument => {
                arguments.push("-r".into());
                arguments.push(data_dir.clone().into());
            }
            DataLayout::DataPathArgument => {
                arguments.push("-datapath".into());
                arguments.push(data_dir.clone().into());
            }
            DataLayout::RetroArchConfig => {
                arguments.push("--config".into());
                arguments.push(data_dir.join(retroarch::CONFIG_FILE).into());
                arguments.push("--appendconfig".into());
                arguments.push(append_configs(data_dir));
            }
        }
    }

    match emulator.data_layout {
        // Eden and Citron: `-f -g <game>`.
        DataLayout::PortableUserFolder => {
            if is_fullscreen {
                arguments.push("-f".into());
            }
            arguments.push("-g".into());
            arguments.push(game.into());
        }
        // Ryubing: `--fullscreen <game>`.
        DataLayout::RootDataArgument => {
            if is_fullscreen {
                arguments.push("--fullscreen".into());
            }
            arguments.push(game.into());
        }
        // PCSX2: `-batch` quits with the game, so the session ends with it.
        DataLayout::DataPathArgument => {
            arguments.push("-batch".into());
            if is_fullscreen {
                arguments.push("-fullscreen".into());
            }
            if let Some(state) = state_file {
                arguments.extend(crate::quick_resume::pcsx2_arguments(state));
            }
            arguments.push("--".into());
            arguments.push(game.into());
        }
        // RetroArch: `-L <core> [-f] [netplay] <game>`.
        DataLayout::RetroArchConfig => {
            if let Some(core) = core {
                arguments.push("-L".into());
                arguments.push(core.into());
            }
            if is_fullscreen {
                arguments.push("-f".into());
            }
            if let Some(session) = netplay {
                arguments.extend(retroarch::netplay_arguments(session));
            }
            arguments.push(game.into());
        }
    }

    EmulatorCommand {
        program: installation.program().to_owned(),
        arguments,
        working_directory,
    }
}

/// A program on the PATH, for copies the user installed themselves.
pub fn find_system_program(emulator: &EmulatorInfo) -> Option<PathBuf> {
    let path = std::env::var_os("PATH")?;
    for folder in std::env::split_paths(&path) {
        for name in emulator.system_programs {
            let candidates = if cfg!(windows) {
                vec![folder.join(format!("{name}.exe"))]
            } else {
                vec![folder.join(name)]
            };
            if let Some(found) = candidates.into_iter().find(|candidate| candidate.is_file()) {
                return Some(found);
            }
        }
    }
    None
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::registry::find;

    fn strings(command: &EmulatorCommand) -> Vec<String> {
        command
            .arguments
            .iter()
            .map(|argument| argument.to_string_lossy().into_owned())
            .collect()
    }

    fn launch(game: &Path, is_fullscreen: bool) -> GameLaunch<'_> {
        GameLaunch {
            game,
            is_fullscreen,
            core: None,
            netplay: None,
            state_file: None,
        }
    }

    #[test]
    fn retroarch_loads_patina_folders_the_core_and_netplay() {
        let session = NetplaySession {
            role: patina_core::netplay::NetplayRole::Host,
            port: 55435,
            nickname: "Sam".to_owned(),
        };
        let command = game_command(
            find("retroarch").unwrap(),
            &managed("/e/retroarch", "/e/retroarch/data"),
            &GameLaunch {
                game: Path::new("/g/zelda.sfc"),
                is_fullscreen: true,
                core: Some(Path::new("/e/retroarch/data/cores/snes9x_libretro.so")),
                netplay: Some(&session),
                state_file: None,
            },
        );
        let data = Path::new("/e/retroarch/data");
        let config = data.join("retroarch.cfg");
        let patina = format!(
            "{}|{}|{}",
            data.join("patina.cfg").display(),
            data.join("patina-game.cfg").display(),
            data.join("patina-resume.cfg").display()
        );
        assert_eq!(
            strings(&command),
            [
                "--config",
                config.to_str().unwrap(),
                "--appendconfig",
                patina.as_str(),
                "-L",
                "/e/retroarch/data/cores/snes9x_libretro.so",
                "-f",
                "--host",
                "--port",
                "55435",
                "--nick",
                "Sam",
                "/g/zelda.sfc"
            ]
        );
    }

    fn managed(root: &str, data: &str) -> Installation {
        Installation::Managed {
            root: root.into(),
            program: format!("{root}/app/emu").into(),
            data_dir: data.into(),
        }
    }

    #[test]
    fn pcsx2_gets_its_data_folder_and_quits_with_the_game() {
        let command = game_command(
            find("pcsx2").unwrap(),
            &managed("/e/pcsx2", "/e/pcsx2/data"),
            &launch(Path::new("/g/game.iso"), true),
        );
        assert_eq!(
            strings(&command),
            [
                "-datapath",
                "/e/pcsx2/data",
                "-batch",
                "-fullscreen",
                "--",
                "/g/game.iso"
            ]
        );
    }

    #[test]
    fn pcsx2_boots_the_quick_resume_state() {
        let state = Path::new("/e/pcsx2/data/sstates/SLUS-20062 (A1B2C3D4).resume.p2s");
        let command = game_command(
            find("pcsx2").unwrap(),
            &managed("/e/pcsx2", "/e/pcsx2/data"),
            &GameLaunch {
                state_file: Some(state),
                ..launch(Path::new("/g/game.iso"), false)
            },
        );
        assert_eq!(
            strings(&command),
            [
                "-datapath",
                "/e/pcsx2/data",
                "-batch",
                "-statefile",
                state.to_str().unwrap(),
                "--",
                "/g/game.iso"
            ]
        );
    }

    #[test]
    fn ryubing_gets_its_root_folder() {
        let command = game_command(
            find("ryubing").unwrap(),
            &managed("/e/ryubing", "/e/ryubing/data"),
            &launch(Path::new("/g/game.nsp"), false),
        );
        assert_eq!(strings(&command), ["-r", "/e/ryubing/data", "/g/game.nsp"]);
    }

    #[test]
    fn eden_runs_from_its_folder() {
        let command = game_command(
            find("eden").unwrap(),
            &managed("/e/eden", "/e/eden/user"),
            &launch(Path::new("/g/game.xci"), true),
        );
        assert_eq!(strings(&command), ["-f", "-g", "/g/game.xci"]);
        if cfg!(not(windows)) {
            assert_eq!(
                command.working_directory.as_deref(),
                Some(Path::new("/e/eden"))
            );
        }
    }

    #[test]
    fn a_system_copy_keeps_its_own_settings() {
        let installation = Installation::System {
            program: "/usr/bin/pcsx2-qt".into(),
        };
        let command = game_command(
            find("pcsx2").unwrap(),
            &installation,
            &launch(Path::new("/g/a.chd"), false),
        );
        assert_eq!(strings(&command), ["-batch", "--", "/g/a.chd"]);
    }
}
