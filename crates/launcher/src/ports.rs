//! Native ports from decompilation projects (section 8.16): the game page
//! says when one exists for a game, and with the setting on Patina installs
//! it from the project's official GitHub release, checks the asset against
//! the SHA-256 digest GitHub publishes, unpacks it safely, and hands it the
//! user's own ROM. Nothing from an archive runs during the install.

use std::io::Read;
use std::path::{Path, PathBuf};

use patina_core::ports::{NativePort, RomSetup, port, ports_for};
use patina_importers::archive::{self, ArchiveKind};
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use ts_rs::TS;

use crate::db::now_seconds;
use crate::error::{CommandError, CommandResult, ErrorCode};
use crate::state::AppState;

const PORTS_DIR: &str = "ports";
const GITHUB_API: &str = "https://api.github.com/repos";
const MAX_ASSET_BYTES: u64 = 1024 * 1024 * 1024;
const MAX_UNPACKED_BYTES: u64 = 4 * 1024 * 1024 * 1024;
const PROGRAM_SEARCH_DEPTH: usize = 3;
const SOURCE_PREFIX: &str = "port:";
const SHA256_PREFIX: &str = "sha256:";
const SHA256_HEX_DIGITS: usize = 64;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, TS)]
#[serde(rename_all = "snake_case")]
#[ts(export)]
pub enum PortRomStep {
    /// The port asks for the ROM on its first start.
    PickInPort,
    /// Patina gives the port the ROM.
    Automatic,
}

#[derive(Debug, Clone, Serialize, TS)]
#[ts(export)]
pub struct InstalledPort {
    pub version: String,
    #[ts(type = "number")]
    pub installed_at: i64,
}

#[derive(Debug, Clone, Serialize, TS)]
#[ts(export)]
pub struct PortInfo {
    pub id: String,
    pub name: String,
    pub repository: String,
    pub rom_note: String,
    pub rom_step: PortRomStep,
    /// The project publishes a build for this system.
    pub is_available_here: bool,
    pub installed: Option<InstalledPort>,
}

#[derive(Debug, Clone, Serialize, TS)]
#[ts(export)]
pub struct GamePorts {
    /// Installing ports is turned on in settings.
    pub is_enabled: bool,
    pub ports: Vec<PortInfo>,
    /// The game's ROM, for a port that asks for it.
    pub rom_path: Option<String>,
}

#[derive(Deserialize)]
struct Release {
    tag_name: String,
    assets: Vec<Asset>,
}

#[derive(Deserialize)]
struct Asset {
    name: String,
    size: u64,
    browser_download_url: String,
    digest: Option<String>,
}

fn asset_suffix(port: &NativePort) -> Option<&'static str> {
    if cfg!(windows) {
        port.windows_asset
    } else if cfg!(target_os = "linux") {
        port.linux_asset
    } else {
        None
    }
}

async fn matching_ports(
    state: &AppState,
    game_id: &str,
) -> CommandResult<Vec<&'static NativePort>> {
    let Ok(platform) = crate::launch::game_platform(state, game_id).await else {
        return Ok(Vec::new());
    };
    let title = sqlx::query_scalar!("SELECT title FROM games WHERE id = ?", game_id)
        .fetch_optional(&state.pool)
        .await?
        .ok_or_else(|| CommandError::not_found("game"))?;
    Ok(ports_for(platform, &title))
}

async fn rom_path(state: &AppState, game_id: &str) -> CommandResult<Option<String>> {
    Ok(sqlx::query_scalar!(
        "SELECT launch_target FROM game_sources
         WHERE game_id = ? AND is_installed = 1 AND launch_kind = 'rom' ORDER BY id LIMIT 1",
        game_id
    )
    .fetch_optional(&state.pool)
    .await?
    .flatten())
}

pub async fn for_game(state: &AppState, game_id: &str) -> CommandResult<GamePorts> {
    let settings = crate::db::load_settings(&state.pool).await?;
    let matching = matching_ports(state, game_id).await?;
    let mut ports = Vec::new();
    for found in matching {
        let installed = sqlx::query!(
            "SELECT version, installed_at FROM native_ports WHERE port_id = ? AND game_id = ?",
            found.id,
            game_id
        )
        .fetch_optional(&state.pool)
        .await?
        .map(|row| InstalledPort {
            version: row.version,
            installed_at: row.installed_at,
        });
        ports.push(PortInfo {
            id: found.id.to_owned(),
            name: found.name.to_owned(),
            repository: found.repository.to_owned(),
            rom_note: found.rom_note.to_owned(),
            rom_step: match found.rom_setup {
                RomSetup::AskedByPort => PortRomStep::PickInPort,
                RomSetup::BesideProgram | RomSetup::CopiedTo(_) => PortRomStep::Automatic,
            },
            is_available_here: asset_suffix(found).is_some(),
            installed,
        });
    }
    let rom_path = if ports.is_empty() {
        None
    } else {
        rom_path(state, game_id).await?
    };
    Ok(GamePorts {
        is_enabled: settings.native_ports_enabled,
        ports,
        rom_path,
    })
}

