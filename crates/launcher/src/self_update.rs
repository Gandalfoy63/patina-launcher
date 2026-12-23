//! Updating Patina itself, on a stable or a beta channel. Release builds
//! carry the address of the update manifests (`PATINA_UPDATE_BASE`) and the
//! updater's public key (injected into the Tauri config by the release
//! workflow); other builds offer no updates. Every package is checked
//! against the key before it is installed.
//!
//! The updater plugin finds, downloads and checks. On Linux Patina swaps its
//! AppImage itself (`app_image_swap`) and watches over the new version
//! (`update_guard`, `update_supervisor`); on Windows the installer replaces
//! the program, and the installer of the version before is kept.

use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex, OnceLock};
use std::time::{Duration, Instant};

use serde::Serialize;
use tauri::utils::config::BundleType;
use tauri::{AppHandle, Emitter, Manager};
use tauri_plugin_updater::UpdaterExt;
use tokio::sync::Notify;
use ts_rs::TS;

use crate::error::{CommandError, CommandResult, ErrorCode};
use crate::restart_gate::Closed;
use crate::settings::UpdateChannel;
use crate::state::AppState;
use crate::update_guard::{self, Phase, UpdateRecord};

/// `https://github.com/<owner>/<repo>/releases/download`, set by the release build.
const UPDATE_BASE: Option<&str> = option_env!("PATINA_UPDATE_BASE");
/// Debug builds only: the address of a manifest server on this PC.
#[cfg(debug_assertions)]
const TEST_BASE_VARIABLE: &str = "PATINA_TEST_UPDATE_BASE";

pub const APP_UPDATE_EVENT: &str = "app-update";

const CHECK_TIMEOUT: Duration = Duration::from_secs(30);
const CONNECT_TIMEOUT: Duration = Duration::from_secs(10);
/// A download may take long, but not stand still.
const STALL_TIMEOUT: Duration = Duration::from_secs(30);
const CHECK_INTERVAL: Duration = Duration::from_secs(24 * 60 * 60);
const RETRY_INTERVAL: Duration = Duration::from_secs(60 * 60);
/// Lets startup settle: nothing is asked in the first minute.
const FIRST_CHECK_DELAY: Duration = Duration::from_secs(60);
/// How often Patina looks at its own file and for the moment to ask.
const LOOK_INTERVAL: Duration = Duration::from_secs(60);
/// Another program may be replacing Patina's file at this moment.
#[cfg(target_os = "linux")]
const SECOND_LOOK_DELAY: Duration = Duration::from_secs(5);
/// "Later" means the next start, or this long.
const POSTPONED_FOR: Duration = Duration::from_secs(24 * 60 * 60);
const PROGRESS_INTERVAL: Duration = Duration::from_millis(100);
/// What must be written before a game's saves and playtime are safe.
const AFTER_GAME_DELAY: Duration = Duration::from_secs(5);
const GAME_LOOK_INTERVAL: Duration = Duration::from_secs(10);
/// How long downloads and save backups get to come to a stop.
const SETTLE_LIMIT: Duration = Duration::from_secs(120);
/// Long enough to read that Patina comes back by itself.
const RESTART_NOTICE: Duration = Duration::from_millis(1500);
/// Room for the database copy and the state, beyond the database's own size.
const SPARE_DATA_BYTES: u64 = 16 * 1024 * 1024;

/// Why an update did not happen. The version that runs is untouched in each
/// case.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, TS)]
#[serde(rename_all = "snake_case")]
#[ts(export)]
pub enum UpdateFailure {
    /// The update server could not be reached, or stopped answering.
    Offline,
    /// The package does not match Patina's signature.
    Damaged,
    DiskFull,
    /// The folder holding Patina cannot be changed.
    ReadOnly,
    GameRunning,
    /// The new version does not run on this PC.
    CannotStart,
    /// Another Patina is open.
    AnotherPatina,
    /// A game is still being installed, or saves backed up.
    Busy,
    /// This version failed before, and the one before it could not be put back.
    CannotGoBack,
    Unexpected,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, TS)]
#[serde(tag = "kind", rename_all = "snake_case")]
#[ts(export)]
pub enum AppUpdateState {
    Idle,
    Available {
        version: String,
        current_version: String,
        notes: Option<String>,
        /// This version was tried here and did not start.
        has_failed: bool,
    },
    /// Starts by itself when the game closes.
    WaitingForGame {
        version: Option<String>,
    },
    Downloading {
        version: String,
        #[ts(type = "number")]
        received: u64,
        #[ts(type = "number | null")]
        total: Option<u64>,
    },
    /// The new version is written and tried before it replaces this one.
    Checking {
        version: String,
    },
    Installing {
        version: String,
    },
    Restarting {
        version: String,
    },
    Failed {
        version: Option<String>,
        reason: UpdateFailure,
        /// What must be free on the disk, for `disk_full`.
        #[ts(type = "number | null")]
        needed_bytes: Option<u64>,
        /// Patina's own file is still gone or broken.
        is_repair: bool,
    },
    /// The last update did not start, and this version came back.
    RolledBack {
        failed_version: String,
        current_version: String,
    },
    /// Patina's own file is gone or broken. It runs until it is closed.
    InstallMissing {
        is_damaged: bool,
    },
    Repaired,
}

impl AppUpdateState {
    /// An install runs or waits to run.
    fn is_busy(&self) -> bool {
        matches!(
            self,
            Self::WaitingForGame { .. }
                | Self::Downloading { .. }
                | Self::Checking { .. }
                | Self::Installing { .. }
                | Self::Restarting { .. }
        )
    }

    /// A check may replace this state with what it found.
    fn is_open_to_checks(&self) -> bool {
        matches!(
            self,
            Self::Idle | Self::Available { .. } | Self::Failed { .. } | Self::Repaired
        )
    }
}

/// Everything the update prompt and the settings page show.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, TS)]
#[ts(export)]
pub struct AppUpdateStatus {
    /// Counts the changes. Answers and events can arrive out of order: the
    /// highest one is what holds.
    #[ts(type = "number")]
    pub revision: u64,
    pub state: AppUpdateState,
    /// The prompt is open.
    pub is_prompted: bool,
    /// Where to get Patina by hand.
    pub download_page: Option<String>,
}

