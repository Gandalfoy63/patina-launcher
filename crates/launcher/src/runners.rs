//! Proton and Wine: finding installed builds, installing Proton-GE from its
//! official GitHub releases, and building the command for a Windows game.

use std::io::Read;
use std::path::{Component, Path, PathBuf};
use std::process::Command;

use patina_core::game::Runner;
use serde::Deserialize;
use sha2::{Digest, Sha512};

use crate::error::{CommandError, CommandResult, ErrorCode};
use crate::model::RunnerInfo;

const PROTON_GE_LATEST: &str =
    "https://api.github.com/repos/GloriousEggroll/proton-ge-custom/releases/latest";
const MAX_PROTON_ARCHIVE_BYTES: u64 = 2 * 1024 * 1024 * 1024;
const PROTON_SCRIPT: &str = "proton";

/// Every Proton build found: Steam's own, Steam compatibility tools, and the
/// ones Patina installed. Newest name first.
pub fn find_proton_builds(
    steam_root: Option<&Path>,
    steam_libraries: &[PathBuf],
    patina_runners: &Path,
) -> Vec<RunnerInfo> {
    let mut folders: Vec<PathBuf> = Vec::new();
    for library in steam_libraries {
        folders.push(library.join("steamapps").join("common"));
    }
    if let Some(root) = steam_root {
        folders.push(root.join("compatibilitytools.d"));
    }
    folders.push(patina_runners.join("proton"));

    let mut builds: Vec<RunnerInfo> = Vec::new();
    for folder in folders {
        let Ok(entries) = std::fs::read_dir(&folder) else {
            continue;
        };
        for entry in entries.flatten() {
            let path = entry.path();
            let name = entry.file_name().to_string_lossy().into_owned();
            let is_proton =
                name.to_lowercase().contains("proton") && path.join(PROTON_SCRIPT).is_file();
            if !is_proton || builds.iter().any(|build| build.name == name) {
                continue;
            }
            builds.push(RunnerInfo {
                runner: Runner::Proton {
                    version: name.clone(),
                },
                name,
                path: path.display().to_string(),
            });
        }
    }
    builds.sort_by_key(|build| std::cmp::Reverse(natural_key(&build.name)));
    builds
}

/// Sorts `GE-Proton10-12` after `GE-Proton10-4` by comparing numbers as numbers.
fn natural_key(name: &str) -> Vec<(u64, String)> {
    let mut key = Vec::new();
    let mut digits = String::new();
    let mut text = String::new();
    for character in name.chars() {
        if character.is_ascii_digit() {
            digits.push(character);
        } else {
            if !digits.is_empty() {
                key.push((digits.parse().unwrap_or(0), text.clone()));
                digits.clear();
                text.clear();
            }
            text.push(character);
        }
    }
    key.push((digits.parse().unwrap_or(0), text));
    key
}

/// The first `name` in a PATH folder.
pub fn find_on_path(name: &str) -> Option<PathBuf> {
    let path = std::env::var_os("PATH")?;
    std::env::split_paths(&path)
        .map(|dir| dir.join(name))
        .find(|candidate| candidate.is_file())
}

pub fn find_wine() -> Option<RunnerInfo> {
    find_on_path("wine").map(|wine| RunnerInfo {
        runner: Runner::Wine,
        name: "Wine".to_owned(),
        path: wine.display().to_string(),
    })
}

/// What the launcher needs to start a Windows executable on Linux.
pub struct WindowsLaunch<'a> {
    pub executable: &'a Path,
    pub arguments: &'a [String],
    pub prefix: &'a Path,
    pub steam_root: Option<&'a Path>,
}

