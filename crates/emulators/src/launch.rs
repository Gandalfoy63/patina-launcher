//! The command that starts a game in an emulator.

use std::ffi::OsString;
use std::path::{Path, PathBuf};

use crate::registry::{DataLayout, EmulatorInfo};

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

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct EmulatorCommand {
    pub program: PathBuf,
    pub arguments: Vec<OsString>,
    pub working_directory: Option<PathBuf>,
}

pub fn game_command(
    emulator: &EmulatorInfo,
    installation: &Installation,
    game: &Path,
    is_fullscreen: bool,
) -> EmulatorCommand {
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
            arguments.push("--".into());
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
            Path::new("/g/game.iso"),
            true,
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
    fn ryubing_gets_its_root_folder() {
        let command = game_command(
            find("ryubing").unwrap(),
            &managed("/e/ryubing", "/e/ryubing/data"),
            Path::new("/g/game.nsp"),
            false,
        );
        assert_eq!(strings(&command), ["-r", "/e/ryubing/data", "/g/game.nsp"]);
    }

    #[test]
    fn eden_runs_from_its_folder() {
        let command = game_command(
            find("eden").unwrap(),
            &managed("/e/eden", "/e/eden/user"),
            Path::new("/g/game.xci"),
            true,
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
            Path::new("/g/a.chd"),
            false,
        );
        assert_eq!(strings(&command), ["-batch", "--", "/g/a.chd"]);
    }
}