pub struct UpdateControl {
    status: Mutex<AppUpdateStatus>,
    /// Held by the one install that runs.
    busy: Arc<tokio::sync::Mutex<()>>,
    /// The person said "Later" until then.
    postponed_until: Mutex<Option<Instant>>,
    game_ended: Notify,
    cancelled: Notify,
}

impl Default for UpdateControl {
    fn default() -> Self {
        Self {
            status: Mutex::new(AppUpdateStatus {
                revision: 0,
                state: AppUpdateState::Idle,
                is_prompted: false,
                download_page: UPDATE_BASE.map(download_page),
            }),
            busy: Arc::default(),
            postponed_until: Mutex::default(),
            game_ended: Notify::new(),
            cancelled: Notify::new(),
        }
    }
}

impl UpdateControl {
    pub fn status(&self) -> AppUpdateStatus {
        self.status
            .lock()
            .expect("update lock is never poisoned")
            .clone()
    }

    /// A game closed: an update may wait for that.
    pub fn game_ended(&self) {
        self.game_ended.notify_one();
    }

    fn postpone(&self) {
        *self
            .postponed_until
            .lock()
            .expect("update lock is never poisoned") = Some(Instant::now() + POSTPONED_FOR);
    }

    fn is_postponed(&self) -> bool {
        self.postponed_until
            .lock()
            .expect("update lock is never poisoned")
            .is_some_and(|until| Instant::now() < until)
    }

    /// Something else needs an answer now.
    #[cfg(target_os = "linux")]
    fn forget_postponed(&self) {
        *self
            .postponed_until
            .lock()
            .expect("update lock is never poisoned") = None;
    }
}

/// Changes the status and tells the UI.
fn change(app: &AppHandle, edit: impl FnOnce(&mut AppUpdateStatus)) -> AppUpdateStatus {
    let control = &app.state::<AppState>().app_update;
    let status = {
        let mut status = control
            .status
            .lock()
            .expect("update lock is never poisoned");
        edit(&mut status);
        status.revision += 1;
        status.clone()
    };
    if let Err(error) = app.emit(APP_UPDATE_EVENT, &status) {
        tracing::warn!(%error, "could not show the state of the update");
    }
    status
}

fn set_state(app: &AppHandle, state: AppUpdateState) {
    change(app, |status| status.state = state);
}

fn update_base() -> Option<String> {
    #[cfg(debug_assertions)]
    if let Ok(base) = std::env::var(TEST_BASE_VARIABLE)
        && base.starts_with("http://127.0.0.1:")
    {
        return Some(base);
    }
    UPDATE_BASE
        .filter(|base| base.starts_with("https://"))
        .map(str::to_owned)
}

/// Whether this Patina can replace itself.
pub fn is_available() -> bool {
    static IS_AVAILABLE: OnceLock<bool> = OnceLock::new();
    // Once: the file may go away while Patina runs, and is then repaired.
    *IS_AVAILABLE.get_or_init(|| update_base().is_some() && can_replace_itself())
}

/// Only an AppImage replaces itself, and only its own file.
#[cfg(target_os = "linux")]
fn can_replace_itself() -> bool {
    let folder = std::env::var_os("APPDIR").map(PathBuf::from);
    let appimage = crate::relaunch::app_image();
    let is_built_as_appimage = tauri::utils::platform::bundle_type() == Some(BundleType::AppImage);
    std::env::current_exe().is_ok_and(|executable| {
        crate::app_image_swap::is_own(
            &executable,
            folder.as_deref(),
            appimage.as_deref(),
            is_built_as_appimage,
        )
    }) && appimage.is_some_and(|file| crate::app_image_swap::check_file(&file).is_ok())
}

#[cfg(not(target_os = "linux"))]
fn can_replace_itself() -> bool {
    true
}

/// Installed by a package manager, which also updates it.
pub fn is_package_managed() -> bool {
    matches!(
        tauri::utils::platform::bundle_type(),
        Some(BundleType::Deb | BundleType::Rpm | BundleType::Pacman)
    )
}

/// The plugin, only in builds that can update.
pub fn plugin<R: tauri::Runtime>()
-> Option<tauri::plugin::TauriPlugin<R, tauri_plugin_updater::Config>> {
    is_available().then(|| tauri_plugin_updater::Builder::new().build())
}

/// Each channel's manifest sits in a release of its own that the publish
/// workflow keeps current.
fn manifest_url(base: &str, channel: UpdateChannel) -> String {
    let tag = match channel {
        UpdateChannel::Stable => "updater-stable",
        UpdateChannel::Beta => "updater-beta",
    };
    format!("{}/{tag}/latest.json", base.trim_end_matches('/'))
}

/// The manifest of one release, which stays as it was published.
fn release_manifest_url(base: &str, version: &str) -> String {
    format!("{}/v{version}/latest.json", base.trim_end_matches('/'))
}

/// The releases page, from the address of its downloads.
fn download_page(base: &str) -> String {
    let releases = base.trim_end_matches('/').trim_end_matches("/download");
    format!("{releases}/latest")
}

/// Why an install stopped.
#[derive(Debug, PartialEq, Eq)]
enum Stop {
    Cancelled,
    Failed {
        reason: UpdateFailure,
        needed_bytes: Option<u64>,
    },
    /// The file to replace is gone or broken: repairing it is another matter.
    #[cfg(target_os = "linux")]
    InstallMissing {
        is_damaged: bool,
    },
    /// The file to repair is back.
    #[cfg(target_os = "linux")]
    NothingToRepair,
}

impl From<UpdateFailure> for Stop {
    fn from(reason: UpdateFailure) -> Self {
        Self::Failed {
            reason,
            needed_bytes: None,
        }
    }
}

fn io_failure(error: &std::io::Error) -> UpdateFailure {
    use std::io::ErrorKind;
    match error.kind() {
        ErrorKind::StorageFull | ErrorKind::QuotaExceeded | ErrorKind::FileTooLarge => {
            UpdateFailure::DiskFull
        }
        ErrorKind::PermissionDenied | ErrorKind::ReadOnlyFilesystem => UpdateFailure::ReadOnly,
        _ => UpdateFailure::Unexpected,
    }
}

