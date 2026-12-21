//! Every emulator Patina can install. This is data: adding one is a new row.
//!
//! Checked on 2026-12-20 (section 8.6 asks for a check at each milestone):
//! - Eden: maintained, stable v0.2.1, official releases on git.eden-emu.dev, GPL-3.0-or-later.
//! - Ryubing: maintained, stable 1.4.0, official releases on git.ryujinx.app, MIT.
//! - Citron: its official repository and downloads were taken down in November 2026, so
//!   Patina lists it but cannot install it.
//! - PCSX2: maintained, stable v2.8.2, official releases on GitHub, GPL-3.0-or-later.

use patina_core::platform::Platform;

use crate::Os;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ReleaseSource {
    GitHub {
        owner: &'static str,
        repo: &'static str,
    },
    Forgejo {
        host: &'static str,
        owner: &'static str,
        repo: &'static str,
    },
}

impl ReleaseSource {
    /// The API address of the latest stable release.
    pub fn latest_release_url(self) -> String {
        match self {
            Self::GitHub { owner, repo } => {
                format!("https://api.github.com/repos/{owner}/{repo}/releases/latest")
            }
            Self::Forgejo { host, owner, repo } => {
                format!("https://{host}/api/v1/repos/{owner}/{repo}/releases/latest")
            }
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PackageKind {
    /// A single executable file, used as is.
    AppImage,
    Zip,
    SevenZip,
}

/// Which release file to download on one system, and what to run in it.
#[derive(Debug, Clone, Copy)]
pub struct Package {
    pub os: Os,
    pub kind: PackageKind,
    /// Every part must appear in the file name.
    pub name_contains: &'static [&'static str],
    pub name_ends_with: &'static str,
    /// Prefer this package on a Steam Deck.
    pub is_steam_deck_build: bool,
    /// File name of the program inside an archive. Unused for AppImages.
    pub executable: &'static str,
}

/// How Patina keeps an emulator's data in its own folder, apart from any copy
/// the user installed themselves.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DataLayout {
    /// Eden: a `user` folder in the working directory (Linux) or next to the
    /// executable (Windows) holds everything.
    PortableUserFolder,
    /// Ryubing: `-r <folder>`.
    RootDataArgument,
    /// PCSX2: `-datapath <folder>`.
    DataPathArgument,
}

pub use patina_core::system::SystemFileKind;

#[derive(Debug, Clone, Copy)]
pub struct EmulatorInfo {
    pub id: &'static str,
    pub name: &'static str,
    pub platforms: &'static [Platform],
    pub homepage: &'static str,
    pub license: &'static str,
    /// `None` when there is no official download to trust.
    pub source: Option<ReleaseSource>,
    pub packages: &'static [Package],
    /// Program names to look for on the PATH, for copies the user installed.
    pub system_programs: &'static [&'static str],
    pub data_layout: DataLayout,
    pub system_files: &'static [SystemFileKind],
}

impl EmulatorInfo {
    pub fn is_installable(&self) -> bool {
        self.source.is_some() && !self.packages.is_empty()
    }

    pub fn packages_for(&self, os: Os) -> impl Iterator<Item = &Package> {
        self.packages.iter().filter(move |package| package.os == os)
    }
}

pub const EMULATORS: &[EmulatorInfo] = &[
    EmulatorInfo {
        id: "eden",
        name: "Eden",
        platforms: &[Platform::Switch],
        homepage: "https://eden-emu.dev",
        license: "GPL-3.0-or-later",
        source: Some(ReleaseSource::Forgejo {
            host: "git.eden-emu.dev",
            owner: "eden-emu",
            repo: "eden",
        }),
        packages: &[
            Package {
                os: Os::Linux,
                kind: PackageKind::AppImage,
                name_contains: &["Eden-Linux-", "-steamdeck-gcc-standard"],
                name_ends_with: ".AppImage",
                is_steam_deck_build: true,
                executable: "",
            },
            Package {
                os: Os::Linux,
                kind: PackageKind::AppImage,
                name_contains: &["Eden-Linux-", "-amd64-gcc-standard"],
                name_ends_with: ".AppImage",
                is_steam_deck_build: false,
                executable: "",
            },
            Package {
                os: Os::Windows,
                kind: PackageKind::Zip,
                name_contains: &["Eden-Windows-", "-amd64-msvc-standard"],
                name_ends_with: ".zip",
                is_steam_deck_build: false,
                executable: "eden.exe",
            },
        ],
        system_programs: &["eden"],
        data_layout: DataLayout::PortableUserFolder,
        system_files: &[SystemFileKind::SwitchKeys, SystemFileKind::SwitchFirmware],
    },
    EmulatorInfo {
        id: "ryubing",
        name: "Ryubing",
        platforms: &[Platform::Switch],
        homepage: "https://ryujinx.app",
        license: "MIT",
        source: Some(ReleaseSource::Forgejo {
            host: "git.ryujinx.app",
            owner: "projects",
            repo: "Ryubing",
        }),
        packages: &[
            Package {
                os: Os::Linux,
                kind: PackageKind::AppImage,
                name_contains: &["ryujinx-", "-x64"],
                name_ends_with: ".AppImage",
                is_steam_deck_build: false,
                executable: "",
            },
            Package {
                os: Os::Windows,
                kind: PackageKind::Zip,
                name_contains: &["ryujinx-", "-win_x64"],
                name_ends_with: ".zip",
                is_steam_deck_build: false,
                executable: "Ryujinx.exe",
            },
        ],
        system_programs: &["Ryujinx", "ryujinx"],
        data_layout: DataLayout::RootDataArgument,
        system_files: &[SystemFileKind::SwitchKeys, SystemFileKind::SwitchFirmware],
    },
    EmulatorInfo {
        id: "citron",
        name: "Citron",
        platforms: &[Platform::Switch],
        homepage: "https://citron-emu.org",
        license: "GPL-3.0-or-later",
        source: None,
        packages: &[],
        system_programs: &["citron"],
        data_layout: DataLayout::PortableUserFolder,
        system_files: &[SystemFileKind::SwitchKeys, SystemFileKind::SwitchFirmware],
    },
    EmulatorInfo {
        id: "pcsx2",
        name: "PCSX2",
        platforms: &[Platform::Ps2],
        homepage: "https://pcsx2.net",
        license: "GPL-3.0-or-later",
        source: Some(ReleaseSource::GitHub {
            owner: "PCSX2",
            repo: "pcsx2",
        }),
        packages: &[
            Package {
                os: Os::Linux,
                kind: PackageKind::AppImage,
                name_contains: &["pcsx2-", "-linux-appimage-x64-Qt"],
                name_ends_with: ".AppImage",
                is_steam_deck_build: false,
                executable: "",
            },
            Package {
                os: Os::Windows,
                kind: PackageKind::SevenZip,
                name_contains: &["pcsx2-", "-windows-x64-Qt"],
                name_ends_with: "-Qt.7z",
                is_steam_deck_build: false,
                executable: "pcsx2-qt.exe",
            },
        ],
        system_programs: &["pcsx2-qt"],
        data_layout: DataLayout::DataPathArgument,
        system_files: &[SystemFileKind::Ps2Bios],
    },
];

