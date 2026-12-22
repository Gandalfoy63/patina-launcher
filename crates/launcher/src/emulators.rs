//! Emulators in the launcher: status per platform, installs from official
//! releases with progress, system file imports, and the program to run.

use std::path::PathBuf;

use patina_core::platform::Platform;
use patina_emulators::install::{self, Downloaded, InstallRecord};
use patina_emulators::launch::{Installation, find_system_program};
use patina_emulators::registry::{self, EmulatorInfo, SystemFileKind};
use patina_emulators::release::{Release, select_asset};
use patina_emulators::{Os, pcsx2, system_files};
use serde::Serialize;
use tauri::{AppHandle, Emitter, Manager};
use ts_rs::TS;

use crate::db::now_seconds;
use crate::error::{CommandError, CommandResult, ErrorCode};
use crate::settings::Settings;
use crate::state::{AppPaths, AppState};
use crate::tasks::{TaskKind, TaskReporter};

pub const INSTALL_PROGRESS_EVENT: &str = "emulator-install-progress";
/// Emulator builds are under 200 MB; this stops a runaway download.
const MAX_EMULATOR_BYTES: u64 = 1024 * 1024 * 1024;
/// Platforms whose emulators Patina installs in this version.
pub const SUPPORTED_PLATFORMS: &[Platform] = &[Platform::Switch, Platform::Ps2];

#[derive(Debug, Clone, Serialize, TS)]
#[ts(export)]
pub struct SystemFileStatus {
    pub kind: SystemFileKind,
    pub is_present: bool,
}

#[derive(Debug, Clone, Serialize, TS)]
#[ts(export)]
pub struct EmulatorStatus {
    pub id: String,
    pub name: String,
    pub homepage: String,
    pub license: String,
    /// False when there is no official download (Citron).
    pub is_installable: bool,
    /// Version installed by Patina.
    pub installed_version: Option<String>,
    /// A copy the user installed themselves, found on the PATH.
    pub system_program: Option<String>,
    /// Only for copies Patina manages; a system copy keeps its own files.
    pub system_files: Vec<SystemFileStatus>,
}

impl EmulatorStatus {
    fn is_usable(&self) -> bool {
        self.installed_version.is_some() || self.system_program.is_some()
    }
}

#[derive(Debug, Clone, Serialize, TS)]
#[ts(export)]
pub struct PlatformEmulators {
    pub platform: Platform,
    /// The emulator games of this platform start with.
    pub selected_id: String,
    pub emulators: Vec<EmulatorStatus>,
}

#[derive(Debug, Clone, Serialize, TS)]
#[ts(export)]
pub struct InstallProgress {
    pub emulator_id: String,
    #[ts(type = "number")]
    pub received: u64,
    #[ts(type = "number | null")]
    pub total: Option<u64>,
}

pub fn emulator_root(paths: &AppPaths, emulator: &EmulatorInfo) -> PathBuf {
    paths.data_dir.join("emulators").join(emulator.id)
}

fn data_dir(paths: &AppPaths, emulator: &EmulatorInfo, record: Option<&InstallRecord>) -> PathBuf {
    install::data_dir(
        emulator,
        Os::current(),
        &emulator_root(paths, emulator),
        record,
    )
}

pub fn status(paths: &AppPaths, emulator: &'static EmulatorInfo) -> EmulatorStatus {
    let root = emulator_root(paths, emulator);
    let record = install::read_record(&root);
    let data = data_dir(paths, emulator, record.as_ref());
    EmulatorStatus {
        id: emulator.id.to_owned(),
        name: emulator.name.to_owned(),
        homepage: emulator.homepage.to_owned(),
        license: emulator.license.to_owned(),
        is_installable: emulator.is_installable(),
        installed_version: record.as_ref().map(|record| record.version.clone()),
        system_program: find_system_program(emulator).map(|path| path.display().to_string()),
        system_files: emulator
            .system_files
            .iter()
            .map(|kind| SystemFileStatus {
                kind: *kind,
                is_present: system_files::is_present(emulator, *kind, &data),
            })
            .collect(),
    }
}

/// The emulator for `platform`: the user's choice, else the first one that
/// is installed, else the platform's default.
pub fn selected_for(
    settings: &Settings,
    paths: &AppPaths,
    platform: Platform,
) -> Option<&'static EmulatorInfo> {
    let candidates = registry::for_platform(platform);
    if let Some(chosen) = settings
        .emulators
        .get(&platform)
        .and_then(|id| registry::find(id))
    {
        return Some(chosen);
    }
    candidates
        .iter()
        .copied()
        .find(|emulator| status(paths, emulator).is_usable())
        .or_else(|| candidates.first().copied())
}