fn plugin_failure(error: &tauri_plugin_updater::Error) -> UpdateFailure {
    use tauri_plugin_updater::Error;
    match error {
        Error::Reqwest(_) | Error::Network(_) | Error::ReleaseNotFound => UpdateFailure::Offline,
        Error::Minisign(_)
        | Error::Base64(_)
        | Error::SignatureUtf8(_)
        | Error::SignedVersionMismatch { .. }
        | Error::MissingSignedVersion
        | Error::InvalidUpdaterFormat => UpdateFailure::Damaged,
        Error::Io(error) => io_failure(error),
        _ => UpdateFailure::Unexpected,
    }
}

impl From<tauri_plugin_updater::Error> for Stop {
    fn from(error: tauri_plugin_updater::Error) -> Self {
        tracing::error!(%error, "the update stopped");
        plugin_failure(&error).into()
    }
}

impl From<std::io::Error> for Stop {
    fn from(error: std::io::Error) -> Self {
        tracing::error!(%error, "the update stopped");
        io_failure(&error).into()
    }
}

impl From<CommandError> for Stop {
    fn from(error: CommandError) -> Self {
        tracing::error!(%error, "the update stopped");
        match error.code {
            ErrorCode::Network => UpdateFailure::Offline,
            _ => UpdateFailure::Unexpected,
        }
        .into()
    }
}

impl From<tokio::task::JoinError> for Stop {
    fn from(error: tokio::task::JoinError) -> Self {
        tracing::error!(%error, "the update stopped");
        UpdateFailure::Unexpected.into()
    }
}

fn check_error(error: &tauri_plugin_updater::Error) -> CommandError {
    let code = match plugin_failure(error) {
        UpdateFailure::Offline => ErrorCode::Network,
        _ => ErrorCode::Internal,
    };
    tracing::warn!(%error, "could not look for a Patina update");
    CommandError::new(code, error.to_string())
}

/// The newest version on the chosen channel. A repair takes the version that
/// runs, and only that: it is known to work here, while a newer one could
/// fail with nothing left to go back to.
async fn find(
    app: &AppHandle,
    is_repair: bool,
) -> CommandResult<Option<tauri_plugin_updater::Update>> {
    let Some(base) = update_base().filter(|_| is_available()) else {
        return Ok(None);
    };
    let manifest = if is_repair {
        release_manifest_url(&base, update_guard::VERSION)
    } else {
        let settings = crate::db::load_settings(&app.state::<AppState>().pool).await?;
        manifest_url(&base, settings.update_channel)
    };
    let url = reqwest::Url::parse(&manifest)
        .map_err(|error| CommandError::new(ErrorCode::Internal, error.to_string()))?;
    let mut builder = app
        .updater_builder()
        .endpoints(vec![url])
        .map_err(|error| check_error(&error))?
        .configure_client(|client| {
            client
                .connect_timeout(CONNECT_TIMEOUT)
                .read_timeout(STALL_TIMEOUT)
        })
        .timeout(CHECK_TIMEOUT);
    if is_repair {
        builder = builder.version_comparator(|current, release| release.version == current);
    }
    #[cfg(windows)]
    {
        let closing_app = app.clone();
        builder = builder.on_before_exit(move || closing_app.cleanup_before_exit());
    }
    let updater = builder.build().map_err(|error| check_error(&error))?;
    updater.check().await.map_err(|error| check_error(&error))
}

async fn has_failed_here(version: &str) -> bool {
    let version = version.to_owned();
    let read = tokio::task::spawn_blocking(move || {
        update_guard::folder()
            .is_ok_and(|folder| update_guard::read(&folder).rejected.contains(&version))
    });
    read.await.unwrap_or_else(|error| {
        tracing::warn!(%error, "could not read which versions failed");
        false
    })
}

/// Looks for a newer Patina, unless an update is already under way.
pub async fn check(app: &AppHandle) -> CommandResult<AppUpdateStatus> {
    let control = &app.state::<AppState>().app_update;
    if !control.status().state.is_open_to_checks() {
        return Ok(control.status());
    }
    let state = match find(app, false).await? {
        Some(update) => AppUpdateState::Available {
            has_failed: has_failed_here(&update.version).await,
            version: update.version,
            current_version: update.current_version,
            notes: update.body.filter(|notes| !notes.trim().is_empty()),
        },
        None => AppUpdateState::Idle,
    };
    Ok(change(app, |status| {
        // An install may have started meanwhile.
        if !status.state.is_open_to_checks() {
            return;
        }
        // The prompt was about something that is over.
        if state == AppUpdateState::Idle {
            status.is_prompted = false;
        }
        status.state = state;
    }))
}

/// Starts the update in the background; the status tells how it goes. Asking
/// twice starts it once.
pub fn start_install(app: &AppHandle, waits_for_game: bool) -> AppUpdateStatus {
    start(app, waits_for_game, false)
}

/// Downloads Patina again and puts it back where its file was.
pub fn start_repair(app: &AppHandle) -> AppUpdateStatus {
    start(app, false, true)
}

fn start(app: &AppHandle, waits_for_game: bool, is_repair: bool) -> AppUpdateStatus {
    let control = &app.state::<AppState>().app_update;
    let Ok(busy) = control.busy.clone().try_lock_owned() else {
        return change(app, |status| status.is_prompted = true);
    };
    let before = control.status().state;
    let version = match &before {
        AppUpdateState::Available { version, .. } => Some(version.clone()),
        AppUpdateState::Failed { version, .. } => version.clone(),
        _ => None,
    };
    let app = app.clone();
    let status = change(&app, |status| {
        status.is_prompted = true;
        status.state = if waits_for_game && is_playing(&app) {
            AppUpdateState::WaitingForGame { version }
        } else {
            AppUpdateState::Downloading {
                version: version.unwrap_or_else(|| update_guard::VERSION.to_owned()),
                received: 0,
                total: None,
            }
        };
    });
    tauri::async_runtime::spawn(async move {
        let _busy = busy;
        let result = install(&app, waits_for_game, is_repair).await;
        app.state::<AppState>().downloads.resume_all();
        if let Err(stop) = result {
            finish_early(&app, stop, before, is_repair);
        }
    });
    status
}

