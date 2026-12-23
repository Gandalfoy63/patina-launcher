//! Tauri commands: the only API the launcher UI calls.

use std::path::{Path, PathBuf};
use std::sync::atomic::Ordering;

use patina_core::game::Store;
use patina_core::platform::Platform;
use tauri::{AppHandle, Emitter, Manager, State};
use tauri_plugin_autostart::ManagerExt;

use crate::catalog;
use crate::db;
use crate::depot_system;
use crate::discover::{
    self, CalendarEntry, CatalogGameDetail, DiscoverFeed, DiscoverFilters, DiscoverItem,
    FavouriteChange, Feedback, TasteView,
};
use crate::emulators::{self, EmulatorStatus, PlatformEmulators};
use crate::error::{CommandError, CommandResult, ErrorCode};
use crate::identify::{self, DatFile};
use crate::import::{self, LIBRARY_CHANGED_EVENT};
use crate::library;
use crate::model::{
    Bootstrap, GameDetail, GameSummary, ImportReport, LaunchOptions, LibraryFolder, Profile,
    ProtonDbSummary, RunnerInfo, SystemScan,
};
use crate::platform_folders::{self, PlatformFolderPreset, PlatformFoldersReport};
use crate::profiles::{self, ProfileLimits};
use crate::reorganize::{self, ReorganizePlan, ReorganizeReport, TransferMode, UndoSummary};
use crate::secrets::{self, Secret, SecretStatus};
use crate::settings::Settings;
use crate::state::AppState;
use patina_emulators::registry::SystemFileKind;
use patina_recommend::{Completion, Feature};

const SEARCH_RESULT_LIMIT: usize = 50;
pub const PROTON_PROGRESS_EVENT: &str = "proton-install-progress";

/// Opens a web page in the system's browser. Only `https` addresses: the
/// interface shows links that come from stores and from other people.
#[tauri::command]
pub fn open_link(app: AppHandle, url: String) -> CommandResult<()> {
    let address = web_address(&url)?;
    crate::host::open_url(&app, address.as_str())
        .map_err(|error| CommandError::new(ErrorCode::Internal, error.to_string()))
}

fn web_address(url: &str) -> CommandResult<url::Url> {
    url::Url::parse(url)
        .ok()
        .filter(|address| address.scheme() == "https" && address.has_host())
        .ok_or_else(|| CommandError::new(ErrorCode::InvalidInput, "not a web address"))
}

#[tauri::command]
pub async fn get_bootstrap(state: State<'_, AppState>) -> CommandResult<Bootstrap> {
    Ok(Bootstrap {
        profiles: list_profiles(&state).await?,
        active_profile_id: state.profile_id(),
        settings: db::load_settings(&state.pool).await?,
        version: env!("CARGO_PKG_VERSION").to_owned(),
        platform: std::env::consts::OS.to_owned(),
        has_discord: crate::discord::is_available(),
        can_self_update: crate::self_update::is_available(),
        is_package_managed: crate::self_update::is_package_managed(),
    })
}

#[tauri::command]
pub async fn update_settings(
    app: AppHandle,
    state: State<'_, AppState>,
    settings: Settings,
) -> CommandResult<Settings> {
    if !(1..=24 * 60).contains(&settings.auto_scan_minutes) {
        return Err(CommandError::new(
            ErrorCode::InvalidInput,
            "auto scan interval out of range",
        ));
    }
    let minutes_per_day = crate::settings::MINUTES_PER_DAY;
    if settings.download_window_start >= minutes_per_day
        || settings.download_window_end >= minutes_per_day
    {
        return Err(CommandError::new(
            ErrorCode::InvalidInput,
            "download window out of range",
        ));
    }
    let max_level = crate::settings::MAX_FEEDBACK_LEVEL;
    if settings.menu_sound_volume > max_level || settings.rumble_strength > max_level {
        return Err(CommandError::new(
            ErrorCode::InvalidInput,
            "sound or rumble level out of range",
        ));
    }
    let clip_range = crate::settings::MIN_CLIP_SECONDS..=crate::settings::MAX_CLIP_SECONDS;
    if !clip_range.contains(&settings.clip_seconds) {
        return Err(CommandError::new(
            ErrorCode::InvalidInput,
            "clip length out of range",
        ));
    }
    crate::hotkeys::check(&settings)?;
    crate::obs::check_settings(&settings)?;
    if !patina_core::prices::is_valid_country(&settings.price_country) {
        return Err(CommandError::new(
            ErrorCode::InvalidInput,
            "the price country is a two-letter code such as US or FR",
        ));
    }
    for (platform, emulator_id) in &settings.emulators {
        let is_valid = patina_emulators::registry::find(emulator_id)
            .is_some_and(|emulator| emulator.platforms.contains(platform));
        if !is_valid {
            return Err(CommandError::new(
                ErrorCode::InvalidInput,
                "unknown emulator for this platform",
            ));
        }
    }
    crate::combos::check(&settings.controller_combos)?;
    let previous = db::load_settings(&state.pool).await?;
    db::save_settings(&state.pool, &settings).await?;
    state.combos.set_global(&settings.controller_combos);
    if settings.sharp_pictures && !previous.sharp_pictures {
        import::start_background_pass(&app);
    }
    // The schedule or speed limit may have changed.
    state.downloads.wake.notify_one();
    if previous.lan_sharing != settings.lan_sharing || previous.lan_scope != settings.lan_scope {
        state.lan.wake.notify_one();
        state.social.wake.notify_one();
    }
    if previous.discord_presence != settings.discord_presence
        || previous.pause_tracking != settings.pause_tracking
    {
        state.social.wake.notify_one();
    }
    state
        .close_to_tray
        .store(settings.close_to_tray, Ordering::Relaxed);
    state.big_picture.set_triggers(&settings);
    if previous.clip_hotkey != settings.clip_hotkey
        || previous.clips_enabled != settings.clips_enabled
        || previous.overlay_hotkey != settings.overlay_hotkey
        || previous.overlay_enabled != settings.overlay_enabled
        || previous.split_hotkey != settings.split_hotkey
    {
        crate::hotkeys::apply(&app, &settings);
    }
    if previous.clips_enabled != settings.clips_enabled
        || previous.clip_seconds != settings.clip_seconds
        || previous.clip_audio != settings.clip_audio
    {
        state.clips.restart();
    }
    if previous.start_with_os != settings.start_with_os {
        apply_autostart(&app, settings.start_with_os);
    }
    if previous.language != settings.language {
        let _ = crate::tray::refresh(&app).await;
    }
    Ok(settings)
}

/// Debug builds never touch the OS autostart entry: it would point at a dev binary.
pub fn apply_autostart(app: &AppHandle, is_enabled: bool) {
    if cfg!(debug_assertions) {
        return;
    }
    let autolaunch = app.autolaunch();
    let result = if is_enabled {
        autolaunch.enable()
    } else {
        autolaunch.disable()
    };
    if let Err(error) = result {
        tracing::warn!(%error, "could not change start with the OS");
    }
}

#[tauri::command]
pub async fn list_games(state: State<'_, AppState>) -> CommandResult<Vec<GameSummary>> {
    library::list_summaries(&state.pool, &state.profile_id()).await
}

#[tauri::command]
pub async fn get_game(state: State<'_, AppState>, game_id: String) -> CommandResult<GameDetail> {
    library::get_detail(
        &state.pool,
        &state.profile_id(),
        &game_id,
        state.is_running(&game_id),
    )
    .await
}

/// Game ids matching `query`, best first.
#[tauri::command]
pub fn search_games(state: State<'_, AppState>, query: String) -> CommandResult<Vec<String>> {
    state
        .search
        .search(&query, SEARCH_RESULT_LIMIT)
        .map(|hits| hits.into_iter().map(|hit| hit.id).collect())
        .map_err(|error| CommandError::new(ErrorCode::Internal, error.to_string()))
}

#[tauri::command]
pub async fn import_library(app: AppHandle) -> CommandResult<ImportReport> {
    let report = import::import_all(&app).await?;
    let _ = crate::tray::refresh(&app).await;
    Ok(report)
}

