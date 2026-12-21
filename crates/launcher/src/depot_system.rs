//! System files from the linked Depot: Switch keys and firmware, PlayStation
//! 2 BIOS. They are downloaded to a private folder, checked against the
//! Depot's checksums, then installed through the same code as a file the user
//! picks. Their contents are never logged.

use std::path::{Path, PathBuf};

use futures_util::StreamExt;
use patina_core::api::DepotSystemFile;
use patina_core::platform::{PLATFORMS, Platform};
use patina_core::system::SystemFileKind;
use patina_emulators::registry::{self, EmulatorInfo};
use serde::Serialize;
use tokio::io::AsyncWriteExt;
use ts_rs::TS;

use crate::depot::{self, DepotClient};
use crate::downloads::{blake3_file, is_safe_file_path};
use crate::emulators::{self, EmulatorStatus};
use crate::error::{CommandError, CommandResult, ErrorCode};
use crate::state::AppState;

/// Downloads in progress live here, removed when done.
const DOWNLOAD_DIR: &str = "system-files.downloading";

/// What the linked Depot offers for emulators.
#[derive(Debug, Clone, Default, Serialize, TS)]
#[ts(export)]
pub struct DepotSystemFiles {
    pub is_linked: bool,
    pub kinds: Vec<SystemFileKind>,
    /// Per platform, the emulator to mark **Recommended**.
    pub recommended: Vec<EmulatorRecommendation>,
}

#[derive(Debug, Clone, Serialize, TS)]
#[ts(export)]
pub struct EmulatorRecommendation {
    pub platform: Platform,
    pub emulator_id: String,
}

/// The recommendation for every platform, given the kinds a Depot offers.
pub fn recommendations(kinds: &[SystemFileKind]) -> Vec<EmulatorRecommendation> {
    PLATFORMS
        .iter()
        .filter_map(|info| {
            let emulator = registry::recommended_for(info.platform, kinds)?;
            Some(EmulatorRecommendation {
                platform: info.platform,
                emulator_id: emulator.id.to_owned(),
            })
        })
        .collect()
}

pub async fn available(state: &AppState) -> CommandResult<DepotSystemFiles> {
    let client = match depot::reachable_client_for(&state.pool, &state.profile_id()).await {
        Ok(client) => client,
        Err(error) if error.code == ErrorCode::NotLinked => return Ok(DepotSystemFiles::default()),
        Err(error) => return Err(error),
    };
    let kinds: Vec<SystemFileKind> = client
        .system_files()
        .await?
        .into_iter()
        .map(|file| file.kind)
        .collect();
    Ok(DepotSystemFiles {
        is_linked: true,
        recommended: recommendations(&kinds),
        kinds,
    })
}

/// Downloads `kind` from the Depot and installs it for `emulator`.
pub async fn install(
    state: &AppState,
    emulator: &'static EmulatorInfo,
    kind: SystemFileKind,
) -> CommandResult<EmulatorStatus> {
    if !emulator.system_files.contains(&kind) {
        return Err(CommandError::new(
            ErrorCode::InvalidInput,
            "this emulator does not use that file",
        ));
    }
    let client = depot::reachable_client_for(&state.pool, &state.profile_id()).await?;
    let offered: DepotSystemFile = client
        .system_files()
        .await?
        .into_iter()
        .find(|file| file.kind == kind)
        .ok_or_else(|| CommandError::not_found("system files on the Depot"))?;
    let folder = state
        .paths
        .data_dir
        .join(DOWNLOAD_DIR)
        .join(uuid::Uuid::new_v4().to_string());
    tokio::fs::create_dir_all(&folder).await?;
    let result = download_and_install(state, &client, &offered, &folder, emulator, kind).await;
    if let Err(error) = tokio::fs::remove_dir_all(&folder).await {
        tracing::warn!(%error, "could not remove downloaded system files");
    }
    result
}