/// Shows why an install stopped. `before` is what the person started from.
fn finish_early(app: &AppHandle, stop: Stop, before: AppUpdateState, is_repair: bool) {
    let control = &app.state::<AppState>().app_update;
    match stop {
        Stop::Cancelled => {
            tracing::info!("the update was cancelled");
            control.postpone();
            change(app, |status| {
                status.is_prompted = false;
                status.state = if before.is_busy() {
                    AppUpdateState::Idle
                } else {
                    before
                };
            });
        }
        Stop::Failed {
            reason,
            needed_bytes,
        } => {
            tracing::error!(?reason, needed_bytes, "the update did not happen");
            change(app, |status| {
                let version = match &status.state {
                    AppUpdateState::WaitingForGame { version } => version.clone(),
                    AppUpdateState::Downloading { version, .. }
                    | AppUpdateState::Checking { version }
                    | AppUpdateState::Installing { version }
                    | AppUpdateState::Restarting { version } => Some(version.clone()),
                    _ => None,
                };
                status.state = AppUpdateState::Failed {
                    version,
                    reason,
                    needed_bytes,
                    is_repair,
                };
                status.is_prompted = true;
            });
        }
        #[cfg(target_os = "linux")]
        Stop::NothingToRepair => {
            tracing::info!("Patina's file came back by itself");
            set_state(app, AppUpdateState::Repaired);
        }
        #[cfg(target_os = "linux")]
        Stop::InstallMissing { is_damaged } => {
            change(app, |status| {
                status.state = AppUpdateState::InstallMissing { is_damaged };
                status.is_prompted = true;
            });
        }
    }
}

fn is_playing(app: &AppHandle) -> bool {
    !crate::big_picture::is_idle(app)
}

/// Waits until no game runs and its saves are kept. The person can cancel.
async fn wait_for_games(app: &AppHandle, version: Option<String>) -> Result<(), Stop> {
    let control = &app.state::<AppState>().app_update;
    if !is_playing(app) {
        return Ok(());
    }
    tracing::info!("the update waits for the game to close");
    set_state(app, AppUpdateState::WaitingForGame { version });
    while is_playing(app) {
        tokio::select! {
            () = control.game_ended.notified() => {}
            // A game that never really started ends without a word.
            () = tokio::time::sleep(GAME_LOOK_INTERVAL) => {}
            () = control.cancelled.notified() => return Err(Stop::Cancelled),
        }
    }
    tokio::time::sleep(AFTER_GAME_DELAY).await;
    // It was hidden during the game: what happens next is shown.
    change(app, |status| status.is_prompted = true);
    Ok(())
}

async fn install(app: &AppHandle, waits_for_game: bool, is_repair: bool) -> Result<(), Stop> {
    if is_playing(app) && !waits_for_game {
        return Err(UpdateFailure::GameRunning.into());
    }
    let folder = update_guard::folder()?;
    let control = &app.state::<AppState>().app_update;
    let (target, update, bytes) = tokio::select! {
        fetched = fetch(app, &folder, is_repair) => fetched?,
        () = control.cancelled.notified() => return Err(Stop::Cancelled),
    };
    set_state(
        app,
        AppUpdateState::Checking {
            version: update.version.clone(),
        },
    );
    replace(app, &folder, &target, &update, bytes, is_repair).await
}

/// Everything before this PC changes, which the person can cancel.
async fn fetch(
    app: &AppHandle,
    folder: &Path,
    is_repair: bool,
) -> Result<(PathBuf, tauri_plugin_updater::Update, Vec<u8>), Stop> {
    wait_for_games(app, None).await?;
    let target = tokio::task::spawn_blocking({
        let folder = folder.to_path_buf();
        move || prepare(&folder, is_repair)
    })
    .await??;
    let update = find(app, is_repair)
        .await?
        .ok_or(UpdateFailure::Unexpected)?;
    tracing::info!(version = %update.version, is_repair, "downloading a Patina update");
    let bytes = download(app, &update, &target).await?;
    Ok((target, update, bytes))
}

/// Blocking: makes sure this Patina may update, and finds what it replaces.
fn prepare(folder: &Path, is_repair: bool) -> Result<PathBuf, Stop> {
    if !update_guard::hold(folder)? {
        return Err(UpdateFailure::AnotherPatina.into());
    }
    // Run from the file kept of it, this version would lose it in the swap.
    update_guard::leave_backup(folder)?;
    // Someone is using this version to update: its own trial is over.
    update_guard::trust_this_version()?;
    let target = update_guard::program()?;
    #[cfg(target_os = "linux")]
    {
        use crate::app_image_swap::InstallState;
        match crate::app_image_swap::inspect(&target)? {
            // Whatever is there now works, and may be a version put by hand.
            InstallState::Good | InstallState::NotWritable if is_repair => {
                return Err(Stop::NothingToRepair);
            }
            InstallState::Good => {}
            InstallState::NotWritable => return Err(UpdateFailure::ReadOnly.into()),
            // A repair writes the file again where it was.
            _ if is_repair => {
                if !crate::app_image_swap::can_change_folder(&target)? {
                    return Err(UpdateFailure::ReadOnly.into());
                }
            }
            state => {
                return Err(Stop::InstallMissing {
                    is_damaged: state == InstallState::Damaged,
                });
            }
        }
    }
    #[cfg(not(target_os = "linux"))]
    let _ = is_repair;
    Ok(target)
}

