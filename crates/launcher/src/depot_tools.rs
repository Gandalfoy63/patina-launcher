//! Tools from the linked Depot: whatever the owner put in its tools folder.
//! A tool is saved in the Downloads folder and checked; Patina never runs it.

use std::path::{Path, PathBuf};

use patina_core::api::{DepotTool, DepotToolDetail};

use crate::depot::{self, DepotClient};
use crate::depot_system::{damaged, save_response};
use crate::downloads::{blake3_file, is_safe_file_path};
use crate::error::{CommandError, CommandResult, ErrorCode};
use crate::state::AppState;

const FOLDER: &str = "Patina tools";

pub async fn list(state: &AppState) -> CommandResult<Vec<DepotTool>> {
    let client = depot::reachable_client_for(&state.pool, &state.profile_id()).await?;
    match client.tools().await {
        // A Depot from before tools existed.
        Err(error) if error.code == ErrorCode::NotFound => Ok(Vec::new()),
        answer => answer,
    }
}

/// `name`, or `name (2)` when something has that name already.
fn free_path(folder: &Path, name: &str) -> PathBuf {
    let (stem, extension) = match name.rsplit_once('.') {
        Some((stem, extension)) if !stem.is_empty() => (stem, format!(".{extension}")),
        _ => (name, String::new()),
    };
    (1..)
        .map(|number| match number {
            1 => folder.join(name),
            _ => folder.join(format!("{stem} ({number}){extension}")),
        })
        .find(|path| !path.exists())
        .expect("one of endless names is free")
}

pub async fn download(state: &AppState, tool_id: &str) -> CommandResult<String> {
    let client = depot::reachable_client_for(&state.pool, &state.profile_id()).await?;
    let detail = client.tool(tool_id).await?;
    let name = detail.tool.name.clone();
    if !is_safe_file_path(&name) || name.contains('/') {
        return Err(outside());
    }
    let downloads = dirs::download_dir()
        .or_else(|| Some(dirs::home_dir()?.join("Downloads")))
        .ok_or_else(|| CommandError::not_found("Downloads folder"))?;
    let folder = downloads.join(FOLDER);
    // Under a hidden name until every file is there and checked.
    let partial = folder.join(format!(".{}.part", uuid::Uuid::new_v4()));
    tokio::fs::create_dir_all(&partial).await?;
    let result = fetch(&client, &detail, &partial).await;
    let result = match result {
        Ok(saved) => {
            let target = free_path(&folder, &name);
            tokio::fs::rename(&saved, &target).await?;
            Ok(target.to_string_lossy().into_owned())
        }
        Err(error) => Err(error),
    };
    if partial.exists()
        && let Err(error) = tokio::fs::remove_dir_all(&partial).await
    {
        tracing::warn!(%error, "could not remove a partial tool download");
    }
    result
}

fn outside() -> CommandError {
    CommandError::new(
        ErrorCode::InvalidInput,
        "the Depot listed a file outside its folder",
    )
}

/// Saves every file under `partial` and gives what to move into place: the
/// file itself for a tool of one file, else the folder.
async fn fetch(
    client: &DepotClient,
    detail: &DepotToolDetail,
    partial: &Path,
) -> CommandResult<PathBuf> {
    for file in &detail.files {
        if !is_safe_file_path(&file.path) {
            return Err(outside());
        }
        let destination = partial.join(&file.path);
        let expected = u64::try_from(file.size_bytes).unwrap_or(0);
        let response = client.tool_data(&detail.tool.id, &file.path).await?;
        save_response(response, &destination, expected).await?;
        let path = destination.clone();
        let actual = tokio::task::spawn_blocking(move || blake3_file(&path)).await??;
        if actual != file.blake3.to_ascii_lowercase() {
            return Err(damaged("a tool from the Depot is damaged"));
        }
    }
    Ok(match detail.files.as_slice() {
        [only] if only.path == detail.tool.name => partial.join(&only.path),
        _ => partial.to_owned(),
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_second_download_gets_its_own_name() {
        let folder = tempfile::tempdir().unwrap();
        let first = free_path(folder.path(), "rufus.exe");
        assert_eq!(first, folder.path().join("rufus.exe"));
        std::fs::write(&first, b"x").unwrap();
        assert_eq!(
            free_path(folder.path(), "rufus.exe"),
            folder.path().join("rufus (2).exe")
        );
        std::fs::create_dir(folder.path().join("Tool")).unwrap();
        assert_eq!(
            free_path(folder.path(), "Tool"),
            folder.path().join("Tool (2)")
        );
    }
}