/// The asset for this system, with its digest, from the project's own
/// release downloads only.
fn pick_asset<'a>(
    release: &'a Release,
    port: &NativePort,
    suffix: &str,
) -> CommandResult<(&'a Asset, String)> {
    let asset = release
        .assets
        .iter()
        .find(|asset| asset.name.to_ascii_lowercase().ends_with(suffix))
        .ok_or_else(|| CommandError::not_found("port build for this system"))?;
    let expected_prefix = format!("https://github.com/{}/releases/download/", port.repository);
    if !asset.browser_download_url.starts_with(&expected_prefix) {
        return Err(CommandError::new(
            ErrorCode::InvalidInput,
            "the port's download is not from its own releases",
        ));
    }
    if asset.size > MAX_ASSET_BYTES {
        return Err(CommandError::new(
            ErrorCode::InvalidInput,
            "the port's download is too large",
        ));
    }
    let digest = asset
        .digest
        .as_deref()
        .and_then(|digest| digest.strip_prefix(SHA256_PREFIX))
        .filter(|hex| {
            hex.len() == SHA256_HEX_DIGITS
                && hex.chars().all(|character| character.is_ascii_hexdigit())
        })
        .ok_or_else(|| {
            CommandError::new(
                ErrorCode::ChecksumMismatch,
                "the port's release publishes no checksum, so Patina will not install it",
            )
        })?;
    Ok((asset, digest.to_ascii_lowercase()))
}

fn sha256_file(path: &Path) -> std::io::Result<String> {
    let mut file = std::fs::File::open(path)?;
    let mut hasher = Sha256::new();
    let mut buffer = vec![0_u8; 1024 * 1024];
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

/// A tag as a folder name: letters, digits, dots and dashes.
fn version_folder(tag: &str) -> String {
    let cleaned: String = tag
        .chars()
        .map(|character| {
            if character.is_ascii_alphanumeric() || character == '.' || character == '-' {
                character
            } else {
                '_'
            }
        })
        .collect();
    let cleaned = cleaned.trim_matches('.').to_owned();
    if cleaned.is_empty() {
        "release".to_owned()
    } else {
        cleaned
    }
}

fn is_program_file(path: &Path) -> bool {
    let name = path
        .file_name()
        .and_then(|name| name.to_str())
        .unwrap_or_default()
        .to_ascii_lowercase();
    if cfg!(windows) {
        return name.ends_with(".exe");
    }
    if name.ends_with(".appimage") {
        return true;
    }
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        let is_library = name.contains(".so") || name.ends_with(".sh");
        return !is_library
            && std::fs::metadata(path)
                .is_ok_and(|metadata| metadata.permissions().mode() & 0o111 != 0);
    }
    #[allow(unreachable_code)]
    false
}

fn files_in(folder: &Path, depth: usize, found: &mut Vec<PathBuf>) {
    let Ok(entries) = std::fs::read_dir(folder) else {
        return;
    };
    for entry in entries.flatten() {
        let Ok(kind) = entry.file_type() else {
            continue;
        };
        if kind.is_dir() && depth > 0 {
            files_in(&entry.path(), depth - 1, found);
        } else if kind.is_file() {
            found.push(entry.path());
        }
    }
}

/// The port's program: a file named like one of its programs, else its only
/// AppImage, else its largest program file. Blocking.
pub fn find_program(folder: &Path, programs: &[&str]) -> Option<PathBuf> {
    let mut files = Vec::new();
    files_in(folder, PROGRAM_SEARCH_DEPTH, &mut files);
    let candidates: Vec<PathBuf> = files
        .into_iter()
        .filter(|path| is_program_file(path))
        .collect();
    let base_name = |path: &Path| {
        let name = path
            .file_name()
            .and_then(|name| name.to_str())
            .unwrap_or_default()
            .to_ascii_lowercase();
        let name = name.strip_suffix(".exe").unwrap_or(&name).to_owned();
        name.strip_suffix(".appimage").unwrap_or(&name).to_owned()
    };
    for program in programs {
        if let Some(found) = candidates.iter().find(|path| base_name(path) == *program) {
            return Some(found.clone());
        }
    }
    let appimages: Vec<&PathBuf> = candidates
        .iter()
        .filter(|path| {
            path.extension()
                .and_then(|extension| extension.to_str())
                .is_some_and(|extension| extension.eq_ignore_ascii_case("appimage"))
        })
        .collect();
    if let [only] = appimages.as_slice() {
        return Some((*only).clone());
    }
    candidates.into_iter().max_by_key(|path| {
        std::fs::metadata(path)
            .map(|metadata| metadata.len())
            .unwrap_or(0)
    })
}