/// Downloads the package and checks its signature, telling how far it is.
async fn download(
    app: &AppHandle,
    update: &tauri_plugin_updater::Update,
    target: &Path,
) -> Result<Vec<u8>, Stop> {
    let (size_sender, size_receiver) = tokio::sync::oneshot::channel();
    let mut size_sender = Some(size_sender);
    let mut received = 0u64;
    let mut last_told: Option<Instant> = None;
    let version = update.version.clone();
    let progress_app = app.clone();
    let transfer = update.download(
        move |bytes, total| {
            received += bytes as u64;
            if let Some(sender) = size_sender.take() {
                // The receiver only goes away once the download is dropped.
                let _ = sender.send(total);
            }
            if last_told.is_some_and(|told| told.elapsed() < PROGRESS_INTERVAL)
                && Some(received) != total
            {
                return;
            }
            last_told = Some(Instant::now());
            set_state(
                &progress_app,
                AppUpdateState::Downloading {
                    version: version.clone(),
                    received,
                    total,
                },
            );
        },
        || {},
    );
    let no_room = async {
        // Without a size, the room is checked once the package is here.
        if let Ok(Some(size)) = size_receiver.await
            && let Err(stop) = check_room(target.to_path_buf(), size).await
        {
            return stop;
        }
        std::future::pending().await
    };
    let bytes = tokio::select! {
        result = transfer => result?,
        stop = no_room => return Err(stop),
    };
    check_room(target.to_path_buf(), bytes.len() as u64).await?;
    Ok(bytes)
}

/// Whether the new version fits beside the one that runs.
async fn check_room(target: PathBuf, size: u64) -> Result<(), Stop> {
    tokio::task::spawn_blocking(move || {
        let needed = room_needed(&target, size)?;
        match crate::downloads::free_bytes(&target) {
            Some(free) if free < needed => Err(Stop::Failed {
                reason: UpdateFailure::DiskFull,
                needed_bytes: Some(needed),
            }),
            // An unknown size is no reason to stop: a full disk fails cleanly.
            _ => Ok(()),
        }
    })
    .await?
}

#[cfg(target_os = "linux")]
fn room_needed(target: &Path, size: u64) -> std::io::Result<u64> {
    let current = match std::fs::metadata(target) {
        Ok(current) => current.len(),
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => 0,
        Err(error) => return Err(error),
    };
    let can_link = current == 0 || crate::app_image_swap::can_link(target)?;
    Ok(crate::app_image_swap::room_needed(size, current, can_link))
}

/// The installer, and what it unpacks beside the installed files.
#[cfg(not(target_os = "linux"))]
fn room_needed(_target: &Path, size: u64) -> std::io::Result<u64> {
    const UNPACKED_TIMES: u64 = 5;
    Ok(size.saturating_mul(UNPACKED_TIMES))
}

/// Brings everything the restart would cut to a stop, and lets nothing new
/// begin while the answer is held.
async fn settle(app: &AppHandle, version: &str) -> Result<Closed, Stop> {
    let state = app.state::<AppState>();
    let busy = |_| Stop::from(UpdateFailure::Busy);
    loop {
        // One may have started during the download.
        wait_for_games(app, Some(version.to_owned())).await?;
        set_state(
            app,
            AppUpdateState::Installing {
                version: version.to_owned(),
            },
        );
        let closed = tokio::time::timeout(SETTLE_LIMIT, state.restart_gate.close())
            .await
            .map_err(busy)?;
        // A game that was just being started runs by now: open the gate, which
        // its end has to pass, and wait for it.
        if is_playing(app) {
            continue;
        }
        tokio::time::timeout(SETTLE_LIMIT, async {
            state.downloads.pause_all().await;
            state.saves.wait_until_idle().await;
        })
        .await
        .map_err(busy)?;
        return Ok(closed);
    }
}

/// A copy of the library, in case the new version changes it and then fails.
async fn copy_database(app: &AppHandle, folder: &Path, version: &str) -> Result<PathBuf, Stop> {
    let state = app.state::<AppState>();
    let copy = folder.join(format!("patina-before-{version}.db"));
    let database = state.paths.data_dir.join(crate::DATABASE_FILE);
    let prepared = copy.clone();
    tokio::task::spawn_blocking(move || {
        update_guard::remove_if_there(&prepared)?;
        let needed = std::fs::metadata(&database)?.len() + SPARE_DATA_BYTES;
        match crate::downloads::free_bytes(&prepared) {
            Some(free) if free < needed => Err(Stop::Failed {
                reason: UpdateFailure::DiskFull,
                needed_bytes: Some(needed),
            }),
            _ => Ok(()),
        }
    })
    .await??;
    crate::db::copy_to(&state.pool, &copy)
        .await
        .map_err(CommandError::from)?;
    let written = copy.clone();
    tokio::task::spawn_blocking(move || {
        std::fs::File::options()
            .write(true)
            .open(written)?
            .sync_all()
    })
    .await??;
    Ok(copy)
}

fn new_record(app: &AppHandle, target: &Path, version: &str) -> UpdateRecord {
    UpdateRecord {
        from: update_guard::VERSION.to_owned(),
        to: version.to_owned(),
        target: target.to_path_buf(),
        backup: None,
        backup_checksum: None,
        database_copy: None,
        starts: 0,
        phase: Phase::Trial,
        is_big_picture: app.state::<AppState>().big_picture.is_on(),
        is_restart_pending: true,
        rollback_tries: 0,
        rejected_program: None,
    }
}

/// Swaps the AppImage and starts the new one. Returns only when the version
/// that runs is still in place, or after a repair of the same version.
#[cfg(target_os = "linux")]
async fn replace(
    app: &AppHandle,
    folder: &Path,
    target: &Path,
    update: &tauri_plugin_updater::Update,
    bytes: Vec<u8>,
    is_repair: bool,
) -> Result<(), Stop> {
    use crate::app_image_swap as swap;

    let version = update.version.clone();
    let staged = tokio::task::spawn_blocking({
        let (target, version) = (target.to_path_buf(), version.clone());
        move || -> Result<PathBuf, Stop> {
            let staged = swap::stage(&target, &bytes)?;
            drop(bytes);
            swap::self_check(&staged, &version).map_err(|error| {
                tracing::error!(%error, "the new version does not run on this PC");
                Stop::from(UpdateFailure::CannotStart)
            })?;
            Ok(staged)
        }
    })
    .await?;
    let staged = match staged {
        Ok(staged) => staged,
        Err(stop) => {
            discard(target).await;
            return Err(stop);
        }
    };

    // The same version again, back at its path: the one that runs is fine.
    if is_repair {
        let target = target.to_path_buf();
        tokio::task::spawn_blocking(move || -> std::io::Result<()> {
            swap::commit(&target, &staged, false, |_| Ok(()), |_| {})?;
            swap::clean(&target)
        })
        .await??;
        tracing::info!("Patina's file is back");
        set_state(app, AppUpdateState::Repaired);
        return Ok(());
    }

    // Held until this process is replaced.
    let _closed = match swap_and_record(app, folder, target, &staged, &version).await {
        Ok(closed) => closed,
        Err(stop) => {
            undo(folder, target).await;
            return Err(stop);
        }
    };

    set_state(
        app,
        AppUpdateState::Restarting {
            version: version.clone(),
        },
    );
    tokio::time::sleep(RESTART_NOTICE).await;
    let error = crate::relaunch::into_new_version(app, folder, target);
    // Neither program started. The version that runs goes back to its path,
    // and Tauri starts that.
    tracing::error!(%error, "could not start the new version");
    let is_big_picture = app.state::<AppState>().big_picture.is_on();
    undo(folder, target).await;
    note_failed_restart(folder, &version, is_big_picture).await;
    let error = crate::relaunch::become_app_image(target, is_big_picture);
    tracing::error!(%error, "could not start this version either");
    app.restart()
}