#[tauri::command]
pub async fn list_library_folders(state: State<'_, AppState>) -> CommandResult<Vec<LibraryFolder>> {
    let rows = sqlx::query!(r#"SELECT id AS "id!", path FROM library_folders ORDER BY id"#)
        .fetch_all(&state.pool)
        .await?;
    let disks = sysinfo::Disks::new_with_refreshed_list()
        .map_err(|error| tracing::warn!(%error, "could not list drives"))
        .ok();
    Ok(rows
        .into_iter()
        .map(|row| {
            let path = Path::new(&row.path);
            let free_bytes = disks
                .iter()
                .flat_map(|disks| disks.iter())
                .filter(|disk| path.starts_with(disk.mount_point()))
                .max_by_key(|disk| disk.mount_point().as_os_str().len())
                .map(|disk| i64::try_from(disk.available_space()).unwrap_or(i64::MAX));
            LibraryFolder {
                id: row.id,
                is_available: path.is_dir(),
                free_bytes,
                path: row.path,
            }
        })
        .collect())
}

#[tauri::command]
pub async fn add_library_folder(
    app: AppHandle,
    state: State<'_, AppState>,
    path: String,
) -> CommandResult<()> {
    let folder = PathBuf::from(&path);
    if !folder.is_absolute() {
        return Err(CommandError::new(
            ErrorCode::InvalidInput,
            "the folder path must be absolute",
        ));
    }
    std::fs::create_dir_all(&folder)?;
    let canonical = folder.canonicalize()?.display().to_string();
    let now = db::now_seconds();
    sqlx::query!(
        "INSERT OR IGNORE INTO library_folders (path, added_at) VALUES (?, ?)",
        canonical,
        now
    )
    .execute(&state.pool)
    .await?;
    import::allow_artwork_folder(&app, Path::new(&canonical));
    Ok(())
}

#[tauri::command]
pub async fn remove_library_folder(
    app: AppHandle,
    state: State<'_, AppState>,
    folder_id: i64,
) -> CommandResult<()> {
    let path = sqlx::query_scalar!("SELECT path FROM library_folders WHERE id = ?", folder_id)
        .fetch_optional(&state.pool)
        .await?
        .ok_or_else(|| CommandError::not_found("library folder"))?;
    sqlx::query!("DELETE FROM library_folders WHERE id = ?", folder_id)
        .execute(&state.pool)
        .await?;
    // Games stay in the library, marked as not installed: the files are untouched.
    library::merge_scan(
        &state.pool,
        Store::Manual,
        library::Scope::Folder(Path::new(&path)),
        &[],
    )
    .await?;
    let _ = app.emit(LIBRARY_CHANGED_EVENT, ());
    Ok(())
}

#[tauri::command]
pub fn list_platform_folder_presets() -> Vec<PlatformFolderPreset> {
    platform_folders::presets()
}

#[tauri::command]
pub async fn create_platform_folders(
    state: State<'_, AppState>,
    folder_id: i64,
    platforms: Vec<Platform>,
    with_formats: bool,
) -> CommandResult<PlatformFoldersReport> {
    if platforms.is_empty() {
        return Err(CommandError::new(
            ErrorCode::InvalidInput,
            "no platform chosen",
        ));
    }
    if let Some(platform) = platforms
        .iter()
        .find(|platform| !platform_folders::is_preset(**platform))
    {
        return Err(CommandError::new(
            ErrorCode::InvalidInput,
            format!("{platform:?} has no platform folder"),
        ));
    }
    // The path comes from the database, never from the UI.
    let path = sqlx::query_scalar!("SELECT path FROM library_folders WHERE id = ?", folder_id)
        .fetch_optional(&state.pool)
        .await?
        .ok_or_else(|| CommandError::not_found("library folder"))?;
    let root = PathBuf::from(path);
    Ok(tokio::task::spawn_blocking(move || {
        platform_folders::create(&root, &platforms, with_formats)
    })
    .await??)
}

#[tauri::command]
pub async fn depot_status(state: State<'_, AppState>) -> CommandResult<crate::depot::DepotStatus> {
    crate::depot::status(&state.pool, &state.profile_id()).await
}

#[tauri::command]
pub async fn link_depot(
    app: AppHandle,
    state: State<'_, AppState>,
    link: String,
) -> CommandResult<crate::depot::DepotStatus> {
    profiles::ensure_not_child(&state).await?;
    let status = crate::depot::link(&state, &link).await?;
    state.live_restart.notify_one();
    state.lan.wake.notify_one();
    state.social.wake.notify_one();
    let _sync = state.depot_sync_lock.lock().await;
    if let Err(error) = crate::depot::sync_catalog(&state).await {
        tracing::warn!(?error, "linked, but the first Depot sync failed");
    }
    import::reindex(&state).await?;
    let _ = app.emit(LIBRARY_CHANGED_EVENT, ());
    Ok(status)
}

#[tauri::command]
pub async fn unlink_depot(app: AppHandle, state: State<'_, AppState>) -> CommandResult<()> {
    profiles::ensure_not_child(&state).await?;
    crate::depot::unlink(&state).await?;
    state.live_restart.notify_one();
    state.lan.wake.notify_one();
    state.social.wake.notify_one();
    import::reindex(&state).await?;
    let _ = app.emit(LIBRARY_CHANGED_EVENT, ());
    Ok(())
}

/// The requests this profile's Depot user follows.
#[tauri::command]
pub async fn depot_requests(
    state: State<'_, AppState>,
) -> CommandResult<Vec<patina_core::requests::DepotRequest>> {
    crate::depot::client(&state).await?.requests().await
}

/// The library game a Depot game became, and whether it is installed, so a
/// ready request opens it in place of offering Install again.
#[derive(Debug, Clone, serde::Serialize, ts_rs::TS)]
#[ts(export)]
pub struct DepotGameInLibrary {
    pub game_id: String,
    pub is_installed: bool,
}

#[tauri::command]
pub async fn depot_game_in_library(
    state: State<'_, AppState>,
    depot_game_id: String,
) -> CommandResult<Option<DepotGameInLibrary>> {
    let store = patina_core::game::Store::Depot.id();
    let row = sqlx::query!(
        r#"SELECT game_id, is_installed AS "is_installed: bool" FROM game_sources
           WHERE store = ? AND external_id = ? ORDER BY is_installed DESC LIMIT 1"#,
        store,
        depot_game_id
    )
    .fetch_optional(&state.pool)
    .await?;
    Ok(row.map(|row| DepotGameInLibrary {
        game_id: row.game_id,
        is_installed: row.is_installed,
    }))
}

#[tauri::command]
pub async fn create_depot_request(
    state: State<'_, AppState>,
    request: patina_core::requests::CreateRequest,
) -> CommandResult<patina_core::requests::DepotRequest> {
    crate::depot::client(&state)
        .await?
        .create_request(&request)
        .await
}

#[tauri::command]
pub async fn depot_open_request(
    state: State<'_, AppState>,
    catalog_key: String,
) -> CommandResult<Option<patina_core::requests::OpenRequest>> {
    crate::depot::client(&state)
        .await?
        .open_request(&catalog_key)
        .await
}

#[tauri::command]
pub async fn withdraw_depot_request(
    state: State<'_, AppState>,
    request_id: i64,
) -> CommandResult<()> {
    crate::depot::client(&state)
        .await?
        .withdraw_request(request_id)
        .await
}

#[tauri::command]
pub async fn sync_depot(app: AppHandle, state: State<'_, AppState>) -> CommandResult<u32> {
    let _sync = state.depot_sync_lock.lock().await;
    let count = crate::sync_depot_now(&app).await?;
    Ok(u32::try_from(count).unwrap_or(u32::MAX))
}

#[tauri::command]
pub async fn list_notifications(
    state: State<'_, AppState>,
) -> CommandResult<Vec<crate::notifications::Notification>> {
    crate::notifications::list(&state.pool, &state.profile_id()).await
}

#[tauri::command]
pub async fn mark_notifications_read(state: State<'_, AppState>) -> CommandResult<()> {
    crate::notifications::mark_all_read(&state.pool, &state.profile_id()).await
}

#[tauri::command]
pub async fn clear_notifications(state: State<'_, AppState>) -> CommandResult<()> {
    crate::notifications::clear(&state.pool, &state.profile_id()).await
}

#[tauri::command]
pub async fn list_downloads(
    state: State<'_, AppState>,
) -> CommandResult<Vec<crate::downloads::DownloadItem>> {
    crate::downloads::list(&state.pool, &state.profile_id()).await
}

#[tauri::command]
pub async fn start_download(
    app: AppHandle,
    state: State<'_, AppState>,
    depot_game_id: String,
    library_folder_id: Option<i64>,
    is_background: bool,
) -> CommandResult<crate::downloads::DownloadItem> {
    let item =
        crate::downloads::enqueue(&state, &depot_game_id, library_folder_id, is_background).await?;
    let _ = app.emit(crate::downloads::CHANGED_EVENT, ());
    Ok(item)
}

/// Every build of a Depot game the key may download, newest first.
#[tauri::command]
pub async fn list_depot_builds(
    state: State<'_, AppState>,
    depot_game_id: String,
) -> CommandResult<Vec<patina_core::api::DepotBuild>> {
    Ok(crate::depot::client(&state)
        .await?
        .game(&depot_game_id)
        .await?
        .builds)
}

/// Installs one Depot build beside the game's main copy.
#[tauri::command]
pub async fn install_depot_version(
    app: AppHandle,
    state: State<'_, AppState>,
    depot_game_id: String,
    build_id: String,
    library_folder_id: Option<i64>,
) -> CommandResult<crate::downloads::DownloadItem> {
    let item =
        crate::downloads::enqueue_version(&state, &depot_game_id, &build_id, library_folder_id)
            .await?;
    let _ = app.emit(crate::downloads::CHANGED_EVENT, ());
    Ok(item)
}

/// Downloads the newest Depot build of an installed game over it.
#[tauri::command]
pub async fn update_game(
    app: AppHandle,
    state: State<'_, AppState>,
    game_id: String,
) -> CommandResult<crate::downloads::DownloadItem> {
    let (depot_game_id, installed) =
        crate::updates::installed_depot_copy(&state.pool, &game_id).await?;
    let item = crate::downloads::enqueue_update(&state, &depot_game_id, installed, false).await?;
    let _ = app.emit(crate::downloads::CHANGED_EVENT, ());
    Ok(item)
}

#[tauri::command]
pub async fn pause_download(
    app: AppHandle,
    state: State<'_, AppState>,
    download_id: i64,
) -> CommandResult<()> {
    crate::downloads::pause(&state, download_id).await?;
    let _ = app.emit(crate::downloads::CHANGED_EVENT, ());
    Ok(())
}

#[tauri::command]
pub async fn resume_download(
    app: AppHandle,
    state: State<'_, AppState>,
    download_id: i64,
) -> CommandResult<()> {
    crate::downloads::resume(&state, download_id).await?;
    let _ = app.emit(crate::downloads::CHANGED_EVENT, ());
    Ok(())
}

#[tauri::command]
pub async fn cancel_download(
    app: AppHandle,
    state: State<'_, AppState>,
    download_id: i64,
) -> CommandResult<()> {
    crate::downloads::cancel(&state, download_id).await?;
    let _ = app.emit(crate::downloads::CHANGED_EVENT, ());
    Ok(())
}

#[tauri::command]
pub async fn move_download(
    app: AppHandle,
    state: State<'_, AppState>,
    download_id: i64,
    is_earlier: bool,
) -> CommandResult<()> {
    crate::downloads::move_in_queue(&state, download_id, is_earlier).await?;
    let _ = app.emit(crate::downloads::CHANGED_EVENT, ());
    Ok(())
}

#[tauri::command]
pub async fn clear_downloads(app: AppHandle, state: State<'_, AppState>) -> CommandResult<()> {
    crate::downloads::clear_finished(&state).await?;
    let _ = app.emit(crate::downloads::CHANGED_EVENT, ());
    Ok(())
}

/// What a PC game needs before its first launch, if anything.
#[tauri::command]
pub async fn get_setup_plan(
    state: State<'_, AppState>,
    game_id: String,
) -> CommandResult<Option<crate::setup::SetupPlan>> {
    crate::setup::plan(&state, &game_id).await
}

/// Runs one step of the game's current plan, chosen by its position, so the
/// UI can never run a program that is not in the plan.
#[tauri::command]
pub async fn run_setup_step(
    state: State<'_, AppState>,
    game_id: String,
    step_index: usize,
) -> CommandResult<()> {
    let _work = state.restart_gate.enter()?;
    let plan = crate::setup::plan(&state, &game_id)
        .await?
        .ok_or_else(|| CommandError::new(ErrorCode::InvalidInput, "nothing to set up"))?;
    let step = plan
        .steps
        .get(step_index)
        .ok_or_else(|| CommandError::not_found("setup step"))?;
    crate::setup::run_step(&state, &game_id, step).await
}

/// Ends setup. `completed` lists step positions; with `report`, those steps
/// go to the Depot owner.
#[tauri::command]
pub async fn finish_setup(
    state: State<'_, AppState>,
    game_id: String,
    completed: Vec<usize>,
    report: bool,
) -> CommandResult<()> {
    let steps = match crate::setup::plan(&state, &game_id).await? {
        Some(plan) if plan.can_report => completed
            .iter()
            .filter_map(|index| plan.steps.get(*index).cloned())
            .collect(),
        _ => Vec::new(),
    };
    crate::setup::finish(&state, &game_id, steps, report).await
}

/// The Depot link that opened Patina, once: the UI asks to confirm it.
#[tauri::command]
pub fn take_pending_depot_link(state: State<'_, AppState>) -> Option<String> {
    state
        .pending_depot_link
        .lock()
        .expect("link lock is never poisoned")
        .take()
}

/// The UI's time zone, for the download window.
#[tauri::command]
pub fn report_utc_offset(state: State<'_, AppState>, minutes: i32) {
    const MAX_OFFSET_MINUTES: i32 = 14 * 60;
    state.downloads.utc_offset_minutes.store(
        minutes.clamp(-MAX_OFFSET_MINUTES, MAX_OFFSET_MINUTES),
        Ordering::Relaxed,
    );
    state.downloads.wake.notify_one();
}

#[tauri::command]
pub async fn launch_game(app: AppHandle, game_id: String) -> CommandResult<()> {
    crate::launch::launch_game(&app, &game_id).await
}

#[tauri::command]
pub async fn install_from_store(app: AppHandle, game_id: String) -> CommandResult<()> {
    crate::launch::install_from_store(&app, &game_id).await
}

#[tauri::command]
pub fn stop_game(app: AppHandle, game_id: String) -> CommandResult<()> {
    crate::launch::quit_game(&app, &game_id, false)
}

#[tauri::command]
pub async fn save_launch_options(
    state: State<'_, AppState>,
    game_id: String,
    options: LaunchOptions,
) -> CommandResult<()> {
    for key in options.environment.keys() {
        let is_valid = !key.is_empty()
            && key
                .chars()
                .all(|character| character.is_ascii_alphanumeric() || character == '_');
        if !is_valid {
            return Err(CommandError::new(
                ErrorCode::InvalidInput,
                "environment variable names use letters, digits and _",
            ));
        }
    }
    library::save_launch_options(&state.pool, &game_id, &options).await
}

#[tauri::command]
pub async fn list_runners(state: State<'_, AppState>) -> CommandResult<Vec<RunnerInfo>> {
    let runners_dir = state.paths.runners_dir.clone();
    let runners = tokio::task::spawn_blocking(move || {
        let steam = patina_importers::steam::SteamSource::detect();
        let libraries = steam
            .as_ref()
            .and_then(|steam| steam.library_paths().ok())
            .unwrap_or_default();
        let mut runners = crate::runners::find_proton_builds(
            steam.as_ref().map(|steam| steam.root()),
            &libraries,
            &runners_dir,
        );
        runners.extend(crate::runners::find_wine());
        runners
    })
    .await?;
    Ok(runners)
}

#[tauri::command]
pub async fn install_proton_ge(
    app: AppHandle,
    state: State<'_, AppState>,
) -> CommandResult<RunnerInfo> {
    let _work = state.restart_gate.enter()?;
    let reporter = crate::tasks::TaskReporter::start(
        &app,
        crate::tasks::TaskKind::Runner,
        "proton-ge",
        "GE-Proton",
    );
    let result = crate::runners::install_proton_ge(
        &state.http,
        &state.paths.runners_dir,
        |received, total| {
            reporter.downloading(received, total);
            let _ = app.emit(PROTON_PROGRESS_EVENT, (received, total));
        },
    )
    .await;
    reporter.finish(result)
}

#[tauri::command]
pub async fn get_protondb(
    state: State<'_, AppState>,
    game_id: String,
) -> CommandResult<Option<ProtonDbSummary>> {
    let app_id = sqlx::query_scalar!(
        "SELECT external_id FROM game_sources WHERE game_id = ? AND store = 'steam' LIMIT 1",
        game_id
    )
    .fetch_optional(&state.pool)
    .await?;
    let Some(app_id) = app_id.and_then(|id| id.parse::<u32>().ok()) else {
        return Ok(None);
    };
    crate::protondb::summary(&state.pool, &state.http, app_id).await
}

#[tauri::command]
pub async fn create_shortcut(
    state: State<'_, AppState>,
    game_id: String,
) -> CommandResult<Vec<String>> {
    let game = sqlx::query!("SELECT title, cover_path FROM games WHERE id = ?", game_id)
        .fetch_optional(&state.pool)
        .await?
        .ok_or_else(|| CommandError::not_found("game"))?;
    let icon = game.cover_path.map(PathBuf::from);
    let paths = crate::shortcuts::create(&game_id, &game.title, icon.as_deref())?;
    Ok(paths
        .into_iter()
        .map(|path| path.display().to_string())
        .collect())
}

#[tauri::command]
pub async fn scan_system() -> CommandResult<SystemScan> {
    Ok(tokio::task::spawn_blocking(crate::system::scan).await?)
}

#[tauri::command]
pub async fn complete_onboarding(
    app: AppHandle,
    state: State<'_, AppState>,
    library_path: Option<String>,
) -> CommandResult<ImportReport> {
    if let Some(path) = library_path {
        add_library_folder(app.clone(), state.clone(), path).await?;
    }
    let mut settings = db::load_settings(&state.pool).await?;
    settings.is_onboarded = true;
    db::save_settings(&state.pool, &settings).await?;
    apply_autostart(&app, settings.start_with_os);
    import_library(app).await
}

async fn list_profiles(state: &AppState) -> CommandResult<Vec<Profile>> {
    profiles::list(&state.pool).await
}

#[tauri::command]
pub async fn create_profile(state: State<'_, AppState>, name: String) -> CommandResult<Profile> {
    profiles::ensure_not_child(&state).await?;
    let name = profiles::validate_name(&name)?;
    let id = db::create_profile(&state.pool, &name).await?;
    Ok(Profile {
        id,
        name,
        age_limit: None,
        is_child: false,
        has_pin: false,
    })
}

#[tauri::command]
pub async fn rename_profile(
    state: State<'_, AppState>,
    profile_id: String,
    name: String,
) -> CommandResult<()> {
    profiles::ensure_not_child(&state).await?;
    let name = profiles::validate_name(&name)?;
    let updated = sqlx::query!(
        "UPDATE profiles SET name = ? WHERE id = ?",
        name,
        profile_id
    )
    .execute(&state.pool)
    .await?;
    if updated.rows_affected() == 0 {
        return Err(CommandError::not_found("profile"));
    }
    Ok(())
}

#[tauri::command]
pub async fn switch_profile(
    app: AppHandle,
    state: State<'_, AppState>,
    profile_id: String,
    pin: Option<String>,
) -> CommandResult<()> {
    let exists = sqlx::query_scalar!("SELECT count(*) FROM profiles WHERE id = ?", profile_id)
        .fetch_one(&state.pool)
        .await?
        > 0;
    if !exists {
        return Err(CommandError::not_found("profile"));
    }
    profiles::authorize_switch(&state, &profile_id, pin).await?;
    db::set_active_profile(&state.pool, &profile_id).await?;
    *state
        .profile_id
        .write()
        .expect("profile lock is never poisoned") = profile_id;
    state.live_restart.notify_one();
    state.lan.wake.notify_one();
    state.social.wake.notify_one();
    let _ = app.emit(LIBRARY_CHANGED_EVENT, ());
    let _ = crate::tray::refresh(&app).await;
    Ok(())
}

#[tauri::command]
pub async fn delete_profile(state: State<'_, AppState>, profile_id: String) -> CommandResult<()> {
    profiles::ensure_not_child(&state).await?;
    if profile_id == state.profile_id() {
        return Err(CommandError::new(
            ErrorCode::InvalidInput,
            "switch to another profile before deleting this one",
        ));
    }
    sqlx::query!("DELETE FROM profiles WHERE id = ?", profile_id)
        .execute(&state.pool)
        .await?;
    Ok(())
}

#[tauri::command]
pub async fn set_profile_limits(
    app: AppHandle,
    state: State<'_, AppState>,
    profile_id: String,
    limits: ProfileLimits,
) -> CommandResult<()> {
    profiles::set_limits(&state, &profile_id, limits).await?;
    let _ = app.emit(LIBRARY_CHANGED_EVENT, ());
    Ok(())
}

#[tauri::command]
pub async fn set_profile_pin(
    state: State<'_, AppState>,
    profile_id: String,
    pin: Option<String>,
) -> CommandResult<()> {
    profiles::set_pin(&state, &profile_id, pin).await
}

#[tauri::command]
pub async fn list_emulators(state: State<'_, AppState>) -> CommandResult<Vec<PlatformEmulators>> {
    let settings = db::load_settings(&state.pool).await?;
    let paths = state.paths.clone();
    Ok(tokio::task::spawn_blocking(move || emulators::list(&settings, &paths)).await?)
}

#[tauri::command]
pub async fn install_emulator(
    app: AppHandle,
    emulator_id: String,
) -> CommandResult<EmulatorStatus> {
    let _work = app.state::<AppState>().restart_gate.enter()?;
    let emulator = emulators::find(&emulator_id)?;
    emulators::install_latest(&app, emulator).await
}

#[tauri::command]
pub async fn uninstall_emulator(
    state: State<'_, AppState>,
    emulator_id: String,
) -> CommandResult<EmulatorStatus> {
    let _work = state.restart_gate.enter()?;
    let emulator = emulators::find(&emulator_id)?;
    emulators::uninstall(&state.paths, emulator).await
}

#[tauri::command]
pub async fn depot_system_files(
    state: State<'_, AppState>,
) -> CommandResult<depot_system::DepotSystemFiles> {
    depot_system::available(&state).await
}

#[tauri::command]
pub async fn install_system_file_from_depot(
    state: State<'_, AppState>,
    emulator_id: String,
    kind: SystemFileKind,
) -> CommandResult<EmulatorStatus> {
    let _work = state.restart_gate.enter()?;
    let emulator = emulators::find(&emulator_id)?;
    depot_system::install(&state, emulator, kind).await
}

#[tauri::command]
pub async fn import_system_file(
    state: State<'_, AppState>,
    emulator_id: String,
    kind: SystemFileKind,
    path: String,
) -> CommandResult<EmulatorStatus> {
    let _work = state.restart_gate.enter()?;
    let emulator = emulators::find(&emulator_id)?;
    let source = PathBuf::from(path);
    if !source.exists() {
        return Err(CommandError::not_found("file"));
    }
    emulators::import_system_file(&state.paths, emulator, kind, source).await
}

#[tauri::command]
pub async fn list_dats(state: State<'_, AppState>) -> CommandResult<Vec<DatFile>> {
    identify::list_dats(&state.pool).await
}

#[tauri::command]
pub async fn import_dat(
    app: AppHandle,
    state: State<'_, AppState>,
    path: String,
) -> CommandResult<Vec<DatFile>> {
    let dats = identify::import_dat(&state.pool, PathBuf::from(path)).await?;
    import::start_background_pass(&app);
    Ok(dats)
}

#[tauri::command]
pub async fn remove_dat(state: State<'_, AppState>, id: i64) -> CommandResult<Vec<DatFile>> {
    identify::remove_dat(&state.pool, id).await
}

#[tauri::command]
pub async fn get_accounts(state: State<'_, AppState>) -> CommandResult<crate::accounts::Accounts> {
    crate::accounts::overview(&state).await
}

/// Signs in on Steam's page in the browser; the library then gains the
/// account's games.
#[tauri::command]
pub async fn steam_sign_in(app: AppHandle) -> CommandResult<crate::accounts::Accounts> {
    crate::profiles::ensure_not_child(&app.state::<AppState>()).await?;
    crate::accounts::steam_sign_in(&app).await?;
    let importing = app.clone();
    tauri::async_runtime::spawn(async move {
        if let Err(error) = import::import_all(&importing).await {
            tracing::warn!(?error, "could not import after the Steam sign-in");
        }
    });
    crate::accounts::overview(&app.state::<AppState>()).await
}

#[tauri::command]
pub async fn steam_sign_out(
    state: State<'_, AppState>,
) -> CommandResult<crate::accounts::Accounts> {
    crate::profiles::ensure_not_child(&state).await?;
    crate::accounts::steam_sign_out(&state).await?;
    crate::accounts::overview(&state).await
}

#[tauri::command]
pub async fn set_retroachievements_user(
    state: State<'_, AppState>,
    user: String,
) -> CommandResult<crate::accounts::Accounts> {
    crate::profiles::ensure_not_child(&state).await?;
    crate::accounts::set_retro_user(&state, &user).await?;
    crate::accounts::overview(&state).await
}

#[tauri::command]
pub async fn remove_retroachievements_user(
    state: State<'_, AppState>,
) -> CommandResult<crate::accounts::Accounts> {
    crate::profiles::ensure_not_child(&state).await?;
    crate::accounts::remove_retro_user().await?;
    crate::accounts::overview(&state).await
}

#[tauri::command]
pub async fn get_secret_status() -> CommandResult<SecretStatus> {
    Ok(tokio::task::spawn_blocking(secrets::status).await?)
}

#[tauri::command]
pub async fn set_secret(
    app: AppHandle,
    secret: Secret,
    value: String,
) -> CommandResult<SecretStatus> {
    tokio::task::spawn_blocking(move || secrets::set(secret, &value)).await??;
    // New keys can fill in what earlier passes could not; the OBS password
    // has nothing to do with metadata.
    if secret != Secret::ObsPassword {
        reset_metadata_checks(&app).await?;
        import::start_background_pass(&app);
    }
    Ok(tokio::task::spawn_blocking(secrets::status).await?)
}

#[tauri::command]
pub async fn remove_secret(secret: Secret) -> CommandResult<SecretStatus> {
    tokio::task::spawn_blocking(move || secrets::delete(secret)).await??;
    Ok(tokio::task::spawn_blocking(secrets::status).await?)
}

#[tauri::command]
pub async fn refresh_metadata(app: AppHandle) -> CommandResult<()> {
    crate::sources::forget_depots();
    reset_metadata_checks(&app).await?;
    import::start_background_pass(&app);
    Ok(())
}

async fn reset_metadata_checks(app: &AppHandle) -> CommandResult<()> {
    let state = app.state::<AppState>();
    sqlx::query!("UPDATE games SET metadata_checked_at = NULL")
        .execute(&state.pool)
        .await?;
    Ok(())
}

#[tauri::command]
pub async fn plan_reorganization(state: State<'_, AppState>) -> CommandResult<ReorganizePlan> {
    reorganize::plan(&state.pool).await
}

#[tauri::command]
pub async fn apply_reorganization(
    app: AppHandle,
    state: State<'_, AppState>,
    source_ids: Vec<i64>,
    mode: TransferMode,
) -> CommandResult<ReorganizeReport> {
    let _work = state.restart_gate.enter()?;
    let _guard = state.import_lock.lock().await;
    let report = reorganize::apply(&state.pool, &state.paths.data_dir, source_ids, mode).await?;
    let _ = app.emit(LIBRARY_CHANGED_EVENT, ());
    Ok(report)
}

#[tauri::command]
pub async fn get_reorganization_undo(
    state: State<'_, AppState>,
) -> CommandResult<Option<UndoSummary>> {
    let data_dir = state.paths.data_dir.clone();
    Ok(tokio::task::spawn_blocking(move || reorganize::latest_undo(&data_dir)).await?)
}

#[tauri::command]
pub async fn undo_reorganization(
    app: AppHandle,
    state: State<'_, AppState>,
) -> CommandResult<ReorganizeReport> {
    let _work = state.restart_gate.enter()?;
    let _guard = state.import_lock.lock().await;
    let report = reorganize::undo_latest(&state.pool, &state.paths.data_dir).await?;
    let _ = app.emit(LIBRARY_CHANGED_EVENT, ());
    Ok(report)
}

#[tauri::command]
pub async fn get_discover(
    state: State<'_, AppState>,
    filters: Option<DiscoverFilters>,
) -> CommandResult<DiscoverFeed> {
    discover::feed(
        &state.pool,
        &state.profile_id(),
        filters.unwrap_or_default(),
    )
    .await
}

/// `is_forced` asks the stores again; without it, only for what is out of
/// date. Discover does that when it opens and not with each reading of the
/// feed: a refresh changes the feed, which is then read again.
#[tauri::command]
pub async fn refresh_catalog(app: AppHandle, is_forced: bool) -> CommandResult<()> {
    tauri::async_runtime::spawn(async move {
        if let Err(error) = catalog::refresh(&app, is_forced).await {
            tracing::warn!(?error, "catalog refresh failed");
        }
    });
    Ok(())
}

#[tauri::command]
pub async fn get_catalog_game(
    state: State<'_, AppState>,
    catalog_id: String,
) -> CommandResult<CatalogGameDetail> {
    discover::catalog_game(&state.pool, &state.profile_id(), &catalog_id).await
}

/// Home shows this many.
const RECENT_UNLOCKS: usize = 6;

#[tauri::command]
pub async fn get_recent_unlocks(
    state: State<'_, AppState>,
) -> CommandResult<Vec<crate::achievements::RecentUnlock>> {
    crate::achievements::recent_unlocks(&state, RECENT_UNLOCKS).await
}

#[tauri::command]
pub async fn get_store_media(
    state: State<'_, AppState>,
    catalog_id: String,
    wanted: crate::store_media::MediaUse,
) -> CommandResult<crate::store_media::StoreMediaPaths> {
    crate::store_media::media(&state, &catalog_id, wanted).await
}

#[tauri::command]
pub async fn set_wishlisted(
    state: State<'_, AppState>,
    catalog_id: String,
    is_wishlisted: bool,
) -> CommandResult<()> {
    discover::set_wishlisted(&state.pool, &state.profile_id(), &catalog_id, is_wishlisted).await
}

#[tauri::command]
pub async fn get_wishlist(state: State<'_, AppState>) -> CommandResult<Vec<DiscoverItem>> {
    discover::wishlist(&state.pool, &state.profile_id()).await
}

#[tauri::command]
pub async fn get_calendar(state: State<'_, AppState>) -> CommandResult<Vec<CalendarEntry>> {
    discover::calendar(&state.pool, &state.profile_id()).await
}

#[tauri::command]
pub async fn get_taste(state: State<'_, AppState>) -> CommandResult<TasteView> {
    discover::taste(&state.pool, &state.profile_id()).await
}

#[tauri::command]
pub async fn set_taste_weight(
    state: State<'_, AppState>,
    feature: Feature,
    weight: Option<f64>,
) -> CommandResult<()> {
    discover::set_adjustment(&state.pool, &state.profile_id(), &feature, weight).await
}

#[tauri::command]
pub async fn set_favourite(
    state: State<'_, AppState>,
    change: FavouriteChange,
) -> CommandResult<()> {
    discover::set_favourite(&state.pool, &state.profile_id(), &change).await
}

#[tauri::command]
pub async fn get_favourite_candidates(
    state: State<'_, AppState>,
) -> CommandResult<Vec<DiscoverItem>> {
    discover::favourite_candidates(&state.pool, &state.profile_id()).await
}

#[tauri::command]
pub async fn set_completion(
    app: AppHandle,
    state: State<'_, AppState>,
    game_id: String,
    completion: Option<Completion>,
) -> CommandResult<()> {
    discover::set_completion(&state.pool, &state.profile_id(), &game_id, completion).await?;
    let _ = app.emit(LIBRARY_CHANGED_EVENT, ());
    Ok(())
}

#[tauri::command]
pub async fn get_completion(
    state: State<'_, AppState>,
    game_id: String,
) -> CommandResult<Option<Completion>> {
    discover::completion_of(&state.pool, &state.profile_id(), &game_id).await
}

#[tauri::command]
pub async fn get_library_stats(
    state: State<'_, AppState>,
    utc_offset_minutes: i32,
) -> CommandResult<crate::stats::LibraryStats> {
    crate::stats::library_stats(&state.pool, &state.profile_id(), utc_offset_minutes).await
}

#[tauri::command]
pub async fn get_game_history(
    state: State<'_, AppState>,
    game_id: String,
    utc_offset_minutes: i32,
) -> CommandResult<Vec<crate::stats::MonthTime>> {
    crate::stats::game_history(
        &state.pool,
        &state.profile_id(),
        &game_id,
        utc_offset_minutes,
    )
    .await
}

#[tauri::command]
pub async fn set_feedback(
    app: AppHandle,
    state: State<'_, AppState>,
    item_key: String,
    feedback: Option<Feedback>,
) -> CommandResult<()> {
    discover::set_feedback(&state.pool, &state.profile_id(), &item_key, feedback).await?;
    let _ = app.emit(crate::catalog::CATALOG_CHANGED_EVENT, true);
    Ok(())
}

#[tauri::command]
pub async fn get_feedback(
    state: State<'_, AppState>,
    item_key: String,
) -> CommandResult<Option<Feedback>> {
    discover::feedback_of(&state.pool, &state.profile_id(), &item_key).await
}

#[tauri::command]
pub async fn get_saves(
    app: AppHandle,
    game_id: String,
) -> CommandResult<crate::saves::SavesOverview> {
    crate::saves::overview(&app, &game_id).await
}

/// Snapshots the saves now. `None` when the game has no save files yet.
#[tauri::command]
pub async fn back_up_saves(
    app: AppHandle,
    game_id: String,
) -> CommandResult<Option<crate::saves::SaveEntry>> {
    crate::saves::back_up(&app, &game_id, crate::saves::Reason::Manual).await
}

/// Restores a snapshot and returns how many files it wrote.
#[tauri::command]
pub async fn restore_saves(
    app: AppHandle,
    game_id: String,
    snapshot_id: String,
    is_local: bool,
) -> CommandResult<usize> {
    crate::saves::restore(&app, &game_id, &snapshot_id, is_local).await
}

/// Milestones and the store's achievement list. `is_refresh` asks the
/// store again even when the saved list is recent.
#[tauri::command]
pub async fn get_achievements(
    app: AppHandle,
    game_id: String,
    is_refresh: bool,
) -> CommandResult<crate::achievements::AchievementsOverview> {
    crate::achievements::overview(&app, &game_id, is_refresh).await
}

#[tauri::command]
pub async fn set_self_reported_achievement(
    app: AppHandle,
    game_id: String,
    api_name: String,
    is_unlocked: bool,
) -> CommandResult<()> {
    crate::achievements::set_self_reported(&app, &game_id, &api_name, is_unlocked).await
}

#[tauri::command]
pub fn get_big_picture(app: AppHandle) -> crate::big_picture::BigPictureState {
    crate::big_picture::current(&app)
}

#[tauri::command]
pub fn set_big_picture(app: AppHandle, is_on: bool) -> crate::big_picture::BigPictureState {
    crate::big_picture::set(&app, is_on);
    crate::big_picture::current(&app)
}

#[tauri::command]
pub fn get_system_info(app: AppHandle) -> crate::session::SystemInfo {
    crate::session::system_info(&app)
}

#[tauri::command]
pub async fn power_action(
    app: AppHandle,
    action: crate::session::PowerAction,
) -> CommandResult<()> {
    crate::session::power(&app, action).await
}

#[tauri::command]
pub async fn install_session(app: AppHandle) -> CommandResult<crate::session::SessionStatus> {
    crate::session::install_session(&app).await
}

#[tauri::command]
pub async fn remove_session() -> CommandResult<crate::session::SessionStatus> {
    crate::session::remove_session().await
}

#[tauri::command]
pub fn add_to_app_menu(app: AppHandle) -> CommandResult<crate::session::SystemInfo> {
    crate::session::add_to_app_menu(&app)
}

#[tauri::command]
pub async fn get_people(state: State<'_, AppState>) -> CommandResult<patina_core::social::People> {
    crate::depot::client(&state).await?.people().await
}

#[tauri::command]
pub async fn get_person(
    state: State<'_, AppState>,
    user_id: i64,
) -> CommandResult<patina_core::social::PersonProfile> {
    crate::depot::client(&state).await?.profile(user_id).await
}

#[tauri::command]
pub async fn get_my_social_profile(
    state: State<'_, AppState>,
) -> CommandResult<patina_core::social::MyProfile> {
    crate::depot::client(&state).await?.my_profile().await
}

#[tauri::command]
pub async fn update_social_profile(
    state: State<'_, AppState>,
    update: patina_core::social::ProfileUpdate,
) -> CommandResult<()> {
    crate::depot::client(&state)
        .await?
        .update_profile(&update)
        .await
}

#[tauri::command]
pub async fn update_privacy(
    state: State<'_, AppState>,
    privacy: patina_core::social::PrivacySettings,
) -> CommandResult<()> {
    crate::depot::client(&state)
        .await?
        .update_privacy(&privacy)
        .await?;
    crate::discord::forget_checks(&state);
    state.social.wake.notify_one();
    Ok(())
}

/// Keeps a library game out of presence, the feed and stats on the Depot.
#[tauri::command]
pub async fn set_game_hidden(
    state: State<'_, AppState>,
    game_id: String,
    is_hidden: bool,
) -> CommandResult<()> {
    let game_key = sqlx::query_scalar!("SELECT merge_key FROM games WHERE id = ?", game_id)
        .fetch_optional(&state.pool)
        .await?
        .ok_or_else(|| CommandError::not_found("game"))?;
    crate::depot::client(&state)
        .await?
        .set_hidden_game(&patina_core::social::HiddenGameUpdate {
            game_key,
            is_hidden,
        })
        .await?;
    crate::discord::forget_checks(&state);
    state.social.wake.notify_one();
    Ok(())
}

#[tauri::command]
pub async fn add_friend(
    state: State<'_, AppState>,
    user_id: i64,
) -> CommandResult<patina_core::social::Friendship> {
    crate::depot::client(&state)
        .await?
        .add_friend(user_id)
        .await
}

#[tauri::command]
pub async fn remove_friend(state: State<'_, AppState>, user_id: i64) -> CommandResult<()> {
    crate::depot::client(&state)
        .await?
        .remove_friend(user_id)
        .await
}

/// The UI saw input; presence stays online rather than away.
#[tauri::command]
pub fn report_activity(state: State<'_, AppState>) {
    state.social.record_activity();
}

#[tauri::command]
pub async fn get_feed(
    state: State<'_, AppState>,
    before: Option<patina_core::feed::FeedCursor>,
) -> CommandResult<patina_core::feed::FeedPage> {
    crate::depot::client(&state).await?.feed(before).await
}

#[tauri::command]
pub async fn create_post(
    state: State<'_, AppState>,
    post: patina_core::feed::NewPost,
) -> CommandResult<patina_core::feed::Activity> {
    crate::depot::client(&state).await?.create_post(&post).await
}

#[tauri::command]
pub async fn remove_activity(state: State<'_, AppState>, activity_id: i64) -> CommandResult<()> {
    crate::depot::client(&state)
        .await?
        .remove_activity(activity_id)
        .await
}

#[tauri::command]
pub async fn react_to_activity(
    state: State<'_, AppState>,
    activity_id: i64,
    update: patina_core::feed::ReactionUpdate,
) -> CommandResult<()> {
    crate::depot::client(&state)
        .await?
        .react(activity_id, &update)
        .await
}

#[tauri::command]
pub async fn get_comments(
    state: State<'_, AppState>,
    activity_id: i64,
) -> CommandResult<Vec<patina_core::feed::Comment>> {
    crate::depot::client(&state)
        .await?
        .comments(activity_id)
        .await
}

#[tauri::command]
pub async fn add_comment(
    state: State<'_, AppState>,
    activity_id: i64,
    body: String,
) -> CommandResult<()> {
    crate::depot::client(&state)
        .await?
        .add_comment(activity_id, &patina_core::feed::NewComment { body })
        .await
}

#[tauri::command]
pub async fn delete_comment(state: State<'_, AppState>, comment_id: i64) -> CommandResult<()> {
    crate::depot::client(&state)
        .await?
        .delete_comment(comment_id)
        .await
}

#[tauri::command]
pub async fn get_reviews(
    state: State<'_, AppState>,
    game_key: String,
) -> CommandResult<patina_core::feed::GameReviews> {
    crate::depot::client(&state).await?.reviews(&game_key).await
}

#[tauri::command]
pub async fn save_review(
    state: State<'_, AppState>,
    review: patina_core::feed::ReviewUpdate,
) -> CommandResult<()> {
    crate::depot::client(&state)
        .await?
        .save_review(&review)
        .await
}

#[tauri::command]
pub async fn delete_review(state: State<'_, AppState>, game_key: String) -> CommandResult<()> {
    crate::depot::client(&state)
        .await?
        .delete_review(&game_key)
        .await
}

#[tauri::command]
pub async fn get_chat_status(
    state: State<'_, AppState>,
) -> CommandResult<patina_core::chat::ChatStatus> {
    crate::depot::client(&state).await?.chat_status().await
}

#[tauri::command]
pub async fn get_conversations(
    state: State<'_, AppState>,
) -> CommandResult<Vec<patina_core::chat::Conversation>> {
    crate::depot::client(&state).await?.conversations().await
}

#[tauri::command]
pub async fn get_conversation(
    state: State<'_, AppState>,
    user_id: i64,
    before_id: Option<i64>,
) -> CommandResult<patina_core::chat::ChatPage> {
    crate::depot::client(&state)
        .await?
        .conversation(user_id, before_id)
        .await
}

#[tauri::command]
pub async fn send_chat_message(
    state: State<'_, AppState>,
    user_id: i64,
    message: patina_core::chat::NewChatMessage,
) -> CommandResult<patina_core::chat::ChatMessage> {
    crate::depot::client(&state)
        .await?
        .send_message(user_id, &message)
        .await
}

/// Marks the conversation read on the Depot and its notification here.
#[tauri::command]
pub async fn mark_conversation_read(state: State<'_, AppState>, user_id: i64) -> CommandResult<()> {
    crate::depot::client(&state)
        .await?
        .mark_conversation_read(user_id)
        .await?;
    let profile_id = state.profile_id();
    crate::notifications::mark_chat_read(&state.pool, &profile_id, user_id).await
}

#[tauri::command]
pub async fn delete_chat_message(state: State<'_, AppState>, message_id: i64) -> CommandResult<()> {
    crate::depot::client(&state)
        .await?
        .delete_message(message_id)
        .await
}

#[tauri::command]
pub async fn report_chat_message(state: State<'_, AppState>, message_id: i64) -> CommandResult<()> {
    crate::depot::client(&state)
        .await?
        .report_message(message_id)
        .await
}

#[tauri::command]
pub async fn set_chat_blocked(
    state: State<'_, AppState>,
    user_id: i64,
    is_blocked: bool,
) -> CommandResult<()> {
    crate::depot::client(&state)
        .await?
        .set_blocked(user_id, is_blocked)
        .await
}

#[tauri::command]
pub async fn get_netplay_info(
    state: State<'_, AppState>,
    game_id: String,
) -> CommandResult<crate::netplay::NetplayInfo> {
    crate::netplay::info(&state, &game_id).await
}

#[tauri::command]
pub async fn host_netplay(
    app: AppHandle,
    game_id: String,
    host: patina_core::netplay::NetplayHost,
    friend_ids: Vec<i64>,
) -> CommandResult<()> {
    if !patina_core::netplay::is_valid_host(&host) {
        return Err(CommandError::new(
            ErrorCode::InvalidInput,
            "bad netplay address",
        ));
    }
    crate::netplay::host(&app, &game_id, host, friend_ids).await
}

#[tauri::command]
pub async fn invite_friends(
    state: State<'_, AppState>,
    game_id: String,
    friend_ids: Vec<i64>,
) -> CommandResult<()> {
    crate::netplay::invite(&state, &game_id, friend_ids).await
}

#[tauri::command]
pub async fn get_invites(
    state: State<'_, AppState>,
) -> CommandResult<Vec<patina_core::netplay::GameInvite>> {
    crate::depot::client(&state).await?.invites().await
}

#[tauri::command]
pub async fn accept_invite(app: AppHandle, invite_id: i64) -> CommandResult<()> {
    crate::netplay::accept(&app, invite_id).await
}

#[tauri::command]
pub async fn decline_invite(state: State<'_, AppState>, invite_id: i64) -> CommandResult<()> {
    crate::depot::client(&state)
        .await?
        .close_invite(invite_id)
        .await
}

/// Whether the Depot at `url` offers Discord sign-in, before any key.
#[tauri::command]
pub async fn get_discord_login(state: State<'_, AppState>, url: String) -> CommandResult<bool> {
    crate::discord_login::is_available(&state, &url).await
}

#[tauri::command]
pub async fn start_discord_login(app: AppHandle, url: String) -> CommandResult<()> {
    crate::discord_login::start(&app, &url).await
}

/// This device's Depot download allowance and what it used, when the owner set one.
#[tauri::command]
pub async fn get_depot_quota(
    state: State<'_, AppState>,
) -> CommandResult<Option<patina_core::api::QuotaUsage>> {
    Ok(crate::depot::client(&state).await?.me().await?.quota)
}

#[tauri::command]
pub async fn check_app_update(
    app: AppHandle,
) -> CommandResult<crate::self_update::AppUpdateStatus> {
    crate::self_update::check(&app).await
}

/// How Patina's own update goes, for a window that opened in the middle.
#[tauri::command]
pub fn get_app_update(state: State<'_, AppState>) -> crate::self_update::AppUpdateStatus {
    state.app_update.status()
}

/// Installs the update in the background and restarts Patina.
#[tauri::command]
pub fn install_app_update(
    app: AppHandle,
    waits_for_game: bool,
) -> crate::self_update::AppUpdateStatus {
    crate::self_update::start_install(&app, waits_for_game)
}

/// Downloads Patina again when its own file is gone or broken.
#[tauri::command]
pub fn repair_app(app: AppHandle) -> crate::self_update::AppUpdateStatus {
    crate::self_update::start_repair(&app)
}

#[tauri::command]
pub fn cancel_app_update(app: AppHandle) -> crate::self_update::AppUpdateStatus {
    crate::self_update::cancel(&app)
}

#[tauri::command]
pub async fn dismiss_app_update(
    app: AppHandle,
) -> CommandResult<crate::self_update::AppUpdateStatus> {
    crate::self_update::dismiss(&app).await
}

#[tauri::command]
pub fn show_app_update(app: AppHandle) -> crate::self_update::AppUpdateStatus {
    crate::self_update::show_prompt(&app)
}

#[tauri::command]
pub fn open_app_update_log(app: AppHandle) -> CommandResult<()> {
    crate::self_update::open_log(&app)
}

/// The main window has loaded and answers, which ends a new version's trial.
#[tauri::command]
pub fn confirm_app_started() {
    tauri::async_runtime::spawn(crate::update_guard::window_works());
}

async fn game_after_edit(state: &AppState, game_id: &str) -> CommandResult<GameDetail> {
    crate::import::reindex(state).await?;
    library::get_detail(
        &state.pool,
        &state.profile_id(),
        game_id,
        state.is_running(game_id),
    )
    .await
}

/// Changes a game's name and tags; `None` leaves a field as it is.
#[tauri::command]
pub async fn edit_game(
    state: State<'_, AppState>,
    game_id: String,
    title: Option<String>,
    tags: Option<Vec<String>>,
) -> CommandResult<GameDetail> {
    crate::profiles::ensure_not_child(&state).await?;
    use crate::customize::{EditedField, clean_tags, clean_title, set_field};
    if let Some(title) = title {
        let title = clean_title(&title)?;
        set_field(&state.pool, &game_id, EditedField::Title, Some(&title)).await?;
    }
    if let Some(tags) = tags {
        let tags = serde_json::to_string(&clean_tags(&tags)?).expect("strings serialize");
        set_field(&state.pool, &game_id, EditedField::Tags, Some(&tags)).await?;
    }
    game_after_edit(&state, &game_id).await
}

/// Uses a picked image as the game's cover, hero or logo.
#[tauri::command]
pub async fn set_game_art(
    state: State<'_, AppState>,
    game_id: String,
    field: crate::customize::EditedField,
    path: String,
) -> CommandResult<GameDetail> {
    crate::profiles::ensure_not_child(&state).await?;
    let data_dir = state.paths.data_dir.clone();
    let (id, source) = (game_id.clone(), PathBuf::from(path));
    let copied = tokio::task::spawn_blocking(move || {
        crate::customize::copy_art(&data_dir, &id, field, &source)
    })
    .await??;
    let copied_text = copied.to_string_lossy().into_owned();
    let replaced =
        match crate::customize::set_field(&state.pool, &game_id, field, Some(&copied_text)).await {
            Ok(replaced) => replaced,
            Err(error) => {
                let _ = tokio::fs::remove_file(&copied).await;
                return Err(error);
            }
        };
    remove_replaced_art(&state, &game_id, replaced).await?;
    game_after_edit(&state, &game_id).await
}

async fn remove_replaced_art(
    state: &AppState,
    game_id: &str,
    replaced: Option<String>,
) -> CommandResult<()> {
    let data_dir = state.paths.data_dir.clone();
    let id = game_id.to_owned();
    tokio::task::spawn_blocking(move || {
        crate::customize::remove_custom_art(&data_dir, &id, replaced.as_deref());
    })
    .await?;
    Ok(())
}

/// Puts back the value metadata gave the field.
#[tauri::command]
pub async fn reset_game_edit(
    state: State<'_, AppState>,
    game_id: String,
    field: crate::customize::EditedField,
) -> CommandResult<GameDetail> {
    crate::profiles::ensure_not_child(&state).await?;
    let edited = crate::customize::reset_field(&state.pool, &game_id, field).await?;
    remove_replaced_art(&state, &game_id, edited).await?;
    game_after_edit(&state, &game_id).await
}

#[tauri::command]
pub async fn list_collections(
    state: State<'_, AppState>,
) -> CommandResult<Vec<crate::collections::Collection>> {
    crate::collections::list(&state.pool, &state.profile_id()).await
}

/// A manual collection, or a smart one with `filter`. Returns its id.
#[tauri::command]
pub async fn create_collection(
    state: State<'_, AppState>,
    name: String,
    filter: Option<crate::collections::SmartFilter>,
) -> CommandResult<String> {
    crate::collections::create(&state.pool, &state.profile_id(), &name, filter.as_ref()).await
}

#[tauri::command]
pub async fn rename_collection(
    state: State<'_, AppState>,
    collection_id: String,
    name: String,
) -> CommandResult<()> {
    crate::collections::rename(&state.pool, &state.profile_id(), &collection_id, &name).await
}

#[tauri::command]
pub async fn delete_collection(
    state: State<'_, AppState>,
    collection_id: String,
) -> CommandResult<()> {
    crate::collections::delete(&state.pool, &state.profile_id(), &collection_id).await
}

#[tauri::command]
pub async fn set_collection_member(
    state: State<'_, AppState>,
    collection_id: String,
    game_id: String,
    is_member: bool,
) -> CommandResult<()> {
    crate::collections::set_member(
        &state.pool,
        &state.profile_id(),
        &collection_id,
        &game_id,
        is_member,
    )
    .await
}

#[tauri::command]
pub async fn list_themes(state: State<'_, AppState>) -> CommandResult<Vec<crate::themes::Theme>> {
    crate::themes::list(&state.pool).await
}

#[tauri::command]
pub async fn import_theme(
    state: State<'_, AppState>,
    path: String,
) -> CommandResult<crate::themes::Theme> {
    crate::themes::import(&state.pool, &PathBuf::from(path)).await
}

#[tauri::command]
pub async fn delete_theme(state: State<'_, AppState>, theme_id: String) -> CommandResult<()> {
    crate::themes::delete(&state.pool, &theme_id).await
}

#[tauri::command]
pub async fn get_game_community(
    state: State<'_, AppState>,
    game_id: String,
) -> CommandResult<crate::community::GameCommunity> {
    crate::community::community(&state, &game_id).await
}

#[tauri::command]
pub async fn get_game_compatibility(
    state: State<'_, AppState>,
    game_id: String,
) -> CommandResult<crate::community::EmulatorCompatibility> {
    crate::community::compatibility(&state, &game_id).await
}

#[tauri::command]
pub async fn save_compat_report(
    state: State<'_, AppState>,
    game_id: String,
    rating: patina_core::compat::CompatRating,
    note: String,
) -> CommandResult<()> {
    crate::community::save_report(&state, &game_id, rating, note).await
}

#[tauri::command]
pub async fn delete_compat_report(
    state: State<'_, AppState>,
    game_id: String,
    emulator_id: String,
) -> CommandResult<()> {
    crate::community::delete_report(&state, &game_id, &emulator_id).await
}

#[tauri::command]
pub async fn get_screenshots(
    app: AppHandle,
    state: State<'_, AppState>,
    game_id: String,
) -> CommandResult<crate::screenshots::ScreenshotGallery> {
    crate::screenshots::gallery(&app, &state, &game_id).await
}

#[tauri::command]
pub async fn add_screenshots(
    state: State<'_, AppState>,
    game_id: String,
    paths: Vec<String>,
) -> CommandResult<()> {
    crate::screenshots::add(&state, &game_id, paths).await
}

#[tauri::command]
pub async fn delete_screenshot(
    app: AppHandle,
    state: State<'_, AppState>,
    game_id: String,
    path: String,
) -> CommandResult<()> {
    crate::screenshots::delete(&app, &state, &game_id, &path).await
}

#[tauri::command]
pub async fn upload_screenshot(
    app: AppHandle,
    state: State<'_, AppState>,
    game_id: String,
    path: String,
) -> CommandResult<()> {
    crate::screenshots::upload(&app, &state, &game_id, &path).await
}

#[tauri::command]
pub async fn download_screenshot(
    state: State<'_, AppState>,
    game_id: String,
    screenshot_id: String,
) -> CommandResult<()> {
    crate::screenshots::download(&state, &game_id, &screenshot_id).await
}

#[tauri::command]
pub async fn delete_depot_screenshot(
    state: State<'_, AppState>,
    screenshot_id: String,
) -> CommandResult<()> {
    crate::screenshots::delete_from_depot(&state, &screenshot_id).await
}

/// Writes the backup zip where the person chose.
#[tauri::command]
pub async fn export_backup(state: State<'_, AppState>, path: String) -> CommandResult<()> {
    crate::profiles::ensure_not_child(&state).await?;
    crate::backup::export(&state, PathBuf::from(path)).await
}

#[tauri::command]
pub async fn import_backup(
    state: State<'_, AppState>,
    path: String,
) -> CommandResult<crate::backup::ImportSummary> {
    let _work = state.restart_gate.enter()?;
    crate::profiles::ensure_not_child(&state).await?;
    crate::backup::import(&state, PathBuf::from(path)).await
}

#[tauri::command]
pub async fn get_groups(
    state: State<'_, AppState>,
) -> CommandResult<Vec<patina_core::groups::GroupSummary>> {
    crate::depot::client(&state).await?.groups().await
}

#[tauri::command]
pub async fn get_group(
    state: State<'_, AppState>,
    group_id: i64,
) -> CommandResult<patina_core::groups::GroupDetail> {
    crate::depot::client(&state).await?.group(group_id).await
}

#[tauri::command]
pub async fn create_group(
    state: State<'_, AppState>,
    update: patina_core::groups::GroupUpdate,
) -> CommandResult<patina_core::groups::GroupSummary> {
    crate::depot::client(&state)
        .await?
        .create_group(&update)
        .await
}

#[tauri::command]
pub async fn update_group(
    state: State<'_, AppState>,
    group_id: i64,
    update: patina_core::groups::GroupUpdate,
) -> CommandResult<()> {
    crate::depot::client(&state)
        .await?
        .update_group(group_id, &update)
        .await
}

#[tauri::command]
pub async fn delete_group(state: State<'_, AppState>, group_id: i64) -> CommandResult<()> {
    crate::depot::client(&state)
        .await?
        .delete_group(group_id)
        .await?;
    let profile_id = state.profile_id();
    crate::notifications::mark_group_read(&state.pool, &profile_id, group_id).await
}

#[tauri::command]
pub async fn join_group(state: State<'_, AppState>, group_id: i64) -> CommandResult<()> {
    crate::depot::client(&state)
        .await?
        .join_group(group_id)
        .await
}

#[tauri::command]
pub async fn invite_to_group(
    state: State<'_, AppState>,
    group_id: i64,
    user_id: i64,
) -> CommandResult<()> {
    crate::depot::client(&state)
        .await?
        .invite_to_group(group_id, user_id)
        .await
}

/// Takes an invite back, or declines one when `user_id` is this person.
#[tauri::command]
pub async fn cancel_group_invite(
    state: State<'_, AppState>,
    group_id: i64,
    user_id: i64,
) -> CommandResult<()> {
    let client = crate::depot::client(&state).await?;
    client.cancel_group_invite(group_id, user_id).await?;
    let profile_id = state.profile_id();
    crate::notifications::mark_group_read(&state.pool, &profile_id, group_id).await
}

/// Removes a member, or leaves when `user_id` is this person.
#[tauri::command]
pub async fn remove_group_member(
    state: State<'_, AppState>,
    group_id: i64,
    user_id: i64,
) -> CommandResult<()> {
    crate::depot::client(&state)
        .await?
        .remove_group_member(group_id, user_id)
        .await
}

#[tauri::command]
pub async fn set_group_role(
    state: State<'_, AppState>,
    group_id: i64,
    user_id: i64,
    role: patina_core::groups::GroupRole,
) -> CommandResult<()> {
    crate::depot::client(&state)
        .await?
        .set_group_role(group_id, user_id, role)
        .await
}

/// Adds or removes a library game from the group's list.
#[tauri::command]
pub async fn set_group_game(
    state: State<'_, AppState>,
    group_id: i64,
    game: patina_core::social::PresenceGame,
    is_added: bool,
) -> CommandResult<()> {
    let update = patina_core::groups::GroupGameUpdate { game, is_added };
    crate::depot::client(&state)
        .await?
        .update_group_game(group_id, &update)
        .await
}

#[tauri::command]
pub async fn get_group_messages(
    state: State<'_, AppState>,
    group_id: i64,
    before_id: Option<i64>,
) -> CommandResult<patina_core::groups::GroupMessagePage> {
    crate::depot::client(&state)
        .await?
        .group_messages(group_id, before_id)
        .await
}

#[tauri::command]
pub async fn send_group_message(
    state: State<'_, AppState>,
    group_id: i64,
    message: patina_core::chat::NewChatMessage,
) -> CommandResult<patina_core::groups::GroupMessage> {
    crate::depot::client(&state)
        .await?
        .send_group_message(group_id, &message)
        .await
}

/// Marks the group read on the Depot and its notification here.
#[tauri::command]
pub async fn mark_group_read(state: State<'_, AppState>, group_id: i64) -> CommandResult<()> {
    crate::depot::client(&state)
        .await?
        .mark_group_read(group_id)
        .await?;
    let profile_id = state.profile_id();
    crate::notifications::mark_group_read(&state.pool, &profile_id, group_id).await
}

#[tauri::command]
pub async fn delete_group_message(
    state: State<'_, AppState>,
    group_id: i64,
    message_id: i64,
) -> CommandResult<()> {
    crate::depot::client(&state)
        .await?
        .delete_group_message(group_id, message_id)
        .await
}

#[tauri::command]
pub async fn get_group_events(
    state: State<'_, AppState>,
    group_id: i64,
) -> CommandResult<Vec<patina_core::groups::GroupEvent>> {
    crate::depot::client(&state)
        .await?
        .group_events(group_id)
        .await
}

#[tauri::command]
pub async fn get_upcoming_events(
    state: State<'_, AppState>,
) -> CommandResult<Vec<patina_core::groups::GroupEvent>> {
    crate::depot::client(&state).await?.upcoming_events().await
}

#[tauri::command]
pub async fn create_group_event(
    state: State<'_, AppState>,
    group_id: i64,
    event: patina_core::groups::NewGroupEvent,
) -> CommandResult<()> {
    crate::depot::client(&state)
        .await?
        .create_event(group_id, &event)
        .await
}

#[tauri::command]
pub async fn update_group_event(
    state: State<'_, AppState>,
    event_id: i64,
    event: patina_core::groups::NewGroupEvent,
) -> CommandResult<()> {
    crate::depot::client(&state)
        .await?
        .update_event(event_id, &event)
        .await
}

#[tauri::command]
pub async fn delete_group_event(state: State<'_, AppState>, event_id: i64) -> CommandResult<()> {
    crate::depot::client(&state)
        .await?
        .delete_event(event_id)
        .await
}

#[tauri::command]
pub async fn answer_group_event(
    state: State<'_, AppState>,
    event_id: i64,
    rsvp: Option<patina_core::groups::Rsvp>,
) -> CommandResult<()> {
    crate::depot::client(&state)
        .await?
        .answer_event(event_id, rsvp)
        .await
}

#[tauri::command]
pub async fn get_group_leaderboard(
    state: State<'_, AppState>,
    group_id: i64,
    metric: patina_core::progress::LeaderboardMetric,
    period: patina_core::progress::LeaderboardPeriod,
) -> CommandResult<patina_core::progress::Leaderboard> {
    crate::depot::client(&state)
        .await?
        .group_leaderboard(group_id, metric, period)
        .await
}

/// One library game's board across the Depot.
#[tauri::command]
pub async fn get_game_leaderboard(
    state: State<'_, AppState>,
    game_id: String,
    metric: patina_core::progress::LeaderboardMetric,
    period: patina_core::progress::LeaderboardPeriod,
) -> CommandResult<patina_core::progress::Leaderboard> {
    let game_key = sqlx::query_scalar!("SELECT merge_key FROM games WHERE id = ?", game_id)
        .fetch_optional(&state.pool)
        .await?
        .ok_or_else(|| CommandError::not_found("game"))?;
    crate::depot::client(&state)
        .await?
        .game_leaderboard(&game_key, metric, period)
        .await
}

#[tauri::command]
pub async fn get_challenges(
    state: State<'_, AppState>,
) -> CommandResult<Vec<patina_core::challenges::Challenge>> {
    crate::depot::client(&state).await?.challenges().await
}

#[tauri::command]
pub async fn create_challenge(
    state: State<'_, AppState>,
    group_id: i64,
    challenge: patina_core::challenges::NewChallenge,
) -> CommandResult<()> {
    crate::depot::client(&state)
        .await?
        .create_challenge(group_id, &challenge)
        .await
}

#[tauri::command]
pub async fn delete_challenge(state: State<'_, AppState>, challenge_id: i64) -> CommandResult<()> {
    crate::depot::client(&state)
        .await?
        .delete_challenge(challenge_id)
        .await
}

#[tauri::command]
pub async fn get_public_link(
    state: State<'_, AppState>,
) -> CommandResult<patina_core::social::PublicLinkStatus> {
    crate::depot::client(&state).await?.public_link().await
}

/// Turns the public page on, or replaces its link. The link shows once.
#[tauri::command]
pub async fn create_public_link(state: State<'_, AppState>) -> CommandResult<String> {
    crate::profiles::ensure_not_child(&state).await?;
    crate::depot::client(&state).await?.new_public_link().await
}

#[tauri::command]
pub async fn delete_public_link(state: State<'_, AppState>) -> CommandResult<()> {
    crate::depot::client(&state)
        .await?
        .turn_off_public_link()
        .await
}

#[tauri::command]
pub async fn get_year_in_review(
    state: State<'_, AppState>,
    year: i32,
    utc_offset_minutes: i32,
) -> CommandResult<crate::recap::YearInReview> {
    let mut review =
        crate::recap::year_in_review(&state.pool, &state.profile_id(), year, utc_offset_minutes)
            .await?;
    let (start, end) = patina_core::recap::year_bounds(year);
    review.goals = crate::progression::goals_between(&state, start, end).await?;
    Ok(review)
}

#[tauri::command]
pub async fn get_review_years(
    state: State<'_, AppState>,
    utc_offset_minutes: i32,
) -> CommandResult<Vec<i32>> {
    crate::recap::review_years(&state.pool, &state.profile_id(), utc_offset_minutes).await
}

#[tauri::command]
pub async fn get_personal_recap(
    state: State<'_, AppState>,
    year: i32,
) -> CommandResult<patina_core::recap::PersonalRecap> {
    crate::depot::client(&state)
        .await?
        .personal_recap(year)
        .await
}

#[tauri::command]
pub async fn get_depot_recap(
    state: State<'_, AppState>,
    year: i32,
) -> CommandResult<patina_core::recap::DepotRecap> {
    crate::depot::client(&state).await?.depot_recap(year).await
}

#[tauri::command]
pub async fn get_clips(
    state: State<'_, AppState>,
    game_id: String,
) -> CommandResult<Vec<crate::clips::Clip>> {
    crate::clips::list(&state, &game_id).await
}

#[tauri::command]
pub async fn delete_clip(state: State<'_, AppState>, clip_id: i64) -> CommandResult<()> {
    crate::clips::delete(&state, clip_id).await
}

/// Saves the replay buffer now, as the overlay's button does.
#[tauri::command]
pub async fn save_clip(app: AppHandle) -> CommandResult<crate::clips::Clip> {
    crate::clips::save(&app, crate::clips::ClipTrigger::Overlay).await
}

#[tauri::command]
pub async fn get_recorder_status(
    state: State<'_, AppState>,
) -> CommandResult<crate::clips::RecorderStatus> {
    Ok(crate::clips::recorder_status(&state).await)
}

/// Windows only: downloads FFmpeg for clips after checking its checksum.
#[tauri::command]
pub async fn install_ffmpeg(
    state: State<'_, AppState>,
) -> CommandResult<crate::clips::RecorderStatus> {
    crate::clips::install_ffmpeg(&state).await?;
    Ok(crate::clips::recorder_status(&state).await)
}

#[tauri::command]
pub async fn get_overlay_state(
    state: State<'_, AppState>,
) -> CommandResult<Option<crate::overlay::OverlayState>> {
    crate::overlay::current(&state).await
}

#[tauri::command]
pub fn hide_overlay(app: AppHandle) -> CommandResult<()> {
    crate::overlay::hide(&app)
}

#[tauri::command]
pub async fn take_screenshot(app: AppHandle) -> CommandResult<()> {
    crate::overlay::screenshot(&app).await
}

#[tauri::command]
pub async fn get_overlay_support(
    app: AppHandle,
    state: State<'_, AppState>,
    game_id: String,
) -> CommandResult<crate::overlay::OverlaySupport> {
    crate::overlay::support(&app, &state, &game_id).await
}

#[tauri::command]
pub async fn set_overlay_injection(
    state: State<'_, AppState>,
    game_id: String,
    is_opted_in: bool,
) -> CommandResult<()> {
    crate::injection::set_opted_in(&state, &game_id, is_opted_in).await
}

#[tauri::command]
pub async fn list_plugins(
    state: State<'_, AppState>,
) -> CommandResult<Vec<crate::plugins::PluginInfo>> {
    crate::plugins::list(&state).await
}

#[tauri::command]
pub async fn install_plugin(
    state: State<'_, AppState>,
    folder: String,
) -> CommandResult<crate::plugins::PluginInfo> {
    crate::profiles::ensure_not_child(&state).await?;
    crate::plugins::install(&state, Path::new(&folder)).await
}

#[tauri::command]
pub async fn approve_plugin(
    app: AppHandle,
    state: State<'_, AppState>,
    plugin_id: String,
) -> CommandResult<()> {
    crate::profiles::ensure_not_child(&state).await?;
    crate::plugins::approve(&state, &plugin_id).await?;
    refresh_after_plugin_change(&app);
    Ok(())
}

#[tauri::command]
pub async fn set_plugin_enabled(
    app: AppHandle,
    state: State<'_, AppState>,
    plugin_id: String,
    is_enabled: bool,
) -> CommandResult<()> {
    crate::profiles::ensure_not_child(&state).await?;
    crate::plugins::set_enabled(&state, &plugin_id, is_enabled).await?;
    refresh_after_plugin_change(&app);
    Ok(())
}

#[tauri::command]
pub async fn remove_plugin(
    app: AppHandle,
    state: State<'_, AppState>,
    plugin_id: String,
) -> CommandResult<()> {
    crate::profiles::ensure_not_child(&state).await?;
    crate::plugins::remove(&state, &plugin_id).await?;
    refresh_after_plugin_change(&app);
    Ok(())
}

/// A library source's games appear or go once the library is scanned again.
fn refresh_after_plugin_change(app: &AppHandle) {
    let app = app.clone();
    tauri::async_runtime::spawn(async move {
        if let Err(error) = crate::import::import_all(&app).await {
            tracing::warn!(?error, "the library scan after a plugin change failed");
        }
    });
}

#[tauri::command]
pub async fn get_game_mods(
    state: State<'_, AppState>,
    game_id: String,
) -> CommandResult<crate::mods::GameMods> {
    crate::mods::list(&state, &game_id).await
}

#[tauri::command]
pub async fn install_mod_file(
    state: State<'_, AppState>,
    game_id: String,
    path: String,
    subfolder: Option<String>,
) -> CommandResult<()> {
    let _work = state.restart_gate.enter()?;
    crate::profiles::ensure_not_child(&state).await?;
    crate::mods::install_file(&state, &game_id, Path::new(&path), subfolder.as_deref()).await?;
    Ok(())
}

#[tauri::command]
pub async fn set_mod_enabled(
    state: State<'_, AppState>,
    game_id: String,
    mod_id: i64,
    is_enabled: bool,
) -> CommandResult<()> {
    crate::mods::set_enabled(&state, &game_id, mod_id, is_enabled).await
}

#[tauri::command]
pub async fn set_mod_order(
    state: State<'_, AppState>,
    game_id: String,
    mod_ids: Vec<i64>,
) -> CommandResult<()> {
    crate::mods::set_order(&state, &game_id, &mod_ids).await
}

#[tauri::command]
pub async fn remove_mod(
    state: State<'_, AppState>,
    game_id: String,
    mod_id: i64,
) -> CommandResult<()> {
    let _work = state.restart_gate.enter()?;
    crate::profiles::ensure_not_child(&state).await?;
    crate::mods::remove(&state, &game_id, mod_id).await
}

#[tauri::command]
pub async fn create_mod_profile(
    state: State<'_, AppState>,
    game_id: String,
    name: String,
) -> CommandResult<()> {
    crate::mods::create_profile(&state, &game_id, &name).await?;
    Ok(())
}

#[tauri::command]
pub async fn rename_mod_profile(
    state: State<'_, AppState>,
    game_id: String,
    profile_id: i64,
    name: String,
) -> CommandResult<()> {
    crate::mods::rename_profile(&state, &game_id, profile_id, &name).await
}

#[tauri::command]
pub async fn activate_mod_profile(
    state: State<'_, AppState>,
    game_id: String,
    profile_id: i64,
) -> CommandResult<()> {
    crate::mods::activate_profile(&state, &game_id, profile_id).await
}

#[tauri::command]
pub async fn delete_mod_profile(
    state: State<'_, AppState>,
    game_id: String,
    profile_id: i64,
) -> CommandResult<()> {
    crate::mods::delete_profile(&state, &game_id, profile_id).await
}

#[tauri::command]
pub async fn get_modio_status(
    state: State<'_, AppState>,
    game_id: String,
) -> CommandResult<crate::modio::ModioStatus> {
    crate::modio::status(&state, &game_id).await
}

#[tauri::command]
pub async fn link_modio_game(
    state: State<'_, AppState>,
    game_id: String,
    modio_game_id: i64,
) -> CommandResult<()> {
    crate::modio::link(&state, &game_id, modio_game_id).await
}

#[tauri::command]
pub async fn search_modio_mods(
    state: State<'_, AppState>,
    game_id: String,
    query: String,
) -> CommandResult<Vec<crate::modio::ModioMod>> {
    crate::modio::search(&state, &game_id, &query).await
}

#[tauri::command]
pub async fn install_modio_mod(
    state: State<'_, AppState>,
    game_id: String,
    modio_mod_id: i64,
) -> CommandResult<()> {
    let _work = state.restart_gate.enter()?;
    crate::profiles::ensure_not_child(&state).await?;
    crate::modio::install(&state, &game_id, modio_mod_id).await?;
    Ok(())
}

#[tauri::command]
pub async fn get_nexus_status(
    state: State<'_, AppState>,
    game_id: String,
) -> CommandResult<crate::nexus::NexusStatus> {
    crate::nexus::status(&state, &game_id).await
}

#[tauri::command]
pub async fn nexus_sign_in(
    app: AppHandle,
    state: State<'_, AppState>,
) -> CommandResult<crate::nexus::NexusAccount> {
    crate::profiles::ensure_not_child(&state).await?;
    crate::nexus::sign_in(&app).await
}

#[tauri::command]
pub async fn nexus_sign_out(app: AppHandle, state: State<'_, AppState>) -> CommandResult<()> {
    crate::profiles::ensure_not_child(&state).await?;
    crate::nexus::sign_out(&app).await
}

#[tauri::command]
pub async fn link_nexus_game(
    state: State<'_, AppState>,
    game_id: String,
    domain: String,
) -> CommandResult<()> {
    crate::nexus::link(&state, &game_id, &domain).await
}

#[tauri::command]
pub async fn list_modpacks(
    state: State<'_, AppState>,
    game_key: String,
) -> CommandResult<Vec<patina_core::modpacks::ModpackSummary>> {
    crate::depot::client(&state)
        .await?
        .modpacks(&game_key)
        .await
}

#[tauri::command]
pub async fn get_modpack(
    state: State<'_, AppState>,
    modpack_id: i64,
) -> CommandResult<patina_core::modpacks::Modpack> {
    crate::depot::client(&state)
        .await?
        .modpack(modpack_id)
        .await
}

#[tauri::command]
pub async fn get_modpack_draft(
    state: State<'_, AppState>,
    game_id: String,
) -> CommandResult<crate::modpacks::ModpackDraft> {
    crate::modpacks::draft(&state, &game_id).await
}

#[tauri::command]
pub async fn publish_modpack(
    state: State<'_, AppState>,
    game_id: String,
    request: crate::modpacks::PublishModpack,
) -> CommandResult<patina_core::modpacks::ModpackSummary> {
    crate::modpacks::publish(&state, &game_id, request).await
}

#[tauri::command]
pub async fn delete_modpack(state: State<'_, AppState>, modpack_id: i64) -> CommandResult<()> {
    crate::depot::client(&state)
        .await?
        .delete_modpack(modpack_id)
        .await
}

#[tauri::command]
pub async fn rate_modpack(
    state: State<'_, AppState>,
    modpack_id: i64,
    is_positive: Option<bool>,
) -> CommandResult<patina_core::modpacks::ModpackSummary> {
    let rating = patina_core::api::Rating { is_positive };
    crate::depot::client(&state)
        .await?
        .rate_modpack(modpack_id, &rating)
        .await
}

#[tauri::command]
pub async fn get_modpack_comments(
    state: State<'_, AppState>,
    modpack_id: i64,
) -> CommandResult<Vec<patina_core::feed::Comment>> {
    crate::depot::client(&state)
        .await?
        .modpack_comments(modpack_id)
        .await
}

#[tauri::command]
pub async fn add_modpack_comment(
    state: State<'_, AppState>,
    modpack_id: i64,
    body: String,
) -> CommandResult<()> {
    let comment = patina_core::feed::NewComment { body };
    crate::depot::client(&state)
        .await?
        .add_modpack_comment(modpack_id, &comment)
        .await
}

#[tauri::command]
pub async fn delete_modpack_comment(
    state: State<'_, AppState>,
    comment_id: i64,
) -> CommandResult<()> {
    crate::depot::client(&state)
        .await?
        .delete_modpack_comment(comment_id)
        .await
}

#[tauri::command]
pub async fn install_modpack(
    state: State<'_, AppState>,
    game_id: String,
    modpack_id: i64,
) -> CommandResult<crate::modpacks::ModpackInstall> {
    let _work = state.restart_gate.enter()?;
    crate::profiles::ensure_not_child(&state).await?;
    crate::modpacks::install(&state, &game_id, modpack_id).await
}

#[tauri::command]
pub async fn get_hardware_info() -> CommandResult<crate::hardware::HardwareInfo> {
    Ok(tokio::task::spawn_blocking(crate::hardware::cached)
        .await?
        .clone())
}

#[tauri::command]
pub async fn get_emulator_data(
    state: State<'_, AppState>,
    game_id: String,
) -> CommandResult<crate::emulator_data::EmulatorDataStatus> {
    crate::emulator_data::status(&state, &game_id).await
}

#[tauri::command]
pub async fn list_shader_caches(
    state: State<'_, AppState>,
    game_id: String,
) -> CommandResult<Vec<patina_core::emulator_data::ShaderCache>> {
    crate::emulator_data::shader_caches(&state, &game_id).await
}

#[tauri::command]
pub async fn share_shader_cache(
    state: State<'_, AppState>,
    game_id: String,
) -> CommandResult<patina_core::emulator_data::ShaderCache> {
    crate::emulator_data::share_shader_cache(&state, &game_id).await
}

#[tauri::command]
pub async fn install_shader_cache(
    state: State<'_, AppState>,
    game_id: String,
    cache_id: i64,
) -> CommandResult<()> {
    let _work = state.restart_gate.enter()?;
    crate::emulator_data::install_shader_cache(&state, &game_id, cache_id).await
}

#[tauri::command]
pub async fn restore_shader_cache(
    state: State<'_, AppState>,
    game_id: String,
) -> CommandResult<bool> {
    crate::emulator_data::restore_shader_cache(&state, &game_id).await
}

#[tauri::command]
pub async fn delete_shader_cache(state: State<'_, AppState>, cache_id: i64) -> CommandResult<()> {
    crate::depot::client(&state)
        .await?
        .delete_shader_cache(cache_id)
        .await
}

#[tauri::command]
pub async fn list_emulator_configs(
    state: State<'_, AppState>,
    game_id: String,
) -> CommandResult<Vec<patina_core::emulator_data::EmulatorConfig>> {
    crate::emulator_data::emulator_configs(&state, &game_id).await
}

#[tauri::command]
pub async fn apply_emulator_config(
    state: State<'_, AppState>,
    game_id: String,
    config_id: i64,
) -> CommandResult<crate::emulator_data::AppliedSettings> {
    crate::emulator_data::apply_config(&state, &game_id, config_id).await
}

#[tauri::command]
pub async fn clear_emulator_config(
    state: State<'_, AppState>,
    game_id: String,
) -> CommandResult<()> {
    crate::emulator_data::clear_config(&state, &game_id).await
}

#[tauri::command]
pub async fn share_emulator_config(
    state: State<'_, AppState>,
    game_id: String,
    draft: crate::emulator_data::EmulatorConfigDraft,
) -> CommandResult<patina_core::emulator_data::EmulatorConfig> {
    crate::emulator_data::share_config(&state, &game_id, draft).await
}

#[tauri::command]
pub async fn update_emulator_config(
    state: State<'_, AppState>,
    game_id: String,
    config_id: i64,
    draft: crate::emulator_data::EmulatorConfigDraft,
) -> CommandResult<patina_core::emulator_data::EmulatorConfig> {
    crate::emulator_data::update_config(&state, &game_id, config_id, draft).await
}

#[tauri::command]
pub async fn delete_emulator_config(
    state: State<'_, AppState>,
    config_id: i64,
) -> CommandResult<()> {
    crate::depot::client(&state)
        .await?
        .delete_emulator_config(config_id)
        .await
}

#[tauri::command]
pub async fn rate_emulator_config(
    state: State<'_, AppState>,
    config_id: i64,
    is_positive: Option<bool>,
) -> CommandResult<patina_core::emulator_data::EmulatorConfig> {
    crate::emulator_data::rate_config(&state, config_id, is_positive).await
}

#[tauri::command]
pub async fn get_performance_tools(
    state: State<'_, AppState>,
) -> CommandResult<crate::performance::PerformanceTools> {
    crate::performance::tools(&state).await
}

#[tauri::command]
pub async fn install_mangohud(
    state: State<'_, AppState>,
) -> CommandResult<crate::performance::PerformanceTools> {
    crate::performance::install_mangohud(&state).await
}

#[tauri::command]
pub async fn list_performance_reports(
    state: State<'_, AppState>,
    game_id: String,
) -> CommandResult<Vec<crate::performance::PerformanceReport>> {
    crate::performance::reports(&state, &game_id).await
}

#[tauri::command]
pub async fn delete_performance_report(
    state: State<'_, AppState>,
    report_id: i64,
) -> CommandResult<()> {
    crate::performance::delete_report(&state, report_id).await
}

#[tauri::command]
pub async fn share_performance_report(
    state: State<'_, AppState>,
    report_id: i64,
    game_key: String,
) -> CommandResult<crate::performance::PerformanceReport> {
    crate::performance::share_report(&state, report_id, &game_key).await
}

#[tauri::command]
pub async fn get_game_performance(
    state: State<'_, AppState>,
    game_key: String,
) -> CommandResult<patina_core::performance::GamePerformance> {
    crate::performance::community(&state, &game_key).await
}

#[tauri::command]
pub async fn check_can_run(
    state: State<'_, AppState>,
    game_id: String,
) -> CommandResult<crate::run_check::RunCheck> {
    crate::run_check::check(&state, &game_id).await
}

#[tauri::command]
pub async fn get_progression(
    app: AppHandle,
    state: State<'_, AppState>,
) -> CommandResult<crate::progression::Progression> {
    let progression = crate::progression::progression(&state).await?;
    crate::progression::push_soon(&app, false);
    Ok(progression)
}

#[tauri::command]
pub async fn add_goal(
    app: AppHandle,
    state: State<'_, AppState>,
    goal: crate::progression::NewGoal,
) -> CommandResult<()> {
    crate::progression::add_goal(&state, goal).await?;
    crate::progression::push_soon(&app, true);
    Ok(())
}

#[tauri::command]
pub async fn delete_goal(
    app: AppHandle,
    state: State<'_, AppState>,
    goal_id: i64,
) -> CommandResult<()> {
    crate::progression::delete_goal(&state, goal_id).await?;
    crate::progression::push_soon(&app, true);
    Ok(())
}

#[tauri::command]
pub async fn get_launch_scripts(
    state: State<'_, AppState>,
    game_id: String,
) -> CommandResult<crate::launch_scripts::LaunchScripts> {
    crate::launch_scripts::load(&state.pool, &game_id).await
}

#[tauri::command]
pub async fn save_launch_scripts(
    state: State<'_, AppState>,
    game_id: String,
    scripts: crate::launch_scripts::LaunchScripts,
) -> CommandResult<()> {
    crate::launch_scripts::save(&state.pool, &game_id, &scripts).await
}

#[tauri::command]
pub async fn get_controller_combos(
    state: State<'_, AppState>,
    game_id: String,
) -> CommandResult<crate::combos::GameCombos> {
    crate::combos::game_combos(&state.pool, &game_id).await
}

#[tauri::command]
pub async fn save_game_controller_combos(
    state: State<'_, AppState>,
    game_id: String,
    combos: Option<patina_core::controller::HotkeyCombos>,
) -> CommandResult<()> {
    crate::combos::save_game_combos(&state.pool, &game_id, combos.as_ref()).await
}

#[tauri::command]
pub async fn get_remap_status(
    state: State<'_, AppState>,
) -> CommandResult<crate::remap::RemapStatus> {
    crate::remap::status(&state).await
}

#[tauri::command]
pub async fn get_game_layout(
    state: State<'_, AppState>,
    game_id: String,
) -> CommandResult<Option<crate::remap::GameLayout>> {
    crate::remap::game_layout(&state.pool, &game_id).await
}

#[tauri::command]
pub async fn save_game_layout(
    state: State<'_, AppState>,
    game_id: String,
    layout: Option<crate::remap::GameLayout>,
) -> CommandResult<()> {
    crate::remap::save_game_layout(&state.pool, &game_id, layout.as_ref()).await
}

#[tauri::command]
pub async fn list_shared_layouts(
    state: State<'_, AppState>,
    game_key: String,
) -> CommandResult<Vec<patina_core::controller::SharedLayout>> {
    crate::remap::shared_layouts(&state, &game_key).await
}

#[tauri::command]
pub async fn share_layout(
    state: State<'_, AppState>,
    game_id: String,
    game_key: String,
    notes: String,
) -> CommandResult<patina_core::controller::SharedLayout> {
    crate::remap::share(&state, &game_id, &game_key, &notes).await
}

#[tauri::command]
pub async fn use_shared_layout(
    state: State<'_, AppState>,
    game_id: String,
    game_key: String,
    layout_id: i64,
) -> CommandResult<()> {
    crate::remap::use_shared(&state, &game_id, &game_key, layout_id).await
}

#[tauri::command]
pub async fn rate_shared_layout(
    state: State<'_, AppState>,
    layout_id: i64,
    is_positive: Option<bool>,
) -> CommandResult<patina_core::controller::SharedLayout> {
    crate::remap::rate(&state, layout_id, is_positive).await
}

#[tauri::command]
pub async fn delete_shared_layout(state: State<'_, AppState>, layout_id: i64) -> CommandResult<()> {
    crate::remap::delete_shared(&state, layout_id).await
}

/// "What should I play?": up to three games for the mood, time and players.
#[tauri::command]
pub async fn pick_games(
    state: State<'_, AppState>,
    request: crate::picker::PickRequest,
) -> CommandResult<Vec<crate::picker::PickedGame>> {
    let candidates = crate::picker::candidates(&state.pool, &state.profile_id()).await?;
    Ok(crate::picker::pick(&candidates, &request))
}

/// Backlog roulette: one random untouched game.
#[tauri::command]
pub async fn spin_backlog_roulette(
    state: State<'_, AppState>,
    seen: Vec<String>,
    seed: u32,
) -> CommandResult<Option<crate::picker::PickedGame>> {
    let candidates = crate::picker::candidates(&state.pool, &state.profile_id()).await?;
    Ok(crate::picker::roulette(&candidates, &seen, seed))
}

/// "Not tonight": hides a game from the picker and the roulette for the evening.
#[tauri::command]
pub async fn skip_game_tonight(state: State<'_, AppState>, game_id: String) -> CommandResult<()> {
    crate::picker::skip_tonight(&state.pool, &state.profile_id(), &game_id).await
}

/// Starts an emulated game from its quick-resume state.
#[tauri::command]
pub async fn resume_game(app: AppHandle, game_id: String) -> CommandResult<()> {
    crate::launch::launch_with(&app, &game_id, None, true).await
}

#[tauri::command]
pub async fn get_quick_resume(
    state: State<'_, AppState>,
    game_id: String,
) -> CommandResult<crate::quick_resume::QuickResumeStatus> {
    crate::quick_resume::status(&state, &game_id).await
}

/// Deletes a game's quick-resume state, so Play and Resume start fresh.
#[tauri::command]
pub async fn delete_quick_resume(state: State<'_, AppState>, game_id: String) -> CommandResult<()> {
    crate::quick_resume::delete(&state, &game_id).await
}

#[tauri::command]
pub async fn list_rom_patches(
    state: State<'_, AppState>,
    game_id: String,
) -> CommandResult<Vec<crate::rom_patches::RomPatch>> {
    crate::rom_patches::list(&state, &game_id).await
}

/// Attaches a patch file the user picked, after checking it fits the ROM.
#[tauri::command]
pub async fn add_rom_patch(
    state: State<'_, AppState>,
    game_id: String,
    path: String,
) -> CommandResult<Vec<crate::rom_patches::RomPatch>> {
    crate::rom_patches::add(&state, &game_id, std::path::Path::new(&path)).await
}

#[tauri::command]
pub async fn set_active_rom_patch(
    state: State<'_, AppState>,
    game_id: String,
    patch_id: Option<i64>,
) -> CommandResult<Vec<crate::rom_patches::RomPatch>> {
    crate::rom_patches::set_active(&state, &game_id, patch_id).await
}

#[tauri::command]
pub async fn delete_rom_patch(
    state: State<'_, AppState>,
    game_id: String,
    patch_id: i64,
) -> CommandResult<Vec<crate::rom_patches::RomPatch>> {
    crate::rom_patches::delete(&state, &game_id, patch_id).await
}

#[tauri::command]
pub fn get_shader_pack_status(state: State<'_, AppState>) -> crate::display::ShaderPackStatus {
    crate::display::pack_status(&state)
}

/// Downloads RetroArch's shader pack for display filters.
#[tauri::command]
pub async fn install_shader_pack(
    state: State<'_, AppState>,
) -> CommandResult<crate::display::ShaderPackStatus> {
    crate::display::install_pack(&state).await
}

#[tauri::command]
pub async fn get_game_display_filter(
    state: State<'_, AppState>,
    game_id: String,
) -> CommandResult<crate::display::GameDisplayFilter> {
    crate::display::for_game(&state, &game_id).await
}

#[tauri::command]
pub async fn set_game_display_filter(
    state: State<'_, AppState>,
    game_id: String,
    is_enabled: bool,
) -> CommandResult<crate::display::GameDisplayFilter> {
    crate::display::set_for_game(&state, &game_id, is_enabled).await
}

#[tauri::command]
pub async fn get_game_save_states(
    state: State<'_, AppState>,
    game_id: String,
) -> CommandResult<crate::shared_states::GameSaveStates> {
    crate::shared_states::for_game(&state, &game_id).await
}

/// Sends one of the user's save states for the game to a friend.
#[tauri::command]
pub async fn send_save_state(
    state: State<'_, AppState>,
    game_id: String,
    file_name: String,
    recipient_id: i64,
    note: String,
) -> CommandResult<patina_core::save_states::SharedSaveState> {
    crate::shared_states::send(&state, &game_id, &file_name, recipient_id, &note).await
}

/// Puts a received save state into a free slot; returns the slot's file name.
#[tauri::command]
pub async fn install_save_state(
    state: State<'_, AppState>,
    game_id: String,
    state_id: i64,
) -> CommandResult<String> {
    let _work = state.restart_gate.enter()?;
    crate::shared_states::install(&state, &game_id, state_id).await
}

#[tauri::command]
pub async fn delete_save_state(state: State<'_, AppState>, state_id: i64) -> CommandResult<()> {
    crate::shared_states::delete(&state, state_id).await
}

/// Box art, scans and manuals ScreenScraper has for the game's ROM, or
/// `None` when the game is not a ROM.
#[tauri::command]
pub async fn get_game_scans(
    state: State<'_, AppState>,
    game_id: String,
) -> CommandResult<Option<patina_core::scans::ScanLookup>> {
    crate::scans::look_up(&state, &game_id).await
}

/// The kept file of a scan, downloaded from the Depot the first time.
#[tauri::command]
pub async fn get_scan_file(
    state: State<'_, AppState>,
    media_id: i64,
    format: patina_core::scans::ScanFormat,
) -> CommandResult<String> {
    let path = crate::scans::file(&state, media_id, format).await?;
    Ok(path.to_string_lossy().into_owned())
}

/// IGDB's games for a series, beyond the library.
#[tauri::command]
pub async fn get_series_games(
    state: State<'_, AppState>,
    name: String,
) -> CommandResult<crate::series::SeriesCatalog> {
    crate::series::games(&state, &name).await
}

/// A PDF manual's bytes, for the in-page viewer.
#[tauri::command]
pub async fn read_scan_manual(
    state: State<'_, AppState>,
    media_id: i64,
) -> CommandResult<tauri::ipc::Response> {
    let bytes = crate::scans::read_manual(&state, media_id).await?;
    Ok(tauri::ipc::Response::new(bytes))
}

#[tauri::command]
pub async fn open_scan_manual(
    app: AppHandle,
    state: State<'_, AppState>,
    media_id: i64,
) -> CommandResult<()> {
    crate::scans::open_manual(&app, &state, media_id).await
}

/// Native ports for the game, and whether installing them is on.
#[tauri::command]
pub async fn get_game_ports(
    state: State<'_, AppState>,
    game_id: String,
) -> CommandResult<crate::ports::GamePorts> {
    crate::ports::for_game(&state, &game_id).await
}

#[tauri::command]
pub async fn install_native_port(
    state: State<'_, AppState>,
    game_id: String,
    port_id: String,
) -> CommandResult<crate::ports::GamePorts> {
    let _work = state.restart_gate.enter()?;
    crate::profiles::ensure_not_child(&state).await?;
    crate::ports::install(&state, &game_id, &port_id).await
}

#[tauri::command]
pub async fn uninstall_native_port(
    state: State<'_, AppState>,
    game_id: String,
    port_id: String,
) -> CommandResult<crate::ports::GamePorts> {
    let _work = state.restart_gate.enter()?;
    crate::profiles::ensure_not_child(&state).await?;
    crate::ports::uninstall(&state, &game_id, &port_id).await
}

#[tauri::command]
pub async fn get_sunshine_status() -> CommandResult<crate::sunshine::SunshineStatus> {
    tokio::task::spawn_blocking(crate::sunshine::status).await?
}

/// Registers every installed game in Sunshine, replacing Patina's entries.
#[tauri::command]
pub async fn register_sunshine_games(
    state: State<'_, AppState>,
) -> CommandResult<crate::sunshine::SunshineStatus> {
    crate::profiles::ensure_not_child(&state).await?;
    crate::sunshine::register_installed(&state).await
}

#[tauri::command]
pub async fn unregister_sunshine_games(
    state: State<'_, AppState>,
) -> CommandResult<crate::sunshine::SunshineStatus> {
    crate::profiles::ensure_not_child(&state).await?;
    crate::sunshine::unregister_all().await
}

/// This person's PCs that reported themselves to the Depot.
#[tauri::command]
pub async fn list_my_devices(
    state: State<'_, AppState>,
) -> CommandResult<Vec<patina_core::remote::Device>> {
    crate::depot::client(&state).await?.devices().await
}

/// Wakes one of this person's PCs through the Depot.
#[tauri::command]
pub async fn wake_device(state: State<'_, AppState>, key_id: i64) -> CommandResult<()> {
    crate::depot::client(&state)
        .await?
        .wake_device(key_id)
        .await
}

/// OBS's scenes, which also tests the address and password.
#[tauri::command]
pub async fn get_obs_scenes(state: State<'_, AppState>) -> CommandResult<Vec<String>> {
    crate::obs::scenes(&state).await
}

/// The text file holding the current game's name, for an OBS text source.
#[tauri::command]
pub fn get_now_playing_path(state: State<'_, AppState>) -> String {
    crate::obs::now_playing_path(&state)
        .to_string_lossy()
        .into_owned()
}

/// Free space per drive once the download queue finishes.
#[tauri::command]
pub async fn get_space_forecast(
    state: State<'_, AppState>,
) -> CommandResult<Vec<crate::storage::DriveForecast>> {
    crate::storage::forecast(&state).await
}

/// Games better on another drive: played lately on a hard drive, or left
/// alone for months on a solid-state one.
#[tauri::command]
pub async fn get_move_suggestions(
    state: State<'_, AppState>,
) -> CommandResult<Vec<crate::relocate::MoveSuggestion>> {
    crate::relocate::suggestions(&state).await
}

/// The library folder an installed game can move from, when Patina can move it.
#[tauri::command]
pub async fn get_movable_game(
    state: State<'_, AppState>,
    game_id: String,
) -> CommandResult<Option<String>> {
    Ok(crate::relocate::movable_game(&state, &game_id)
        .await?
        .map(|game| game.library_root.display().to_string()))
}

#[tauri::command]
pub async fn move_game(
    app: AppHandle,
    state: State<'_, AppState>,
    game_id: String,
    library_folder_id: i64,
) -> CommandResult<()> {
    let _work = state.restart_gate.enter()?;
    profiles::ensure_not_child(&state).await?;
    crate::relocate::move_game(&app, &game_id, library_folder_id).await
}

#[tauri::command]
pub async fn get_game_archive(
    state: State<'_, AppState>,
    game_id: String,
) -> CommandResult<Option<crate::archives::GameArchive>> {
    crate::archives::archive_of(&state, &game_id).await
}

/// Uninstalls a game into a compressed archive in a library folder.
#[tauri::command]
pub async fn archive_game(
    app: AppHandle,
    state: State<'_, AppState>,
    game_id: String,
    library_folder_id: i64,
) -> CommandResult<crate::archives::GameArchive> {
    let _work = state.restart_gate.enter()?;
    profiles::ensure_not_child(&state).await?;
    crate::archives::archive_game(&app, &game_id, library_folder_id).await
}

#[tauri::command]
pub async fn restore_game(
    app: AppHandle,
    state: State<'_, AppState>,
    game_id: String,
) -> CommandResult<()> {
    let _work = state.restart_gate.enter()?;
    profiles::ensure_not_child(&state).await?;
    crate::archives::restore_game(&app, &game_id).await
}

#[tauri::command]
pub async fn delete_game_archive(
    app: AppHandle,
    state: State<'_, AppState>,
    game_id: String,
) -> CommandResult<()> {
    let _work = state.restart_gate.enter()?;
    profiles::ensure_not_child(&state).await?;
    crate::archives::delete_archive(&app, &game_id).await
}

/// Copies a game to a folder on a USB drive or network share.
#[tauri::command]
pub async fn export_game_to_drive(
    state: State<'_, AppState>,
    game_id: String,
    destination: String,
) -> CommandResult<String> {
    let _work = state.restart_gate.enter()?;
    profiles::ensure_not_child(&state).await?;
    crate::transfer::export_game(&state, &game_id, PathBuf::from(destination)).await
}

#[tauri::command]
pub async fn inspect_drive_game(
    state: State<'_, AppState>,
    folder: String,
) -> CommandResult<crate::transfer::DriveGame> {
    crate::transfer::inspect(&state, PathBuf::from(folder)).await
}

#[tauri::command]
pub async fn install_from_drive(
    app: AppHandle,
    state: State<'_, AppState>,
    folder: String,
    library_folder_id: i64,
) -> CommandResult<()> {
    let _work = state.restart_gate.enter()?;
    profiles::ensure_not_child(&state).await?;
    crate::transfer::import_game(&app, PathBuf::from(folder), library_folder_id).await
}

/// Display modes, HDR and power profiles this computer lets Patina change.
#[tauri::command]
pub async fn get_system_capabilities() -> CommandResult<crate::system_profile::SystemCapabilities> {
    crate::system_profile::capabilities().await
}

#[tauri::command]
pub async fn get_game_system_settings(
    state: State<'_, AppState>,
    game_id: String,
) -> CommandResult<crate::system_profile::GameSystemSettings> {
    crate::system_profile::for_game(&state, &game_id).await
}

#[tauri::command]
pub async fn set_game_system_settings(
    state: State<'_, AppState>,
    game_id: String,
    settings: crate::system_profile::GameSystemSettings,
) -> CommandResult<crate::system_profile::GameSystemSettings> {
    profiles::ensure_not_child(&state).await?;
    crate::system_profile::set_for_game(&state, &game_id, &settings).await?;
    crate::system_profile::for_game(&state, &game_id).await
}

/// The quick menu's save state and load state, sent to the running emulator.
#[tauri::command]
pub fn send_quick_state(
    state: State<'_, AppState>,
    game_id: String,
    is_save: bool,
) -> CommandResult<()> {
    let action = if is_save {
        patina_core::controller::ComboAction::SaveState
    } else {
        patina_core::controller::ComboAction::LoadState
    };
    if !state.combos.send(&game_id, action) {
        return Err(CommandError::new(
            ErrorCode::InvalidInput,
            "this emulator does not take state commands from Patina",
        ));
    }
    Ok(())
}

/// The quick menu's performance power switch for the running game.
#[tauri::command]
pub async fn set_quick_power(
    state: State<'_, AppState>,
    game_id: String,
    is_on: bool,
) -> CommandResult<()> {
    if !state.is_running(&game_id) {
        return Err(CommandError::not_found("running game"));
    }
    crate::system_profile::set_power_boost(&state, &game_id, is_on).await
}

/// The quick menu's frame rate cap for the running game, through MangoHud.
#[tauri::command]
pub async fn set_quick_fps_limit(
    state: State<'_, AppState>,
    game_id: String,
    fps: Option<u32>,
) -> CommandResult<()> {
    if !state.is_running(&game_id) {
        return Err(CommandError::not_found("running game"));
    }
    crate::performance::change_look(&state, &game_id, |look| look.fps_limit = fps).await
}

/// The quick menu's MangoHud look for the running game.
#[tauri::command]
pub async fn set_quick_hud(
    state: State<'_, AppState>,
    game_id: String,
    preset: Option<crate::system_profile::HudPreset>,
) -> CommandResult<()> {
    if !state.is_running(&game_id) {
        return Err(CommandError::not_found("running game"));
    }
    crate::performance::change_look(&state, &game_id, |look| look.hud = preset).await
}

/// The quick menu's power limit (TDP) for the running game.
#[tauri::command]
pub async fn set_quick_power_limit(
    state: State<'_, AppState>,
    game_id: String,
    watts: Option<u32>,
) -> CommandResult<()> {
    if !state.is_running(&game_id) {
        return Err(CommandError::not_found("running game"));
    }
    crate::system_profile::set_power_limit(&state, &game_id, watts).await
}

/// The quick menu's emulator resolution scale, used from the next start.
#[tauri::command]
pub async fn set_quick_resolution_scale(
    state: State<'_, AppState>,
    game_id: String,
    scale: Option<u32>,
) -> CommandResult<()> {
    let mut settings = crate::system_profile::for_game(&state, &game_id).await?;
    settings.resolution_scale = scale;
    crate::system_profile::set_for_game(&state, &game_id, &settings).await
}

/// The game's soundtrack files on this PC, playable in the launcher.
#[tauri::command]
pub async fn get_soundtrack(
    app: AppHandle,
    game_id: String,
) -> CommandResult<Vec<crate::soundtrack::Track>> {
    crate::soundtrack::for_game(&app, &game_id).await
}

#[tauri::command]
pub async fn get_speedrun(
    state: State<'_, AppState>,
    game_id: String,
) -> CommandResult<crate::speedrun::SpeedrunView> {
    crate::speedrun::view(&state, &game_id).await
}

#[tauri::command]
pub async fn create_splits(
    state: State<'_, AppState>,
    game_id: String,
    category: String,
    names: Vec<String>,
) -> CommandResult<crate::speedrun::SpeedrunView> {
    crate::speedrun::create(&state, &game_id, &category, &names).await
}

/// Imports a LiveSplit `.lss` or another timer's splits file.
#[tauri::command]
pub async fn import_splits(
    state: State<'_, AppState>,
    game_id: String,
    path: String,
) -> CommandResult<crate::speedrun::SpeedrunView> {
    crate::speedrun::import(&state, &game_id, PathBuf::from(path)).await
}

#[tauri::command]
pub async fn speedrun_action(
    app: AppHandle,
    game_id: String,
    action: crate::speedrun::TimerAction,
) -> CommandResult<crate::speedrun::SpeedrunView> {
    crate::speedrun::act(&app, &game_id, action).await
}

#[tauri::command]
pub async fn get_auto_splitter(
    app: AppHandle,
    game_id: String,
) -> CommandResult<crate::autosplit::AutoSplitterView> {
    crate::autosplit::view(&app, &game_id).await
}

/// Picks the game's auto-splitter from a LiveSplit `.wasm` file.
#[tauri::command]
pub async fn set_auto_splitter(
    app: AppHandle,
    game_id: String,
    path: String,
) -> CommandResult<crate::autosplit::AutoSplitterView> {
    crate::autosplit::set(&app, &game_id, PathBuf::from(path)).await
}

#[tauri::command]
pub async fn remove_auto_splitter(
    app: AppHandle,
    game_id: String,
) -> CommandResult<crate::autosplit::AutoSplitterView> {
    crate::autosplit::remove(&app, &game_id).await
}

#[tauri::command]
pub async fn set_auto_splitter_setting(
    app: AppHandle,
    game_id: String,
    key: String,
    value: crate::autosplit::SettingInput,
) -> CommandResult<crate::autosplit::AutoSplitterView> {
    crate::autosplit::set_setting(&app, &game_id, &key, value).await
}

/// Lets the game's auto-splitter read processes with this name, or stops it.
#[tauri::command]
pub async fn allow_auto_splitter_process(
    app: AppHandle,
    game_id: String,
    name: String,
    is_allowed: bool,
) -> CommandResult<crate::autosplit::AutoSplitterView> {
    crate::autosplit::allow_process(&app, &game_id, &name, is_allowed).await
}

/// A gallery picture's bytes, for the screenshot editor.
#[tauri::command]
pub async fn read_screenshot(
    app: AppHandle,
    state: State<'_, AppState>,
    game_id: String,
    path: String,
) -> CommandResult<tauri::ipc::Response> {
    let bytes = crate::screenshots::read_bytes(&app, &state, &game_id, &path).await?;
    Ok(tauri::ipc::Response::new(bytes))
}

/// The editor's result: raw image bytes, with the game in the
/// `x-patina-game-id` header.
#[tauri::command]
pub async fn save_edited_screenshot(
    state: State<'_, AppState>,
    request: tauri::ipc::Request<'_>,
) -> CommandResult<String> {
    let game_id = request
        .headers()
        .get("x-patina-game-id")
        .and_then(|value| value.to_str().ok())
        .map(str::to_owned)
        .ok_or_else(|| CommandError::new(ErrorCode::InvalidInput, "no game given"))?;
    let tauri::ipc::InvokeBody::Raw(bytes) = request.body() else {
        return Err(CommandError::new(
            ErrorCode::InvalidInput,
            "no picture given",
        ));
    };
    crate::screenshots::save_edited(&state, &game_id, bytes.clone()).await
}

/// Starts or ends game night in Big Picture: no playtime is recorded.
#[tauri::command]
pub fn set_game_night(app: AppHandle, is_on: bool) -> crate::big_picture::BigPictureState {
    crate::big_picture::set_game_night(&app, is_on);
    crate::big_picture::current(&app)
}

/// Seats a local profile on a controller at game night, or makes it a guest.
#[tauri::command]
pub async fn set_game_night_seat(
    app: AppHandle,
    state: State<'_, AppState>,
    controller: usize,
    profile_id: Option<String>,
) -> CommandResult<crate::big_picture::BigPictureState> {
    if let Some(profile_id) = &profile_id {
        let exists = sqlx::query_scalar!("SELECT 1 FROM profiles WHERE id = ?", profile_id)
            .fetch_optional(&state.pool)
            .await?
            .is_some();
        if !exists {
            return Err(CommandError::not_found("profile"));
        }
    }
    crate::big_picture::seat(&app, controller, profile_id)?;
    Ok(crate::big_picture::current(&app))
}

/// A library game's price history from the Depot's IsThereAnyDeal key.
#[tauri::command]
pub async fn get_game_prices(
    state: State<'_, AppState>,
    game_id: String,
) -> CommandResult<Option<patina_core::prices::PriceHistory>> {
    crate::prices::for_game(&state, &game_id).await
}

/// A store game's price history from the Depot's IsThereAnyDeal key.
#[tauri::command]
pub async fn get_catalog_prices(
    state: State<'_, AppState>,
    catalog_id: String,
) -> CommandResult<Option<patina_core::prices::PriceHistory>> {
    crate::prices::for_catalog(&state, &catalog_id).await
}

#[cfg(test)]
mod tests {
    use super::web_address;

    #[test]
    fn opens_only_secure_web_pages() {
        assert!(web_address("https://store.steampowered.com/app/620").is_ok());
        for refused in [
            "http://example.org",
            "file:///etc/passwd",
            "steam://rungameid/620",
            "javascript:alert(1)",
            "/usr/bin/true",
            "--help",
            "",
        ] {
            assert!(web_address(refused).is_err(), "{refused}");
        }
    }
}
