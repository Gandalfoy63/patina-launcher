//! Tauri commands: the only API the launcher UI calls.

use std::path::{Path, PathBuf};
use std::sync::atomic::Ordering;

use patina_core::game::Store;
use tauri::{AppHandle, Emitter, State};
use tauri_plugin_autostart::ManagerExt;

use crate::db;
use crate::error::{CommandError, CommandResult, ErrorCode};
use crate::import::{self, LIBRARY_CHANGED_EVENT};
use crate::library;
use crate::model::{
    Bootstrap, GameDetail, GameSummary, ImportReport, LaunchOptions, LibraryFolder, Profile,
    ProtonDbSummary, RunnerInfo, SystemScan,
};
use crate::settings::Settings;
use crate::state::AppState;

const MAX_PROFILE_NAME_LENGTH: usize = 40;
const SEARCH_RESULT_LIMIT: usize = 50;
pub const PROTON_PROGRESS_EVENT: &str = "proton-install-progress";

#[tauri::command]
pub async fn get_bootstrap(state: State<'_, AppState>) -> CommandResult<Bootstrap> {
    Ok(Bootstrap {
        profiles: list_profiles(&state).await?,
        active_profile_id: state.profile_id(),
        settings: db::load_settings(&state.pool).await?,
        version: env!("CARGO_PKG_VERSION").to_owned(),
        platform: std::env::consts::OS.to_owned(),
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
    let previous = db::load_settings(&state.pool).await?;
    db::save_settings(&state.pool, &settings).await?;
    state
        .close_to_tray
        .store(settings.close_to_tray, Ordering::Relaxed);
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
    library::merge_scan(&state.pool, Store::Manual, Some(Path::new(&path)), &[]).await?;
    let _ = app.emit(LIBRARY_CHANGED_EVENT, ());
    Ok(())
}

#[tauri::command]
pub async fn launch_game(app: AppHandle, game_id: String) -> CommandResult<()> {
    crate::launch::launch_game(&app, &game_id).await
}

#[tauri::command]
pub fn stop_game(state: State<'_, AppState>, game_id: String) -> CommandResult<()> {
    crate::launch::stop_game(&state, &game_id)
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
    crate::runners::install_proton_ge(&state.http, &state.paths.runners_dir, |received, total| {
        let _ = app.emit(PROTON_PROGRESS_EVENT, (received, total));
    })
    .await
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
    import_library(app).await
}

async fn list_profiles(state: &AppState) -> CommandResult<Vec<Profile>> {
    let rows = sqlx::query!(
        r#"SELECT id AS "id!", name, age_limit AS "age_limit: i32", is_child AS "is_child: bool" FROM profiles ORDER BY created_at"#
    )
    .fetch_all(&state.pool)
    .await?;
    Ok(rows
        .into_iter()
        .map(|row| Profile {
            id: row.id,
            name: row.name,
            age_limit: row.age_limit,
            is_child: row.is_child,
        })
        .collect())
}

fn validate_profile_name(name: &str) -> CommandResult<String> {
    let name = name.trim();
    if name.is_empty() || name.chars().count() > MAX_PROFILE_NAME_LENGTH {
        return Err(CommandError::new(
            ErrorCode::InvalidInput,
            "profile names have 1 to 40 characters",
        ));
    }
    Ok(name.to_owned())
}

#[tauri::command]
pub async fn create_profile(state: State<'_, AppState>, name: String) -> CommandResult<Profile> {
    let name = validate_profile_name(&name)?;
    let id = db::create_profile(&state.pool, &name).await?;
    Ok(Profile {
        id,
        name,
        age_limit: None,
        is_child: false,
    })
}

#[tauri::command]
pub async fn rename_profile(
    state: State<'_, AppState>,
    profile_id: String,
    name: String,
) -> CommandResult<()> {
    let name = validate_profile_name(&name)?;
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
) -> CommandResult<()> {
    let exists = sqlx::query_scalar!("SELECT count(*) FROM profiles WHERE id = ?", profile_id)
        .fetch_one(&state.pool)
        .await?
        > 0;
    if !exists {
        return Err(CommandError::not_found("profile"));
    }
    db::set_active_profile(&state.pool, &profile_id).await?;
    *state
        .profile_id
        .write()
        .expect("profile lock is never poisoned") = profile_id;
    let _ = app.emit(LIBRARY_CHANGED_EVENT, ());
    let _ = crate::tray::refresh(&app).await;
    Ok(())
}

#[tauri::command]
pub async fn delete_profile(state: State<'_, AppState>, profile_id: String) -> CommandResult<()> {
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