pub fn find(id: &str) -> Option<&'static EmulatorInfo> {
    EMULATORS.iter().find(|emulator| emulator.id == id)
}

/// Emulators for `platform`, in the platform table's order (first is the default).
pub fn for_platform(platform: Platform) -> Vec<&'static EmulatorInfo> {
    platform
        .info()
        .emulators
        .iter()
        .filter_map(|id| find(id))
        .collect()
}

/// The emulator to mark **Recommended** for `platform` when the linked Depot
/// offers `available` system files: the first one Patina can install, in
/// table order, that needs system files and finds every one of them there.
pub fn recommended_for(
    platform: Platform,
    available: &[SystemFileKind],
) -> Option<&'static EmulatorInfo> {
    for_platform(platform).into_iter().find(|emulator| {
        emulator.is_installable()
            && !emulator.system_files.is_empty()
            && emulator
                .system_files
                .iter()
                .all(|kind| available.contains(kind))
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn ids_are_unique() {
        let mut ids: Vec<_> = EMULATORS.iter().map(|emulator| emulator.id).collect();
        ids.sort_unstable();
        ids.dedup();
        assert_eq!(ids.len(), EMULATORS.len());
    }

    #[test]
    fn every_emulator_is_listed_by_its_platforms() {
        for emulator in EMULATORS {
            for platform in emulator.platforms {
                assert!(
                    platform.info().emulators.contains(&emulator.id),
                    "{} is missing from the {platform:?} row",
                    emulator.id
                );
            }
        }
    }

    #[test]
    fn switch_defaults_to_eden_and_ps2_to_pcsx2() {
        let switch: Vec<_> = for_platform(Platform::Switch)
            .iter()
            .map(|e| e.id)
            .collect();
        assert_eq!(switch, ["eden", "ryubing", "citron"]);
        assert_eq!(for_platform(Platform::Ps2)[0].id, "pcsx2");
    }

    #[test]
    fn citron_is_listed_but_not_installable() {
        assert!(!find("citron").unwrap().is_installable());
        assert!(find("eden").unwrap().is_installable());
    }

    #[test]
    fn archives_name_their_executable() {
        for emulator in EMULATORS {
            for package in emulator.packages {
                let needs_executable = package.kind != PackageKind::AppImage;
                assert_eq!(
                    !package.executable.is_empty(),
                    needs_executable,
                    "{}",
                    emulator.id
                );
            }
        }
    }

    #[test]
    fn recommends_the_first_emulator_the_depot_can_complete() {
        let both = [SystemFileKind::SwitchKeys, SystemFileKind::SwitchFirmware];
        assert_eq!(
            recommended_for(Platform::Switch, &both).map(|e| e.id),
            Some("eden")
        );
        // Keys alone leave every Switch emulator without its firmware.
        assert!(recommended_for(Platform::Switch, &[SystemFileKind::SwitchKeys]).is_none());
        assert_eq!(
            recommended_for(Platform::Ps2, &[SystemFileKind::Ps2Bios]).map(|e| e.id),
            Some("pcsx2")
        );
        // Emulators that need nothing get no badge from the Depot.
        assert!(recommended_for(Platform::Gba, &both).is_none());
        assert!(recommended_for(Platform::Ps2, &[]).is_none());
    }
}