async fn download_and_install(
    state: &AppState,
    client: &DepotClient,
    offered: &DepotSystemFile,
    folder: &Path,
    emulator: &'static EmulatorInfo,
    kind: SystemFileKind,
) -> CommandResult<EmulatorStatus> {
    let detail = client.system_file(&offered.id).await?;
    let mut downloaded = Vec::new();
    for file in &detail.files {
        if !is_safe_file_path(&file.path) {
            return Err(CommandError::new(
                ErrorCode::InvalidInput,
                "the Depot listed a file outside its folder",
            ));
        }
        let destination = folder.join(&file.path);
        let expected = u64::try_from(file.size_bytes).unwrap_or(0);
        download_one(client, &offered.id, &file.path, &destination, expected).await?;
        let path = destination.clone();
        let actual = tokio::task::spawn_blocking(move || blake3_file(&path)).await??;
        if actual != file.blake3.to_ascii_lowercase() {
            return Err(CommandError::new(
                ErrorCode::ChecksumMismatch,
                "a system file from the Depot is damaged",
            ));
        }
        downloaded.push(destination);
    }
    let sources = sources_for(kind, folder, &downloaded);
    if sources.is_empty() {
        return Err(CommandError::new(
            ErrorCode::InvalidInput,
            "the Depot's files are not what this emulator needs",
        ));
    }
    let mut status = None;
    let mut last_error = None;
    for source in sources {
        match emulators::import_system_file(&state.paths, emulator, kind, source).await {
            Ok(installed) => status = Some(installed),
            // A BIOS folder may hold companion files that are not a BIOS.
            Err(error) if kind == SystemFileKind::Ps2Bios && error.code == ErrorCode::WrongFile => {
                last_error = Some(error);
            }
            Err(error) => return Err(error),
        }
    }
    match (status, last_error) {
        (Some(status), _) => Ok(status),
        (None, Some(error)) => Err(error),
        (None, None) => Err(CommandError::not_found("system files on the Depot")),
    }
}

/// What to hand to the importer: key files one by one (product keys first),
/// firmware as the whole folder, and each file of a BIOS folder.
pub fn sources_for(kind: SystemFileKind, folder: &Path, files: &[PathBuf]) -> Vec<PathBuf> {
    match kind {
        SystemFileKind::SwitchFirmware => vec![folder.to_owned()],
        SystemFileKind::SwitchKeys => {
            let mut keys: Vec<PathBuf> = files
                .iter()
                .filter(|file| {
                    file.extension()
                        .is_some_and(|extension| extension.eq_ignore_ascii_case("keys"))
                })
                .cloned()
                .collect();
            // `prod.keys` sorts before `title.keys`; keep it first explicitly.
            keys.sort_by_key(|file| {
                !file
                    .file_name()
                    .is_some_and(|name| name.eq_ignore_ascii_case("prod.keys"))
            });
            keys
        }
        SystemFileKind::Ps2Bios => files.to_vec(),
    }
}

async fn download_one(
    client: &DepotClient,
    system_file_id: &str,
    path: &str,
    destination: &Path,
    expected: u64,
) -> CommandResult<()> {
    if let Some(parent) = destination.parent() {
        tokio::fs::create_dir_all(parent).await?;
    }
    let response = client.system_file_data(system_file_id, path).await?;
    let mut output = tokio::fs::File::create(destination).await?;
    let mut received: u64 = 0;
    let mut stream = response.bytes_stream();
    while let Some(chunk) = stream.next().await {
        let chunk = chunk?;
        received += chunk.len() as u64;
        if received > expected {
            return Err(CommandError::new(
                ErrorCode::ChecksumMismatch,
                "the Depot sent more than the file size",
            ));
        }
        output.write_all(&chunk).await?;
    }
    output.flush().await?;
    if received != expected {
        return Err(CommandError::new(
            ErrorCode::Network,
            "the download ended early",
        ));
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn recommends_per_platform_from_the_depot_kinds() {
        let recommended = recommendations(&[SystemFileKind::Ps2Bios]);
        assert_eq!(recommended.len(), 1);
        assert_eq!(recommended[0].platform, Platform::Ps2);
        assert_eq!(recommended[0].emulator_id, "pcsx2");
        assert!(recommendations(&[]).is_empty());
    }

    #[test]
    fn hands_key_files_over_product_keys_first() {
        // Paths only: tests never write key files.
        let folder = Path::new("/downloads");
        let files = [
            folder.join("title.keys"),
            folder.join("readme.txt"),
            folder.join("prod.keys"),
        ];
        let sources = sources_for(SystemFileKind::SwitchKeys, folder, &files);
        assert_eq!(
            sources,
            vec![folder.join("prod.keys"), folder.join("title.keys")]
        );
        assert_eq!(
            sources_for(SystemFileKind::SwitchFirmware, folder, &files),
            vec![folder.to_owned()]
        );
    }
}