/// Unpacks or copies the asset into `target`, which must not exist yet.
fn place_asset(asset: &Path, asset_name: &str, target: &Path) -> CommandResult<()> {
    std::fs::create_dir_all(target)?;
    let unreadable = |error: archive::ArchiveError| {
        CommandError::new(ErrorCode::InvalidInput, error.to_string())
    };
    match ArchiveKind::of_download(Path::new(asset_name)) {
        Some(kind) => archive::unpack(kind, asset, target, MAX_UNPACKED_BYTES).map_err(unreadable),
        None => {
            let name = archive::safe_relative_path(asset_name).map_err(unreadable)?;
            let destination = target.join(name);
            std::fs::copy(asset, &destination)?;
            archive::mark_executable(&destination).map_err(unreadable)
        }
    }
}

/// Gives the port the user's ROM, where the port looks for it. Blocking.
fn place_rom(setup: RomSetup, program: &Path, rom: &Path) -> CommandResult<()> {
    let folder = program.parent().ok_or_else(|| {
        CommandError::new(ErrorCode::Internal, "the port's program has no folder")
    })?;
    let destination = match setup {
        RomSetup::AskedByPort => return Ok(()),
        RomSetup::BesideProgram => folder
            .join(rom.file_name().ok_or_else(|| {
                CommandError::new(ErrorCode::InvalidInput, "the ROM has no name")
            })?),
        RomSetup::CopiedTo(relative) => {
            let relative = archive::safe_relative_path(relative)
                .map_err(|error| CommandError::new(ErrorCode::Internal, error.to_string()))?;
            folder.join(relative)
        }
    };
    if let Some(parent) = destination.parent() {
        std::fs::create_dir_all(parent)?;
    }
    std::fs::copy(rom, destination)?;
    Ok(())
}

fn port_root(state: &AppState, port_id: &str) -> PathBuf {
    state.paths.data_dir.join(PORTS_DIR).join(port_id)
}

fn not_enabled() -> CommandError {
    CommandError::new(
        ErrorCode::InvalidInput,
        "turn on native ports in settings first",
    )
}

pub async fn install(state: &AppState, game_id: &str, port_id: &str) -> CommandResult<GamePorts> {
    if !crate::db::load_settings(&state.pool)
        .await?
        .native_ports_enabled
    {
        return Err(not_enabled());
    }
    let found = port(port_id).ok_or_else(|| CommandError::not_found("port"))?;
    if !matching_ports(state, game_id)
        .await?
        .iter()
        .any(|candidate| candidate.id == port_id)
    {
        return Err(CommandError::not_found("port for this game"));
    }
    let suffix =
        asset_suffix(found).ok_or_else(|| CommandError::not_found("port build for this system"))?;
    let rom = rom_path(state, game_id)
        .await?
        .map(PathBuf::from)
        .ok_or_else(|| {
            CommandError::new(
                ErrorCode::NotInstalled,
                "the game's ROM is not in the library",
            )
        })?;

    let release: Release = state
        .http
        .get(format!("{GITHUB_API}/{}/releases/latest", found.repository))
        .header(reqwest::header::ACCEPT, "application/vnd.github+json")
        .send()
        .await?
        .error_for_status()?
        .json()
        .await?;
    let (asset, digest) = pick_asset(&release, found, suffix)?;

    let root = port_root(state, port_id);
    let downloads = state.paths.data_dir.join(PORTS_DIR).join("downloads");
    tokio::fs::create_dir_all(&downloads).await?;
    let asset_name = archive::safe_relative_path(&asset.name)
        .ok()
        .filter(|name| name.components().count() == 1)
        .ok_or_else(|| {
            CommandError::new(ErrorCode::InvalidInput, "the port's file name is not valid")
        })?;
    let download = downloads.join(&asset_name);
    let found_file = crate::http::download_to(
        &state.http,
        &asset.browser_download_url,
        &download,
        MAX_ASSET_BYTES,
        |_, _| {},
    )
    .await?;
    if !found_file {
        return Err(CommandError::not_found("port download"));
    }
    let version = version_folder(&release.tag_name);
    let target = root.join(&version);
    let unpacking = root.join(format!("{version}.unpacking"));
    let (setup, programs, name) = (found.rom_setup, found.programs, asset.name.clone());
    let (check, staged, rom_file) = (download.clone(), unpacking.clone(), rom.clone());
    let program = tokio::task::spawn_blocking(move || -> CommandResult<PathBuf> {
        if sha256_file(&check)? != digest {
            return Err(CommandError::new(
                ErrorCode::ChecksumMismatch,
                "the port's download does not match its checksum",
            ));
        }
        if staged.exists() {
            std::fs::remove_dir_all(&staged)?;
        }
        place_asset(&check, &name, &staged)?;
        let program = find_program(&staged, programs)
            .ok_or_else(|| CommandError::not_found("the port's program"))?;
        archive::mark_executable(&program)
            .map_err(|error| CommandError::new(ErrorCode::Internal, error.to_string()))?;
        place_rom(setup, &program, &rom_file)?;
        Ok(program)
    })
    .await;
    let _ = tokio::fs::remove_file(&download).await;
    let program = match program? {
        Ok(program) => program,
        Err(error) => {
            let _ = tokio::fs::remove_dir_all(&unpacking).await;
            return Err(error);
        }
    };
    let relative = program
        .strip_prefix(&unpacking)
        .map_err(|_| CommandError::new(ErrorCode::Internal, "the port's program moved"))?
        .to_path_buf();
    if tokio::fs::try_exists(&target).await? {
        tokio::fs::remove_dir_all(&target).await?;
    }
    tokio::fs::rename(&unpacking, &target).await?;
    let program = target.join(relative);
    register(state, game_id, found, &release.tag_name, &target, &program).await?;
    remove_other_versions(&root, &version).await;
    for_game(state, game_id).await
}