#[cfg(target_os = "linux")]
async fn swap_and_record(
    app: &AppHandle,
    folder: &Path,
    target: &Path,
    staged: &Path,
    version: &str,
) -> Result<Closed, Stop> {
    let closed = settle(app, version).await?;
    let mut record = new_record(app, target, version);
    record.database_copy = Some(copy_database(app, folder, version).await?);
    let (folder, target, staged) = (
        folder.to_path_buf(),
        target.to_path_buf(),
        staged.to_path_buf(),
    );
    tokio::task::spawn_blocking(move || -> std::io::Result<()> {
        crate::app_image_swap::commit(
            &target,
            &staged,
            true,
            |backup| {
                record.backup = backup.map(Path::to_path_buf);
                update_guard::begin_update(&folder, record)
            },
            |step| tracing::info!(?step, "installing"),
        )
    })
    .await??;
    Ok(closed)
}

/// Lets this version show itself and say what happened when it is back.
#[cfg(any(target_os = "linux", windows))]
async fn note_failed_restart(folder: &Path, version: &str, is_big_picture: bool) {
    let (folder, version) = (folder.to_path_buf(), version.to_owned());
    let noted = tokio::task::spawn_blocking(move || {
        update_guard::note_failed_restart(&folder, &version, is_big_picture)
    })
    .await;
    match noted {
        Ok(Ok(())) => {}
        Ok(Err(error)) => tracing::error!(%error, "could not note the failed restart"),
        Err(error) => tracing::error!(%error, "could not note the failed restart"),
    }
}

/// Removes a staged version that will not be used.
#[cfg(target_os = "linux")]
async fn discard(target: &Path) {
    let target = target.to_path_buf();
    let cleaned = tokio::task::spawn_blocking(move || crate::app_image_swap::clean(&target)).await;
    match cleaned {
        Ok(Ok(())) => {}
        Ok(Err(error)) => tracing::warn!(%error, "could not remove the unused version"),
        Err(error) => tracing::warn!(%error, "could not remove the unused version"),
    }
}

/// Goes back to the version that runs, wherever the swap stopped.
#[cfg(target_os = "linux")]
async fn undo(folder: &Path, target: &Path) {
    let folder = folder.to_path_buf();
    let undone = tokio::task::spawn_blocking(move || update_guard::abandon(&folder)).await;
    match undone {
        Ok(Ok(())) => discard(target).await,
        Ok(Err(error)) => tracing::error!(%error, "could not undo the update"),
        Err(error) => tracing::error!(%error, "could not undo the update"),
    }
}

/// Runs the installer, which closes this Patina and starts the new one.
/// Returns only when the installer did not start.
#[cfg(windows)]
async fn replace(
    app: &AppHandle,
    folder: &Path,
    target: &Path,
    update: &tauri_plugin_updater::Update,
    bytes: Vec<u8>,
    _is_repair: bool,
) -> Result<(), Stop> {
    let version = update.version.clone();
    // Held until the installer closes this process.
    let _closed = settle(app, &version).await?;
    let mut record = new_record(app, target, &version);
    record.database_copy = Some(copy_database(app, folder, &version).await?);
    let bytes = tokio::task::spawn_blocking({
        let folder = folder.to_path_buf();
        move || -> std::io::Result<Vec<u8>> {
            // The installer of the version that runs, when it came as an
            // update too. The first update has none, and no way back.
            let previous = installer_path(&folder, &record.from);
            if previous.is_file() {
                record.backup_checksum = Some(crate::downloads::blake3_file(&previous)?);
                record.backup = Some(previous);
            }
            keep_installer(&folder, &record, &bytes)?;
            update_guard::begin_update(&folder, record)?;
            Ok(bytes)
        }
    })
    .await??;
    set_state(
        app,
        AppUpdateState::Restarting {
            version: version.clone(),
        },
    );
    tokio::time::sleep(RESTART_NOTICE).await;
    let update = update.clone();
    let started = tokio::task::spawn_blocking(move || update.install(&bytes)).await;
    match started {
        Ok(Ok(())) => {}
        Ok(Err(error)) => tracing::error!(%error, "the installer did not start"),
        Err(error) => tracing::error!(%error, "the installer did not start"),
    }
    if let Err(error) = update_guard::abandon(folder) {
        tracing::error!(%error, "could not undo the update");
    }
    let is_big_picture = app.state::<AppState>().big_picture.is_on();
    note_failed_restart(folder, &version, is_big_picture).await;
    // The plugin already hid the windows and the tray icon: only a fresh
    // start brings them back.
    app.restart()
}

#[cfg(windows)]
fn installer_path(folder: &Path, version: &str) -> PathBuf {
    folder.join(format!("Patina-{version}-setup.exe"))
}

/// Keeps the new version's installer for the update after this one, and
/// removes those that are neither that nor the way back.
#[cfg(windows)]
fn keep_installer(folder: &Path, record: &UpdateRecord, bytes: &[u8]) -> std::io::Result<()> {
    let kept = installer_path(folder, &record.to);
    let partial = kept.with_extension("part");
    let mut file = std::fs::File::create(&partial)?;
    std::io::Write::write_all(&mut file, bytes)?;
    file.sync_all()?;
    drop(file);
    std::fs::rename(&partial, &kept)?;
    for entry in std::fs::read_dir(folder)? {
        let path = entry?.path();
        let is_installer = path.extension().is_some_and(|extension| extension == "exe");
        if is_installer && path != kept && Some(&path) != record.backup.as_ref() {
            std::fs::remove_file(path)?;
        }
    }
    Ok(())
}