pub fn windows_command(runner: &RunnerInfo, launch: &WindowsLaunch<'_>) -> CommandResult<Command> {
    std::fs::create_dir_all(launch.prefix)?;
    let mut command = match &runner.runner {
        Runner::Proton { .. } => {
            let mut command = Command::new(Path::new(&runner.path).join(PROTON_SCRIPT));
            command.arg("run");
            command.env("STEAM_COMPAT_DATA_PATH", launch.prefix);
            let client = launch
                .steam_root
                .map(Path::to_path_buf)
                .unwrap_or_else(|| launch.prefix.to_path_buf());
            command.env("STEAM_COMPAT_CLIENT_INSTALL_PATH", client);
            command
        }
        Runner::Wine => {
            let mut command = Command::new(&runner.path);
            command.env("WINEPREFIX", launch.prefix);
            command
        }
        Runner::Native => {
            return Err(CommandError::new(
                ErrorCode::RunnerMissing,
                "a Windows game needs Proton or Wine",
            ));
        }
    };
    command.arg(launch.executable).args(launch.arguments);
    Ok(command)
}

#[derive(Debug, Deserialize)]
struct Release {
    tag_name: String,
    assets: Vec<ReleaseAsset>,
}

#[derive(Debug, Deserialize)]
struct ReleaseAsset {
    name: String,
    browser_download_url: String,
}

/// Downloads the latest Proton-GE, checks its published SHA-512 and unpacks
/// it into `<runners>/proton/<release>`. Returns the installed build.
pub async fn install_proton_ge(
    http: &reqwest::Client,
    runners_dir: &Path,
    on_progress: impl FnMut(u64, Option<u64>),
) -> CommandResult<RunnerInfo> {
    let release: Release = http
        .get(PROTON_GE_LATEST)
        .send()
        .await?
        .error_for_status()?
        .json()
        .await?;
    let archive = release
        .assets
        .iter()
        .find(|asset| asset.name.ends_with(".tar.gz"))
        .ok_or_else(|| CommandError::new(ErrorCode::Network, "the release has no archive"))?;
    let checksum_asset = release
        .assets
        .iter()
        .find(|asset| asset.name.ends_with(".sha512sum"))
        .ok_or_else(|| CommandError::new(ErrorCode::Network, "the release has no checksum"))?;

    let checksum_text = crate::http::get_text(http, &checksum_asset.browser_download_url)
        .await?
        .ok_or_else(|| CommandError::new(ErrorCode::Network, "checksum file missing"))?;
    let expected = parse_sha512sum(&checksum_text).ok_or_else(|| {
        CommandError::new(ErrorCode::ChecksumMismatch, "unreadable checksum file")
    })?;

    let proton_dir = runners_dir.join("proton");
    std::fs::create_dir_all(&proton_dir)?;
    let archive_path = proton_dir.join(&archive.name);
    let is_found = crate::http::download_to(
        http,
        &archive.browser_download_url,
        &archive_path,
        MAX_PROTON_ARCHIVE_BYTES,
        on_progress,
    )
    .await?;
    if !is_found {
        return Err(CommandError::new(ErrorCode::Network, "archive missing"));
    }

    let target = proton_dir.clone();
    let archive_for_task = archive_path.clone();
    let result = tokio::task::spawn_blocking(move || {
        verify_and_unpack(&archive_for_task, &expected, &target)
    })
    .await?;
    let _ = std::fs::remove_file(&archive_path);
    result?;

    let installed = proton_dir.join(&release.tag_name);
    Ok(RunnerInfo {
        runner: Runner::Proton {
            version: release.tag_name.clone(),
        },
        name: release.tag_name,
        path: installed.display().to_string(),
    })
}

/// Reads the hash from a `sha512sum` line: `<hex>  <file name>`.
fn parse_sha512sum(text: &str) -> Option<String> {
    let hash = text.split_whitespace().next()?.to_lowercase();
    (hash.len() == 128 && hash.chars().all(|character| character.is_ascii_hexdigit()))
        .then_some(hash)
}

pub fn sha512_hex(path: &Path) -> std::io::Result<String> {
    let mut file = std::fs::File::open(path)?;
    let mut hasher = Sha512::new();
    let mut buffer = vec![0u8; 1024 * 1024];
    loop {
        let read = file.read(&mut buffer)?;
        if read == 0 {
            break;
        }
        hasher.update(&buffer[..read]);
    }
    Ok(hasher
        .finalize()
        .iter()
        .map(|byte| format!("{byte:02x}"))
        .collect())
}

