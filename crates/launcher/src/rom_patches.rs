//! ROM patches attached to a game (section 8.16). The patch is copied into
//! Patina's data, checked against the ROM when attached, and applied at
//! launch to a copy kept beside the patch. One patch is active at a time;
//! none plays the original.

use std::path::{Path, PathBuf};

use patina_emulators::rom_patch::{self, PatchError, PatchFormat};
use serde::Serialize;
use ts_rs::TS;

use crate::db::now_seconds;
use crate::error::{CommandError, CommandResult, ErrorCode};
use crate::state::AppState;

const PATCHES_DIR: &str = "rom-patches";
const PATCHED_DIR: &str = "patched";
/// Disc lists, compressed images and archives: patching them would patch
/// the wrong bytes.
const UNPATCHABLE_EXTENSIONS: &[&str] = &[
    "m3u", "cue", "gdi", "chd", "cso", "zso", "zip", "7z", "rvz", "wia", "nsp", "xci", "nsz",
    "xcz", "pbp",
];
const MAX_NAME_CHARS: usize = 80;

#[derive(Debug, Clone, Serialize, TS)]
#[ts(export)]
pub struct RomPatch {
    #[ts(type = "number")]
    pub id: i64,
    pub name: String,
    /// `ips`, `bps`, `ups` or `xdelta`.
    pub format: String,
    pub is_active: bool,
    #[ts(type = "number")]
    pub added_at: i64,
}

impl From<PatchError> for CommandError {
    fn from(error: PatchError) -> Self {
        let code = match &error {
            PatchError::WrongBaseRom => ErrorCode::WrongBaseRom,
            PatchError::UnknownFormat => ErrorCode::WrongFile,
            PatchError::Io(_) => ErrorCode::Storage,
            PatchError::WrongResult => ErrorCode::ChecksumMismatch,
            PatchError::Damaged(_) | PatchError::TooLarge | PatchError::Unsupported(_) => {
                ErrorCode::InvalidInput
            }
        };
        CommandError::new(code, error.to_string())
    }
}

fn patches_dir(state: &AppState) -> PathBuf {
    state.paths.data_dir.join(PATCHES_DIR)
}

fn patch_file(state: &AppState, blake3: &str, format: &str) -> PathBuf {
    patches_dir(state).join(format!("{blake3}.{format}"))
}

/// Where the patched copy of `rom` goes: named after the ROM and the patch,
/// so the emulator keeps its saves and states apart from the original's.
fn patched_copy(state: &AppState, patch_id: i64, blake3: &str, rom: &Path) -> Option<PathBuf> {
    let stem = rom.file_stem()?.to_str()?;
    let short: String = blake3.chars().take(8).collect();
    let name = match rom.extension().and_then(|extension| extension.to_str()) {
        Some(extension) => format!("{stem} (patch {short}).{extension}"),
        None => format!("{stem} (patch {short})"),
    };
    Some(
        patches_dir(state)
            .join(PATCHED_DIR)
            .join(patch_id.to_string())
            .join(name),
    )
}

fn is_patchable(rom: &Path) -> bool {
    rom.extension()
        .and_then(|extension| extension.to_str())
        .is_none_or(|extension| {
            !UNPATCHABLE_EXTENSIONS.contains(&extension.to_ascii_lowercase().as_str())
        })
}

/// The ROM's size and modification time, which tell whether it changed.
fn fingerprint(rom: &Path) -> CommandResult<(i64, i64)> {
    let metadata = std::fs::metadata(rom)?;
    let size = i64::try_from(metadata.len()).unwrap_or(i64::MAX);
    let modified = metadata
        .modified()?
        .duration_since(std::time::UNIX_EPOCH)
        .map(|elapsed| i64::try_from(elapsed.as_secs()).unwrap_or(i64::MAX))
        .unwrap_or(0);
    Ok((size, modified))
}