#[cfg(not(any(target_os = "linux", windows)))]
async fn replace(
    _app: &AppHandle,
    _folder: &Path,
    _target: &Path,
    _update: &tauri_plugin_updater::Update,
    _bytes: Vec<u8>,
    _is_repair: bool,
) -> Result<(), Stop> {
    Err(UpdateFailure::Unexpected.into())
}

/// Closes the prompt. An update that was offered is offered again at the next
/// start or after a day; one that waits for a game goes on waiting.
pub async fn dismiss(app: &AppHandle) -> CommandResult<AppUpdateStatus> {
    let control = &app.state::<AppState>().app_update;
    let current = control.status().state;
    match &current {
        AppUpdateState::RolledBack { .. } => {
            let noted = tokio::task::spawn_blocking(|| {
                update_guard::folder().and_then(|folder| update_guard::report_rollback(&folder))
            });
            // The person knows now, whatever the disk says: the notice closes,
            // and comes back at the next start if it could not be noted.
            match noted.await {
                Ok(Ok(())) => {}
                Ok(Err(error)) => tracing::error!(%error, "could not end the last update"),
                Err(error) => tracing::error!(%error, "could not end the last update"),
            }
        }
        AppUpdateState::WaitingForGame { .. } => {}
        // These end by themselves.
        state if state.is_busy() => return Ok(control.status()),
        _ => control.postpone(),
    }
    Ok(change(app, |status| {
        // It moved on while the rollback was noted.
        if status.state != current {
            return;
        }
        status.is_prompted = false;
        if matches!(
            status.state,
            AppUpdateState::RolledBack { .. } | AppUpdateState::Repaired
        ) {
            status.state = AppUpdateState::Idle;
        }
    }))
}

/// Opens the prompt on what the settings page shows.
pub fn show_prompt(app: &AppHandle) -> AppUpdateStatus {
    change(app, |status| {
        status.is_prompted = status.state != AppUpdateState::Idle;
    })
}

/// Stops an update that is downloading or waiting for a game.
pub fn cancel(app: &AppHandle) -> AppUpdateStatus {
    let control = &app.state::<AppState>().app_update;
    let status = control.status();
    if matches!(
        status.state,
        AppUpdateState::Downloading { .. } | AppUpdateState::WaitingForGame { .. }
    ) {
        control.cancelled.notify_waiters();
    }
    status
}

pub fn open_log(app: &AppHandle) -> CommandResult<()> {
    let log = crate::update_log::path(&update_guard::folder()?);
    if !log.is_file() {
        return Err(CommandError::not_found("update log"));
    }
    crate::host::open_path(app, &log)
        .map_err(|error| CommandError::new(ErrorCode::Internal, error.to_string()))
}

/// Tells about a rollback at once, then looks for a new Patina after a minute
/// and once a day, and keeps an eye on Patina's own file.
pub async fn run(app: AppHandle) {
    report_earlier_failure(&app).await;
    report_rollback(&app).await;
    if !is_available() {
        return;
    }
    tokio::time::sleep(FIRST_CHECK_DELAY).await;
    let mut next_check = Instant::now();
    loop {
        look_at_install(&app).await;
        if Instant::now() >= next_check {
            next_check = Instant::now()
                + match check_and_announce(&app).await {
                    Ok(()) => CHECK_INTERVAL,
                    Err(error) => {
                        tracing::debug!(?error, "could not look for a Patina update");
                        RETRY_INTERVAL
                    }
                };
        }
        offer(&app);
        tokio::time::sleep(LOOK_INTERVAL).await;
    }
}

/// Tells about an update that did not restart Patina, and about a version that
/// failed and could not be replaced by the one before.
async fn report_earlier_failure(app: &AppHandle) {
    let read = tokio::task::spawn_blocking(|| -> std::io::Result<_> {
        let folder = update_guard::folder()?;
        if let Some(version) = update_guard::take_failed_rollback(&folder)? {
            return Ok(Some((version, UpdateFailure::CannotGoBack)));
        }
        let version = update_guard::take_failed_restart(&folder)?;
        Ok(version.map(|version| (version, UpdateFailure::Unexpected)))
    });
    match read.await {
        Ok(Ok(Some((version, reason)))) => {
            change(app, |status| {
                status.state = AppUpdateState::Failed {
                    version: Some(version),
                    reason,
                    needed_bytes: None,
                    is_repair: false,
                };
                status.is_prompted = true;
            });
        }
        Ok(Ok(None)) => {}
        Ok(Err(error)) => tracing::warn!(%error, "could not read the last update"),
        Err(error) => tracing::warn!(%error, "could not read the last update"),
    }
}

async fn report_rollback(app: &AppHandle) {
    let read = tokio::task::spawn_blocking(|| {
        update_guard::folder()
            .ok()
            .and_then(|folder| update_guard::unreported_rollback(&folder))
    });
    match read.await {
        Ok(Some(record)) => {
            change(app, |status| {
                status.state = AppUpdateState::RolledBack {
                    failed_version: record.to,
                    current_version: record.from,
                };
                status.is_prompted = true;
            });
        }
        Ok(None) => {}
        Err(error) => tracing::warn!(%error, "could not read the last update"),
    }
}

/// Offers a repair when Patina's own file is gone, twice in a row.
#[cfg(target_os = "linux")]
async fn look_at_install(app: &AppHandle) {
    let control = &app.state::<AppState>().app_update;
    if control.status().state.is_busy() {
        return;
    }
    let mut found = damage().await;
    if found.is_some() {
        tokio::time::sleep(SECOND_LOOK_DELAY).await;
        found = damage().await;
    }
    let current = control.status().state;
    let is_known = matches!(current, AppUpdateState::InstallMissing { .. });
    let state = match found {
        Some(is_damaged) => AppUpdateState::InstallMissing { is_damaged },
        // It came back by itself.
        None if is_known => AppUpdateState::Idle,
        None => return,
    };
    if state == current {
        return;
    }
    if found.is_some() {
        tracing::error!(?state, "Patina's own file is gone or broken");
        // "Later" was the answer to an update, not to this.
        control.forget_postponed();
    }
    change(app, |status| {
        // An install may have started meanwhile.
        if status.state == current {
            status.state = state;
            status.is_prompted = false;
        }
    });
}