/// Checks the archive against `expected_sha512`, then unpacks it into
/// `destination`. Entries that would land outside `destination`, and links
/// that point outside it, are refused before anything is written.
pub fn verify_and_unpack(
    archive: &Path,
    expected_sha512: &str,
    destination: &Path,
) -> CommandResult<()> {
    let actual = sha512_hex(archive)?;
    if !actual.eq_ignore_ascii_case(expected_sha512) {
        return Err(CommandError::new(
            ErrorCode::ChecksumMismatch,
            "the download does not match its checksum",
        ));
    }

    let open = || -> CommandResult<tar::Archive<flate2::read::GzDecoder<std::fs::File>>> {
        Ok(tar::Archive::new(flate2::read::GzDecoder::new(
            std::fs::File::open(archive)?,
        )))
    };
    for entry in open()?.entries()? {
        let entry = entry?;
        let path = entry.path()?.into_owned();
        if !is_contained(Path::new(""), &path) {
            return Err(CommandError::new(
                ErrorCode::InvalidInput,
                "the archive has an unsafe path",
            ));
        }
        if let Some(link) = entry.link_name()?
            && !is_contained(path.parent().unwrap_or(Path::new("")), &link)
        {
            return Err(CommandError::new(
                ErrorCode::InvalidInput,
                "the archive has an unsafe link",
            ));
        }
    }

    std::fs::create_dir_all(destination)?;
    let mut archive = open()?;
    archive.set_preserve_permissions(true);
    for entry in archive.entries()? {
        let mut entry = entry?;
        if !entry.unpack_in(destination)? {
            return Err(CommandError::new(
                ErrorCode::InvalidInput,
                "the archive has an unsafe path",
            ));
        }
    }
    Ok(())
}

/// True when `relative`, taken from `base` (itself relative to the archive
/// root), stays inside the archive root.
fn is_contained(base: &Path, relative: &Path) -> bool {
    let mut depth: i64 = 0;
    for component in base.components().chain(relative.components()) {
        match component {
            Component::Normal(_) => depth += 1,
            Component::CurDir => {}
            Component::ParentDir => {
                depth -= 1;
                if depth < 0 {
                    return false;
                }
            }
            Component::RootDir | Component::Prefix(_) => return false,
        }
    }
    true
}

#[cfg(test)]
mod tests {
    use std::io::Write;

    use super::*;

    fn write_archive(path: &Path, entries: &[(&str, &[u8])], links: &[(&str, &str)]) {
        let file = std::fs::File::create(path).expect("archive file");
        let encoder = flate2::write::GzEncoder::new(file, flate2::Compression::fast());
        let mut builder = tar::Builder::new(encoder);
        for (name, data) in entries {
            let mut header = tar::Header::new_gnu();
            header.set_size(data.len() as u64);
            header.set_mode(0o755);
            header.set_cksum();
            builder
                .append_data(&mut header, name, *data)
                .expect("append");
        }
        for (name, target) in links {
            let mut header = tar::Header::new_gnu();
            header.set_entry_type(tar::EntryType::Symlink);
            header.set_size(0);
            builder
                .append_link(&mut header, name, target)
                .expect("link");
        }
        builder
            .into_inner()
            .expect("finish")
            .finish()
            .expect("gzip")
            .flush()
            .expect("flush");
    }

    #[test]
    fn unpacks_a_verified_archive() {
        let temp = tempfile::tempdir().expect("temp");
        let archive = temp.path().join("GE-Proton10-4.tar.gz");
        write_archive(
            &archive,
            &[("GE-Proton10-4/proton", b"#!/bin/sh\n")],
            &[("GE-Proton10-4/files/lib", "../proton")],
        );
        let hash = sha512_hex(&archive).expect("hash");
        let runners = temp.path().join("runners");

        verify_and_unpack(&archive, &hash, &runners.join("proton")).expect("unpack");

        assert!(runners.join("proton/GE-Proton10-4/proton").is_file());
        let builds = find_proton_builds(None, &[], &runners);
        assert_eq!(builds.len(), 1);
        assert_eq!(builds[0].name, "GE-Proton10-4");
    }