/// The ROM a game launches, from its installed copy.
async fn game_rom(state: &AppState, game_id: &str) -> CommandResult<PathBuf> {
    let options = crate::library::load_launch_options(&state.pool, game_id).await?;
    let source = crate::launch::pick_source(state, game_id, &options).await?;
    if source.launch_kind.as_deref() != Some("rom") {
        return Err(CommandError::new(
            ErrorCode::InvalidInput,
            "patches are for emulated games",
        ));
    }
    source
        .launch_target
        .map(PathBuf::from)
        .ok_or_else(|| CommandError::new(ErrorCode::NotInstalled, "no game file"))
}

pub async fn list(state: &AppState, game_id: &str) -> CommandResult<Vec<RomPatch>> {
    Ok(sqlx::query_as!(
        RomPatch,
        r#"SELECT id AS "id!", name, format, is_active AS "is_active: bool", added_at
           FROM rom_patches WHERE game_id = ? ORDER BY added_at, id"#,
        game_id
    )
    .fetch_all(&state.pool)
    .await?)
}

/// Checks the patch against the game's ROM, then keeps a copy of it.
pub async fn add(state: &AppState, game_id: &str, patch: &Path) -> CommandResult<Vec<RomPatch>> {
    let rom = game_rom(state, game_id).await?;
    if !is_patchable(&rom) {
        return Err(CommandError::new(
            ErrorCode::InvalidInput,
            "this game file cannot be patched: patch the disc image itself",
        ));
    }
    let name: String = patch
        .file_stem()
        .and_then(|stem| stem.to_str())
        .unwrap_or("Patch")
        .chars()
        .take(MAX_NAME_CHARS)
        .collect();
    let patch = patch.to_owned();
    let folder = patches_dir(state);
    let (format, blake3, crc32, (size, modified)) = tokio::task::spawn_blocking(move || {
        let check = rom_patch::inspect(&patch)?;
        let crc32 = rom_patch::crc32_of(&rom)?;
        if check.source_crc32.is_some_and(|wanted| wanted != crc32) {
            return Err(CommandError::from(PatchError::WrongBaseRom));
        }
        let bytes = std::fs::read(&patch)?;
        let blake3 = blake3::hash(&bytes).to_hex().to_string();
        std::fs::create_dir_all(&folder)?;
        let stored = folder.join(format!("{blake3}.{}", check.format.as_str()));
        std::fs::write(&stored, &bytes)?;
        Ok::<_, CommandError>((check.format, blake3, crc32, fingerprint(&rom)?))
    })
    .await??;
    let format = format.as_str();
    let crc32 = i64::from(crc32);
    let now = now_seconds();
    sqlx::query!(
        "INSERT INTO rom_patches (game_id, name, format, patch_blake3, base_crc32, base_size, base_modified, added_at)
         VALUES (?, ?, ?, ?, ?, ?, ?, ?)
         ON CONFLICT (game_id, patch_blake3) DO UPDATE SET
             base_crc32 = excluded.base_crc32, base_size = excluded.base_size,
             base_modified = excluded.base_modified",
        game_id,
        name,
        format,
        blake3,
        crc32,
        size,
        modified,
        now
    )
    .execute(&state.pool)
    .await?;
    list(state, game_id).await
}

/// Makes one patch the one played, or none for the original.
pub async fn set_active(
    state: &AppState,
    game_id: &str,
    patch_id: Option<i64>,
) -> CommandResult<Vec<RomPatch>> {
    let mut transaction = state.pool.begin().await?;
    sqlx::query!(
        "UPDATE rom_patches SET is_active = 0 WHERE game_id = ?",
        game_id
    )
    .execute(&mut *transaction)
    .await?;
    if let Some(patch_id) = patch_id {
        let updated = sqlx::query!(
            "UPDATE rom_patches SET is_active = 1 WHERE id = ? AND game_id = ?",
            patch_id,
            game_id
        )
        .execute(&mut *transaction)
        .await?;
        if updated.rows_affected() == 0 {
            return Err(CommandError::not_found("patch"));
        }
    }
    transaction.commit().await?;
    list(state, game_id).await
}