pub fn list(settings: &Settings, paths: &AppPaths) -> Vec<PlatformEmulators> {
    SUPPORTED_PLATFORMS
        .iter()
        .filter_map(|platform| {
            let selected = selected_for(settings, paths, *platform)?;
            Some(PlatformEmulators {
                platform: *platform,
                selected_id: selected.id.to_owned(),
                emulators: registry::for_platform(*platform)
                    .into_iter()
                    .map(|emulator| status(paths, emulator))
                    .collect(),
            })
        })
        .collect()
}

pub fn find(id: &str) -> CommandResult<&'static EmulatorInfo> {
    registry::find(id).ok_or_else(|| CommandError::not_found("emulator"))
}

fn is_steam_deck() -> bool {
    std::fs::read_to_string("/etc/os-release")
        .is_ok_and(|text| text.lines().any(|line| line.trim() == "ID=steamos"))
}

/// Downloads the latest stable release and installs it, replacing an older one.
pub async fn install_latest(
    app: &AppHandle,
    emulator: &'static EmulatorInfo,
) -> CommandResult<EmulatorStatus> {
    let reporter = TaskReporter::start(app, TaskKind::Emulator, emulator.id, emulator.name);
    reporter.finish(install_release(app, emulator, &reporter).await)
}

async fn install_release(
    app: &AppHandle,
    emulator: &'static EmulatorInfo,
    reporter: &TaskReporter,
) -> CommandResult<EmulatorStatus> {
    let state = app.state::<AppState>();
    let source = emulator
        .source
        .ok_or_else(|| CommandError::new(ErrorCode::EmulatorMissing, "no official download"))?;
    let release: Release = match (source.pinned_release(), source.latest_release_url()) {
        (Some(release), _) => release,
        (None, Some(url)) => {
            state
                .http
                .get(url)
                .header(reqwest::header::ACCEPT, "application/json")
                .send()
                .await?
                .error_for_status()?
                .json()
                .await?
        }
        (None, None) => {
            return Err(CommandError::new(
                ErrorCode::EmulatorMissing,
                "no official download",
            ));
        }
    };
    let (package, asset) = select_asset(emulator, &release, Os::current(), is_steam_deck())
        .ok_or_else(|| {
            CommandError::from(patina_emulators::EmulatorError::NoPackage(
                emulator.name.to_owned(),
            ))
        })?;

    let root = emulator_root(&state.paths, emulator);
    let download_path = root.join("download.partial-file");
    let emulator_id = emulator.id.to_owned();
    let is_found = crate::http::download_to(
        &state.http,
        &asset.browser_download_url,
        &download_path,
        MAX_EMULATOR_BYTES,
        |received, total| {
            reporter.downloading(received, total);
            let _ = app.emit(
                INSTALL_PROGRESS_EVENT,
                InstallProgress {
                    emulator_id: emulator_id.clone(),
                    received,
                    total,
                },
            );
        },
    )
    .await?;
    if !is_found {
        return Err(CommandError::new(
            ErrorCode::Network,
            "the release file is missing",
        ));
    }

    let asset_name = asset.name.clone();
    let version = release.version().to_owned();
    let size = asset.size;
    let sha256 = asset.sha256();
    let paths = state.paths.clone();
    reporter.installing();
    let result = tokio::task::spawn_blocking(move || {
        let downloaded = Downloaded {
            path: &download_path,
            asset_name: &asset_name,
            version: &version,
            size,
            sha256: sha256.as_deref(),
        };
        let result = install::finish_install(
            emulator,
            package,
            Os::current(),
            &downloaded,
            &root,
            now_seconds(),
        );
        let _ = std::fs::remove_file(&download_path);
        let record = result?;
        prepare(&paths, emulator, &record)?;
        Ok::<_, CommandError>(())
    })
    .await?;
    result?;
    tracing::info!(emulator = emulator.id, "installed an emulator");
    Ok(status(&state.paths, emulator))
}

/// Settings Patina manages after an install or an import.
fn prepare(paths: &AppPaths, emulator: &EmulatorInfo, record: &InstallRecord) -> CommandResult<()> {
    let data = data_dir(paths, emulator, Some(record));
    std::fs::create_dir_all(&data)?;
    if emulator.data_layout == patina_emulators::registry::DataLayout::RetroArchConfig {
        patina_emulators::retroarch::write_patina_config(&data)?;
    }
    if emulator.id == "pcsx2" {
        let bios = system_files::find_ps2_bios(&system_files::location(
            emulator,
            SystemFileKind::Ps2Bios,
            &data,
        ));
        pcsx2::configure(&data, bios.as_deref())?;
    }
    Ok(())
}