    #[test]
    fn refuses_a_checksum_mismatch_before_writing() {
        let temp = tempfile::tempdir().expect("temp");
        let archive = temp.path().join("a.tar.gz");
        write_archive(&archive, &[("a/proton", b"x")], &[]);
        let target = temp.path().join("out");

        let error = verify_and_unpack(&archive, &"0".repeat(128), &target).expect_err("mismatch");

        assert_eq!(error.code, ErrorCode::ChecksumMismatch);
        assert!(!target.exists());
    }

    #[test]
    fn refuses_links_that_escape() {
        let temp = tempfile::tempdir().expect("temp");
        let archive = temp.path().join("evil.tar.gz");
        write_archive(
            &archive,
            &[("a/proton", b"x")],
            &[("a/escape", "../../../etc/passwd")],
        );
        let hash = sha512_hex(&archive).expect("hash");
        let target = temp.path().join("out");

        let error = verify_and_unpack(&archive, &hash, &target).expect_err("unsafe link");

        assert_eq!(error.code, ErrorCode::InvalidInput);
        assert!(
            !target.exists(),
            "nothing is written when one entry is unsafe"
        );
    }

    #[test]
    fn containment_checks() {
        assert!(is_contained(Path::new(""), Path::new("a/b/c")));
        assert!(is_contained(Path::new("a/b"), Path::new("../c")));
        assert!(!is_contained(Path::new("a"), Path::new("../../c")));
        assert!(!is_contained(Path::new(""), Path::new("/etc/passwd")));
    }

    #[test]
    fn parses_sha512sum_files() {
        let hash = "a".repeat(128);
        assert_eq!(
            parse_sha512sum(&format!("{hash}  GE-Proton10-4.tar.gz\n")),
            Some(hash)
        );
        assert_eq!(parse_sha512sum("not a hash"), None);
    }

    #[test]
    fn finds_and_orders_proton_builds_naturally() {
        let temp = tempfile::tempdir().expect("temp");
        let tools = temp.path().join("compatibilitytools.d");
        for name in [
            "GE-Proton10-4",
            "GE-Proton10-12",
            "GE-Proton9-27",
            "not-a-runner",
        ] {
            std::fs::create_dir_all(tools.join(name)).expect("dir");
            if name.contains("Proton") {
                std::fs::write(tools.join(name).join("proton"), b"").expect("script");
            }
        }
        let builds = find_proton_builds(Some(temp.path()), &[], &temp.path().join("none"));
        let names: Vec<&str> = builds.iter().map(|build| build.name.as_str()).collect();
        assert_eq!(
            names,
            vec!["GE-Proton10-12", "GE-Proton10-4", "GE-Proton9-27"]
        );
    }

    #[test]
    fn proton_command_sets_prefix_and_client_path() {
        let temp = tempfile::tempdir().expect("temp");
        let runner = RunnerInfo {
            runner: Runner::Proton {
                version: "GE-Proton10-4".to_owned(),
            },
            name: "GE-Proton10-4".to_owned(),
            path: "/runners/GE-Proton10-4".to_owned(),
        };
        let prefix = temp.path().join("prefix");
        let command = windows_command(
            &runner,
            &WindowsLaunch {
                executable: Path::new("/games/game.exe"),
                arguments: &["-windowed".to_owned()],
                prefix: &prefix,
                steam_root: Some(Path::new("/steam")),
            },
        )
        .expect("command");

        assert_eq!(command.get_program(), "/runners/GE-Proton10-4/proton");
        let arguments: Vec<_> = command.get_args().collect();
        assert_eq!(arguments, ["run", "/games/game.exe", "-windowed"]);
        let environment: Vec<_> = command.get_envs().collect();
        assert!(
            environment.contains(&("STEAM_COMPAT_DATA_PATH".as_ref(), Some(prefix.as_os_str())))
        );
        assert!(prefix.is_dir());
    }
}