pub async fn delete(
    state: &AppState,
    game_id: &str,
    patch_id: i64,
) -> CommandResult<Vec<RomPatch>> {
    let row = sqlx::query!(
        "DELETE FROM rom_patches WHERE id = ? AND game_id = ? RETURNING patch_blake3, format",
        patch_id,
        game_id
    )
    .fetch_optional(&state.pool)
    .await?
    .ok_or_else(|| CommandError::not_found("patch"))?;
    // Another game may share the same patch file.
    let is_shared = sqlx::query_scalar!(
        r#"SELECT EXISTS (SELECT 1 FROM rom_patches WHERE patch_blake3 = ?) AS "is_shared!: bool""#,
        row.patch_blake3
    )
    .fetch_one(&state.pool)
    .await?;
    if !is_shared {
        let file = patch_file(state, &row.patch_blake3, &row.format);
        if let Err(error) = tokio::fs::remove_file(&file).await {
            tracing::warn!(%error, "could not delete a patch file");
        }
    }
    let copies = patches_dir(state)
        .join(PATCHED_DIR)
        .join(patch_id.to_string());
    if copies.exists() {
        tokio::fs::remove_dir_all(&copies).await?;
    }
    list(state, game_id).await
}

struct ActivePatch {
    id: i64,
    format: String,
    patch_blake3: String,
    base_crc32: i64,
    base_size: i64,
    base_modified: i64,
}

async fn active(state: &AppState, game_id: &str) -> CommandResult<Option<ActivePatch>> {
    Ok(sqlx::query_as!(
        ActivePatch,
        r#"SELECT id AS "id!", format, patch_blake3, base_crc32, base_size, base_modified
           FROM rom_patches WHERE game_id = ? AND is_active = 1"#,
        game_id
    )
    .fetch_optional(&state.pool)
    .await?)
}

/// The file the emulator gets, without patching: the patched copy's path
/// when a patch is active. Quick resume looks for states under its name.
pub async fn launch_path(state: &AppState, game_id: &str, rom: &Path) -> CommandResult<PathBuf> {
    let Some(patch) = active(state, game_id).await? else {
        return Ok(rom.to_owned());
    };
    Ok(patched_copy(state, patch.id, &patch.patch_blake3, rom).unwrap_or_else(|| rom.to_owned()))
}

/// The file to launch: the ROM, or its patched copy, made now when missing.
/// A ROM that changed since the patch was attached is refused.
pub async fn prepare_launch(state: &AppState, game_id: &str, rom: &Path) -> CommandResult<PathBuf> {
    let Some(patch) = active(state, game_id).await? else {
        return Ok(rom.to_owned());
    };
    let output = patched_copy(state, patch.id, &patch.patch_blake3, rom)
        .ok_or_else(|| CommandError::new(ErrorCode::InvalidInput, "the game file has no name"))?;
    let format = PatchFormat::from_name(&patch.format)
        .ok_or_else(|| CommandError::new(ErrorCode::Internal, "unknown patch format"))?;
    let patch_path = patch_file(state, &patch.patch_blake3, format.as_str());
    let rom = rom.to_owned();
    tokio::task::spawn_blocking(move || {
        let is_unchanged = fingerprint(&rom)? == (patch.base_size, patch.base_modified);
        if output.is_file() && is_unchanged {
            return Ok(output);
        }
        if !is_unchanged && i64::from(rom_patch::crc32_of(&rom)?) != patch.base_crc32 {
            return Err(CommandError::new(
                ErrorCode::WrongBaseRom,
                "the game file changed since the patch was attached",
            ));
        }
        if let Some(parent) = output.parent() {
            std::fs::create_dir_all(parent)?;
        }
        rom_patch::apply(&rom, &patch_path, &output)?;
        Ok(output)
    })
    .await?
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn disc_lists_and_archives_are_not_patched() {
        assert!(is_patchable(Path::new("/roms/Mother 3.gba")));
        assert!(is_patchable(Path::new("/roms/Game.iso")));
        assert!(!is_patchable(Path::new("/roms/Game.CUE")));
        assert!(!is_patchable(Path::new("/roms/Game.chd")));
        assert!(!is_patchable(Path::new("/roms/Game.zip")));
    }
}