async fn remove_other_versions(root: &Path, kept: &str) {
    let Ok(mut entries) = tokio::fs::read_dir(root).await else {
        return;
    };
    while let Ok(Some(entry)) = entries.next_entry().await {
        if entry.file_name().to_string_lossy() == kept {
            continue;
        }
        if let Err(error) = tokio::fs::remove_dir_all(entry.path()).await {
            tracing::warn!(%error, "an older port version stayed");
        }
    }
}

/// The port becomes a copy of the game, chosen for Play.
async fn register(
    state: &AppState,
    game_id: &str,
    found: &NativePort,
    version: &str,
    folder: &Path,
    program: &Path,
) -> CommandResult<()> {
    let external_id = format!("{SOURCE_PREFIX}{}", found.id);
    let folder_text = folder.to_string_lossy().into_owned();
    let program_text = program.to_string_lossy().into_owned();
    let working_directory = program
        .parent()
        .map(|parent| parent.to_string_lossy().into_owned());
    let now = now_seconds();
    let mut transaction = state.pool.begin().await?;
    let source_id = sqlx::query_scalar!(
        r#"INSERT INTO game_sources (game_id, store, external_id, is_installed, install_path, launch_kind,
               launch_target, launch_arguments, launch_working_directory, version, seen_at)
           VALUES (?, 'manual', ?, 1, ?, 'executable', ?, '[]', ?, ?, ?)
           ON CONFLICT (store, external_id) DO UPDATE SET game_id = excluded.game_id,
               is_installed = 1, install_path = excluded.install_path,
               launch_target = excluded.launch_target,
               launch_working_directory = excluded.launch_working_directory,
               version = excluded.version, seen_at = excluded.seen_at
           RETURNING id AS "id!""#,
        game_id,
        external_id,
        folder_text,
        program_text,
        working_directory,
        version,
        now
    )
    .fetch_one(&mut *transaction)
    .await?;
    sqlx::query!(
        "INSERT INTO native_ports (port_id, game_id, version, install_dir, program_path, installed_at)
         VALUES (?, ?, ?, ?, ?, ?)
         ON CONFLICT (port_id, game_id) DO UPDATE SET version = excluded.version,
             install_dir = excluded.install_dir, program_path = excluded.program_path,
             installed_at = excluded.installed_at",
        found.id,
        game_id,
        version,
        folder_text,
        program_text,
        now
    )
    .execute(&mut *transaction)
    .await?;
    transaction.commit().await?;
    let mut options = crate::library::load_launch_options(&state.pool, game_id).await?;
    options.preferred_source_id = Some(source_id);
    crate::library::save_launch_options(&state.pool, game_id, &options).await
}