/// Whether Patina's own file is gone (`false`) or broken (`true`).
#[cfg(target_os = "linux")]
async fn damage() -> Option<bool> {
    use crate::app_image_swap::InstallState;
    let looked = tokio::task::spawn_blocking(|| {
        let target = update_guard::program()?;
        match crate::app_image_swap::check_file(&target) {
            Ok(()) => Ok(InstallState::Good),
            Err(_) => crate::app_image_swap::inspect(&target),
        }
    });
    match looked.await {
        Ok(Ok(InstallState::Missing)) => Some(false),
        Ok(Ok(InstallState::Damaged)) => Some(true),
        Ok(Ok(InstallState::Good | InstallState::NotWritable)) => None,
        Ok(Err(error)) => {
            tracing::debug!(%error, "could not look at Patina's own file");
            None
        }
        Err(error) => {
            tracing::warn!(%error, "could not look at Patina's own file");
            None
        }
    }
}

/// Windows keeps the files of a running program in place.
#[cfg(not(target_os = "linux"))]
async fn look_at_install(_app: &AppHandle) {}

/// Opens the prompt when something waits for an answer, never during a game.
fn offer(app: &AppHandle) {
    let control = &app.state::<AppState>().app_update;
    let status = control.status();
    if should_offer(&status, is_playing(app), control.is_postponed()) {
        change(app, |status| status.is_prompted = true);
    }
}

fn should_offer(status: &AppUpdateStatus, is_playing: bool, is_postponed: bool) -> bool {
    let is_question = match &status.state {
        // A version that failed here waits until it is asked for.
        AppUpdateState::Available { has_failed, .. } => !has_failed,
        AppUpdateState::InstallMissing { .. } => true,
        _ => false,
    };
    is_question && !status.is_prompted && !is_playing && !is_postponed
}

async fn check_and_announce(app: &AppHandle) -> CommandResult<()> {
    let state = app.state::<AppState>();
    if !crate::db::load_settings(&state.pool)
        .await?
        .check_app_updates
    {
        return Ok(());
    }
    // The state comes first: the prompt returns at each start, while the
    // notification is sent once.
    let AppUpdateState::Available {
        version,
        has_failed: false,
        ..
    } = check(app).await?.state
    else {
        return Ok(());
    };
    let profile_id = state.profile_id();
    if crate::notifications::has_app_update_notice(&state.pool, &profile_id, &version).await? {
        return Ok(());
    }
    crate::notifications::add(
        &state.pool,
        &state.notifications,
        &profile_id,
        crate::notifications::NotificationBody::AppUpdate { version },
    )
    .await?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn each_channel_has_its_manifest() {
        let base = "https://github.com/example/patina/releases/download/";
        assert_eq!(
            manifest_url(base, UpdateChannel::Stable),
            "https://github.com/example/patina/releases/download/updater-stable/latest.json"
        );
        assert!(manifest_url(base, UpdateChannel::Beta).ends_with("/updater-beta/latest.json"));
        // A repair never depends on what the channels offer by now.
        assert_eq!(
            release_manifest_url(base, "0.1.6"),
            "https://github.com/example/patina/releases/download/v0.1.6/latest.json"
        );
        assert_eq!(
            download_page(base),
            "https://github.com/example/patina/releases/latest"
        );
    }

    #[test]
    fn says_what_went_wrong() {
        use std::io::{Error as IoError, ErrorKind};
        use tauri_plugin_updater::Error;
        let io = |kind: ErrorKind| Error::Io(IoError::from(kind));
        for (error, reason) in [
            (Error::ReleaseNotFound, UpdateFailure::Offline),
            (Error::Network("status: 503".into()), UpdateFailure::Offline),
            (Error::SignatureUtf8("x".into()), UpdateFailure::Damaged),
            (
                Error::SignedVersionMismatch {
                    signed: "1.0.0".into(),
                    announced: "2.0.0".into(),
                },
                UpdateFailure::Damaged,
            ),
            (io(ErrorKind::StorageFull), UpdateFailure::DiskFull),
            (io(ErrorKind::QuotaExceeded), UpdateFailure::DiskFull),
            (io(ErrorKind::PermissionDenied), UpdateFailure::ReadOnly),
            (io(ErrorKind::ReadOnlyFilesystem), UpdateFailure::ReadOnly),
            (io(ErrorKind::BrokenPipe), UpdateFailure::Unexpected),
            (Error::UnsupportedArch, UpdateFailure::Unexpected),
        ] {
            assert_eq!(plugin_failure(&error), reason, "{error}");
        }
    }

    fn status(state: AppUpdateState) -> AppUpdateStatus {
        AppUpdateStatus {
            revision: 0,
            state,
            is_prompted: false,
            download_page: None,
        }
    }

    fn available(has_failed: bool) -> AppUpdateState {
        AppUpdateState::Available {
            version: "1.1.0".into(),
            current_version: "1.0.0".into(),
            notes: None,
            has_failed,
        }
    }

    #[test]
    fn asks_once_and_never_during_a_game() {
        assert!(should_offer(&status(available(false)), false, false));
        assert!(!should_offer(&status(available(false)), true, false));
        assert!(!should_offer(&status(available(false)), false, true));
        assert!(!should_offer(&status(available(true)), false, false));
        assert!(!should_offer(&status(AppUpdateState::Idle), false, false));
        let is_damaged = false;
        assert!(should_offer(
            &status(AppUpdateState::InstallMissing { is_damaged }),
            false,
            false
        ));
        let mut open = status(available(false));
        open.is_prompted = true;
        assert!(!should_offer(&open, false, false));
    }

    #[test]
    fn later_lasts_a_day() {
        let control = UpdateControl::default();
        assert!(!control.is_postponed());
        control.postpone();
        assert!(control.is_postponed());
    }
}