/// Biggest core zip Patina accepts; the largest are a few tens of megabytes.
const MAX_CORE_BYTES: u64 = 256 * 1024 * 1024;

/// RetroArch's core for `platform`, downloaded from the buildbot when this
/// computer does not have it yet. Patina's folders are written on the way.
pub async fn ensure_core(
    state: &AppState,
    emulator: &'static EmulatorInfo,
    platform: patina_core::platform::Platform,
) -> CommandResult<PathBuf> {
    use patina_emulators::retroarch;
    let core = emulator.core_for(platform).ok_or_else(|| {
        CommandError::new(ErrorCode::EmulatorMissing, "no core for this platform")
    })?;
    let root = emulator_root(&state.paths, emulator);
    let record = install::read_record(&root);
    let data = data_dir(&state.paths, emulator, record.as_ref());
    let os = Os::current();
    let path = retroarch::core_path(&data, core.name, os);
    let data_for_config = data.clone();
    tokio::task::spawn_blocking(move || retroarch::write_patina_config(&data_for_config)).await??;
    if path.is_file() {
        return Ok(path);
    }
    let index = crate::http::get_text(&state.http, &retroarch::index_url(os))
        .await?
        .ok_or_else(|| CommandError::new(ErrorCode::Network, "the core list is missing"))?;
    let zip_name = format!("{}.zip", retroarch::core_file_name(core.name, os));
    let expected_crc = *retroarch::parse_index(&index)
        .get(&zip_name)
        .ok_or_else(|| CommandError::new(ErrorCode::EmulatorMissing, "the core is not offered"))?;
    let download = data.join(format!("{zip_name}.partial-file"));
    let is_found = crate::http::download_to(
        &state.http,
        &retroarch::core_url(core.name, os),
        &download,
        MAX_CORE_BYTES,
        |_, _| {},
    )
    .await?;
    if !is_found {
        return Err(CommandError::new(
            ErrorCode::Network,
            "the core file is missing",
        ));
    }
    let core_name = core.name;
    let installed = tokio::task::spawn_blocking(move || {
        let result = retroarch::install_core(&download, core_name, os, expected_crc, &data);
        let _ = std::fs::remove_file(&download);
        result
    })
    .await??;
    tracing::info!(core = core.name, "installed a RetroArch core");
    Ok(installed)
}

pub async fn uninstall(
    paths: &AppPaths,
    emulator: &'static EmulatorInfo,
) -> CommandResult<EmulatorStatus> {
    let root = emulator_root(paths, emulator);
    tokio::task::spawn_blocking(move || install::uninstall(&root)).await??;
    Ok(status(paths, emulator))
}

pub async fn import_system_file(
    paths: &AppPaths,
    emulator: &'static EmulatorInfo,
    kind: SystemFileKind,
    source: PathBuf,
) -> CommandResult<EmulatorStatus> {
    if !emulator.system_files.contains(&kind) {
        return Err(CommandError::new(
            ErrorCode::InvalidInput,
            "this emulator does not use that file",
        ));
    }
    let root = emulator_root(paths, emulator);
    let record = install::read_record(&root);
    let data = data_dir(paths, emulator, record.as_ref());
    let paths_for_task = paths.clone();
    tokio::task::spawn_blocking(move || {
        system_files::import(emulator, kind, &data, &source)?;
        if let Some(record) = record {
            prepare(&paths_for_task, emulator, &record)?;
        }
        Ok::<_, CommandError>(())
    })
    .await??;
    Ok(status(paths, emulator))
}

/// What to run for `emulator`: Patina's copy first, else the user's own.
pub fn installation(paths: &AppPaths, emulator: &EmulatorInfo) -> Option<Installation> {
    let root = emulator_root(paths, emulator);
    if let Some(record) = install::read_record(&root) {
        let program = record.executable_path(&root);
        if program.is_file() {
            let data_dir = data_dir(paths, emulator, Some(&record));
            return Some(Installation::Managed {
                root,
                program,
                data_dir,
            });
        }
    }
    find_system_program(emulator).map(|program| Installation::System { program })
}

/// System files missing for a Patina-managed copy. A system copy is trusted
/// to have its own.
pub fn missing_system_files(
    installation: &Installation,
    emulator: &EmulatorInfo,
) -> Vec<SystemFileKind> {
    let Installation::Managed { data_dir, .. } = installation else {
        return Vec::new();
    };
    emulator
        .system_files
        .iter()
        .copied()
        .filter(|kind| !system_files::is_present(emulator, *kind, data_dir))
        .collect()
}