pub async fn uninstall(state: &AppState, game_id: &str, port_id: &str) -> CommandResult<GamePorts> {
    let found = port(port_id).ok_or_else(|| CommandError::not_found("port"))?;
    let external_id = format!("{SOURCE_PREFIX}{}", found.id);
    let source_id = sqlx::query_scalar!(
        "SELECT id FROM game_sources WHERE store = 'manual' AND external_id = ? AND game_id = ?",
        external_id,
        game_id
    )
    .fetch_optional(&state.pool)
    .await?;
    let mut transaction = state.pool.begin().await?;
    if let Some(source_id) = source_id {
        sqlx::query!("DELETE FROM game_sources WHERE id = ?", source_id)
            .execute(&mut *transaction)
            .await?;
        sqlx::query!(
            "UPDATE launch_options SET preferred_source_id = NULL
             WHERE game_id = ? AND preferred_source_id = ?",
            game_id,
            source_id
        )
        .execute(&mut *transaction)
        .await?;
    }
    sqlx::query!(
        "DELETE FROM native_ports WHERE port_id = ? AND game_id = ?",
        port_id,
        game_id
    )
    .execute(&mut *transaction)
    .await?;
    transaction.commit().await?;
    // The folder holds only what Patina unpacked and the copied ROM.
    let root = port_root(state, port_id);
    match tokio::fs::remove_dir_all(&root).await {
        Err(error) if error.kind() != std::io::ErrorKind::NotFound => return Err(error.into()),
        _ => {}
    }
    for_game(state, game_id).await
}

#[cfg(test)]
mod tests {
    use super::*;

    fn release(url: &str, digest: Option<&str>) -> Release {
        Release {
            tag_name: "9.3.3".to_owned(),
            assets: vec![Asset {
                name: "SoH-Dewey-Delta-Win64.zip".to_owned(),
                size: 1024,
                browser_download_url: url.to_owned(),
                digest: digest.map(str::to_owned),
            }],
        }
    }

    #[test]
    fn assets_need_the_projects_own_url_and_a_digest() {
        let soh = port("ship-of-harkinian").unwrap();
        let digest = format!("sha256:{}", "A".repeat(64));
        let own = "https://github.com/HarbourMasters/Shipwright/releases/download/9.3.3/SoH-Dewey-Delta-Win64.zip";
        let (_, hex) = pick_asset(&release(own, Some(&digest)), soh, "-win64.zip").unwrap();
        assert_eq!(hex, "a".repeat(64));
        let elsewhere = "https://github.com/someone/fork/releases/download/x/SoH-Win64.zip";
        assert!(pick_asset(&release(elsewhere, Some(&digest)), soh, "-win64.zip").is_err());
        assert!(pick_asset(&release(own, None), soh, "-win64.zip").is_err());
        assert!(pick_asset(&release(own, Some(&digest)), soh, ".appimage").is_err());
    }

    #[test]
    fn programs_are_found_by_name_then_by_size() {
        let folder = tempfile::tempdir().unwrap();
        let nested = folder.path().join("build");
        std::fs::create_dir_all(&nested).unwrap();
        let program_name = if cfg!(windows) {
            "pd.x86_64.exe"
        } else {
            "pd.x86_64"
        };
        let helper_name = if cfg!(windows) {
            "helper.exe"
        } else {
            "helper"
        };
        let program = nested.join(program_name);
        let helper = nested.join(helper_name);
        std::fs::write(&program, b"small").unwrap();
        std::fs::write(&helper, vec![0_u8; 4096]).unwrap();
        for path in [&program, &helper] {
            archive::mark_executable(path).unwrap();
        }
        assert_eq!(find_program(folder.path(), &["pd.x86_64"]), Some(program));
        assert_eq!(find_program(folder.path(), &["missing"]), Some(helper));
    }

    #[test]
    fn roms_go_where_the_port_reads_them() {
        let folder = tempfile::tempdir().unwrap();
        let rom = folder.path().join("Perfect Dark (USA).z64");
        std::fs::write(&rom, b"rom").unwrap();
        let program = folder.path().join("port").join("pd.x86_64");
        std::fs::create_dir_all(program.parent().unwrap()).unwrap();
        place_rom(RomSetup::CopiedTo("data/pd.ntsc-final.z64"), &program, &rom).unwrap();
        assert!(folder.path().join("port/data/pd.ntsc-final.z64").is_file());
        place_rom(RomSetup::BesideProgram, &program, &rom).unwrap();
        assert!(folder.path().join("port/Perfect Dark (USA).z64").is_file());
        assert_eq!(version_folder("../9.3.3 beta"), "_9.3.3_beta");
    }
}
