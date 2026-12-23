//! Patina launcher backend.

pub mod accounts;
pub mod achievements;
pub mod anticheat;
#[cfg(target_os = "linux")]
mod app_image_swap;
pub mod archives;
pub mod autosplit;
pub mod backup;
pub mod big_picture;
pub mod catalog;
pub mod clips;
pub mod collections;
pub mod combos;
pub mod commands;
pub mod community;
pub mod content;
pub mod controller;
pub mod customize;
pub mod db;
pub mod delta;
pub mod depot;
pub mod depot_system;
pub mod discord;
pub mod discord_login;
pub mod discover;
pub mod display;
pub mod downloads;
pub mod emulator_data;
pub mod emulators;
pub mod encoding;
pub mod error;
pub mod frame_log;
pub mod groups;
pub mod hardware;
pub mod host;
pub mod hotkeys;
pub mod http;
pub mod i18n;
pub mod identify;
pub mod import;
pub mod injection;
pub mod lan;
pub mod lan_share;
pub mod launch;
pub mod launch_scripts;
pub mod library;
pub mod library_watch;
pub mod live;
pub mod mangohud;
#[cfg(target_os = "linux")]
mod menu_entry;
pub mod metadata;
pub mod model;
pub mod modio;
pub mod modpacks;
pub mod mods;
pub mod netplay;
pub mod nexus;
pub mod notifications;
pub mod obs;
pub mod overlay;
pub mod performance;
pub mod picker;
pub mod platform_folders;
mod plugins;
pub mod ports;
pub mod prices;
pub mod profiles;
pub mod progress;
pub mod progression;
pub mod protondb;
pub mod quick_resume;
pub mod recap;
#[cfg(target_os = "linux")]
pub mod relaunch;
pub mod relocate;
pub mod remap;
pub mod remote;
pub mod reorganize;
pub mod restart_gate;
pub mod rom_patches;
pub mod run_check;
pub mod runners;
pub mod saves;
pub mod scans;
pub mod screenshots;
pub mod secrets;
pub mod self_update;
pub mod series;
pub mod session;
pub mod settings;
pub mod setup;
pub mod shared_states;
pub mod sharp_art;
pub mod shortcuts;
pub mod social;
pub mod soundtrack;
pub mod sources;
pub mod speedrun;
pub mod state;
pub mod stats;
pub mod storage;
pub mod store_media;
pub mod sunshine;
pub mod system;
pub mod system_profile;
pub mod tasks;
pub mod themes;
pub mod transfer;
pub mod tray;
pub mod update_guard;
mod update_log;
#[cfg(target_os = "linux")]
pub mod update_supervisor;
pub mod updates;
#[cfg(target_os = "linux")]
pub mod web_engine;
#[cfg(target_os = "linux")]
mod web_recovery;

use std::collections::HashMap;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex, RwLock};
use std::time::Duration;

use tauri::{AppHandle, Emitter, Manager, RunEvent, WindowEvent};
use tauri_plugin_deep_link::DeepLinkExt;
use tracing_subscriber::layer::SubscriberExt;
use tracing_subscriber::util::SubscriberInitExt;
use tracing_subscriber::{EnvFilter, Layer};

use crate::state::{AppPaths, AppState};

pub(crate) const DATABASE_FILE: &str = "patina.db";
const LOG_FILTER_VARIABLE: &str = "PATINA_LOG";
const MINIMIZED_FLAG: &str = "--minimized";
/// Prints the version and stops. Never remove it: each installed Patina asks
/// the next one with this flag before it lets that one replace it.
pub(crate) const SELF_CHECK_FLAG: &str = "--self-check";
const AUTO_SCAN_CHECK_INTERVAL: Duration = Duration::from_secs(60);

/// Builds and runs the launcher until the user quits.
#[cfg(windows)]
pub use mods::usvfs_dir;

/// Answers `patina --self-check`, which the installed Patina asks a new one
/// before it lets it replace itself. Call first in `main`. Whether it did.
pub fn answers_self_check() -> bool {
    let is_asked = std::env::args_os()
        .nth(1)
        .is_some_and(|argument| argument == SELF_CHECK_FLAG);
    if is_asked {
        println!("{}", update_guard::VERSION);
    }
    is_asked
}

fn start_logging() {
    let filter =
        EnvFilter::try_from_env(LOG_FILTER_VARIABLE).unwrap_or_else(|_| EnvFilter::new("info"));
    let update_log = match update_guard::folder() {
        Ok(folder) => update_log::layer(&folder),
        Err(error) => {
            eprintln!("Patina keeps no update log: {error}");
            None
        }
    };
    tracing_subscriber::registry()
        .with(tracing_subscriber::fmt::layer().with_filter(filter))
        .with(update_log)
        .init();
}

pub fn run() -> anyhow::Result<()> {
    start_logging();

    let mut builder = tauri::Builder::default();
    if let Some(updater) = self_update::plugin() {
        builder = builder.plugin(updater);
    }
    let app = builder
        .register_asynchronous_uri_scheme_protocol(
            soundtrack::TRACK_SCHEME,
            |context, request, responder| {
                let app = context.app_handle().clone();
                tauri::async_runtime::spawn(async move {
                    responder.respond(soundtrack::stream(&app, request).await);
                });
            },
        )
        .plugin(tauri_plugin_single_instance::init(
            |app, arguments, _cwd| {
                if let Some(link) = arguments.iter().find(|argument| nexus::is_link(argument)) {
                    // "Mod manager download" on the Nexus Mods website.
                    nexus::open_link(app, link);
                } else if arguments
                    .iter()
                    .any(|argument| argument == clips::SAVE_CLIP_FLAG)
                {
                    // A desktop shortcut for Wayland, where global shortcuts do not reach apps.
                    clips::request_save(app, clips::ClipTrigger::Hotkey);
                } else if arguments
                    .iter()
                    .any(|argument| argument == overlay::SCREENSHOT_FLAG)
                {
                    // From the overlay drawn inside a game, or a desktop shortcut.
                    overlay::request_screenshot(app);
                } else if arguments
                    .iter()
                    .any(|argument| argument == overlay::OVERLAY_FLAG)
                {
                    overlay::toggle(app);
                } else if arguments
                    .iter()
                    .any(|argument| argument == big_picture::BIG_PICTURE_FLAG)
                {
                    big_picture::set(app, true);
                } else {
                    tray::show_main_window(app);
                }
            },
        ))
        .plugin(tauri_plugin_deep_link::init())
        .plugin(tauri_plugin_opener::init())
        .plugin(tauri_plugin_dialog::init())
        .plugin(tauri_plugin_notification::init())
        .plugin(hotkeys::plugin())
        .plugin(
            tauri_plugin_autostart::Builder::new()
                .args([MINIMIZED_FLAG])
                .build(),
        )
        .setup(|app| {
            setup(app.handle())?;
            #[cfg(target_os = "linux")]
            web_recovery::install(app.handle());
            Ok(())
        })
        .on_window_event(|window, event| {
            if let WindowEvent::CloseRequested { api, .. } = event {
                let state = window.state::<AppState>();
                if state.close_to_tray.load(Ordering::Relaxed)
                    && tray::is_installed(window.app_handle())
                {
                    api.prevent_close();
                    let _ = window.hide();
                }
            }
        })
        .invoke_handler(tauri::generate_handler![
            commands::get_bootstrap,
            commands::open_link,
            commands::update_settings,
            commands::list_games,
            commands::get_game,
            commands::search_games,
            commands::import_library,
            commands::list_library_folders,
            commands::add_library_folder,
            commands::remove_library_folder,
            commands::list_platform_folder_presets,
            commands::create_platform_folders,
            commands::depot_status,
            commands::link_depot,
            commands::unlink_depot,
            commands::sync_depot,
            commands::list_downloads,
            commands::start_download,
            commands::update_game,
            commands::depot_requests,
            commands::depot_game_in_library,
            commands::list_notifications,
            commands::mark_notifications_read,
            commands::clear_notifications,
            commands::create_depot_request,
            commands::depot_open_request,
            commands::withdraw_depot_request,
            commands::pause_download,
            commands::resume_download,
            commands::cancel_download,
            commands::move_download,
            commands::clear_downloads,
            commands::report_utc_offset,
            commands::take_pending_depot_link,
            commands::get_setup_plan,
            commands::run_setup_step,
            commands::finish_setup,
            commands::launch_game,
            commands::install_from_store,
            commands::stop_game,
            commands::save_launch_options,
            commands::list_runners,
            commands::install_proton_ge,
            commands::get_protondb,
            commands::create_shortcut,
            commands::scan_system,
            commands::complete_onboarding,
            commands::create_profile,
            commands::rename_profile,
            commands::switch_profile,
            commands::delete_profile,
            commands::set_profile_limits,
            commands::set_profile_pin,
            commands::get_discover,
            commands::refresh_catalog,
            commands::get_catalog_game,
            commands::get_store_media,
            commands::get_recent_unlocks,
            commands::set_wishlisted,
            commands::get_wishlist,
            commands::get_calendar,
            commands::get_taste,
            commands::set_taste_weight,
            commands::set_favourite,
            commands::get_favourite_candidates,
            commands::set_completion,
            commands::get_completion,
            commands::get_library_stats,
            commands::get_game_history,
            commands::set_feedback,
            commands::get_feedback,
            commands::list_emulators,
            commands::install_emulator,
            commands::uninstall_emulator,
            commands::import_system_file,
            commands::depot_system_files,
            commands::install_system_file_from_depot,
            commands::list_dats,
            commands::import_dat,
            commands::remove_dat,
            commands::get_accounts,
            commands::steam_sign_in,
            commands::steam_sign_out,
            commands::set_retroachievements_user,
            commands::remove_retroachievements_user,
            commands::get_secret_status,
            commands::set_secret,
            commands::remove_secret,
            commands::refresh_metadata,
            commands::plan_reorganization,
            commands::apply_reorganization,
            commands::get_reorganization_undo,
            commands::undo_reorganization,
            commands::get_saves,
            commands::back_up_saves,
            commands::restore_saves,
            commands::get_achievements,
            commands::set_self_reported_achievement,
            commands::get_big_picture,
            commands::set_big_picture,
            commands::get_system_info,
            commands::power_action,
            commands::install_session,
            commands::remove_session,
            commands::add_to_app_menu,
            commands::get_people,
            commands::get_person,
            commands::get_my_social_profile,
            commands::update_social_profile,
            commands::update_privacy,
            commands::set_game_hidden,
            commands::add_friend,
            commands::remove_friend,
            commands::report_activity,
            commands::get_feed,
            commands::create_post,
            commands::remove_activity,
            commands::react_to_activity,
            commands::get_comments,
            commands::add_comment,
            commands::delete_comment,
            commands::get_reviews,
            commands::save_review,
            commands::delete_review,
            commands::get_chat_status,
            commands::get_conversations,
            commands::get_conversation,
            commands::send_chat_message,
            commands::mark_conversation_read,
            commands::delete_chat_message,
            commands::report_chat_message,
            commands::set_chat_blocked,
            commands::get_netplay_info,
            commands::host_netplay,
            commands::invite_friends,
            commands::get_invites,
            commands::accept_invite,
            commands::decline_invite,
            commands::get_discord_login,
            commands::start_discord_login,
            commands::get_depot_quota,
            commands::check_app_update,
            commands::get_groups,
            commands::get_group,
            commands::create_group,
            commands::update_group,
            commands::delete_group,
            commands::join_group,
            commands::invite_to_group,
            commands::cancel_group_invite,
            commands::remove_group_member,
            commands::set_group_role,
            commands::set_group_game,
            commands::get_group_messages,
            commands::send_group_message,
            commands::mark_group_read,
            commands::delete_group_message,
            commands::get_group_events,
            commands::get_upcoming_events,
            commands::create_group_event,
            commands::update_group_event,
            commands::delete_group_event,
            commands::answer_group_event,
            commands::get_group_leaderboard,
            commands::get_game_leaderboard,
            commands::get_challenges,
            commands::create_challenge,
            commands::delete_challenge,
            commands::get_clips,
            commands::delete_clip,
            commands::save_clip,
            commands::get_recorder_status,
            commands::install_ffmpeg,
            commands::get_overlay_state,
            commands::hide_overlay,
            commands::take_screenshot,
            commands::get_overlay_support,
            commands::set_overlay_injection,
            commands::list_plugins,
            commands::install_plugin,
            commands::approve_plugin,
            commands::set_plugin_enabled,
            commands::remove_plugin,
            commands::get_game_mods,
            commands::install_mod_file,
            commands::set_mod_enabled,
            commands::set_mod_order,
            commands::remove_mod,
            commands::create_mod_profile,
            commands::rename_mod_profile,
            commands::activate_mod_profile,
            commands::delete_mod_profile,
            commands::get_modio_status,
            commands::link_modio_game,
            commands::search_modio_mods,
            commands::install_modio_mod,
            commands::get_nexus_status,
            commands::nexus_sign_in,
            commands::nexus_sign_out,
            commands::link_nexus_game,
            commands::list_modpacks,
            commands::get_modpack,
            commands::get_modpack_draft,
            commands::publish_modpack,
            commands::delete_modpack,
            commands::rate_modpack,
            commands::get_hardware_info,
            commands::get_emulator_data,
            commands::list_shader_caches,
            commands::share_shader_cache,
            commands::install_shader_cache,
            commands::restore_shader_cache,
            commands::delete_shader_cache,
            commands::list_emulator_configs,
            commands::apply_emulator_config,
            commands::clear_emulator_config,
            commands::share_emulator_config,
            commands::update_emulator_config,
            commands::delete_emulator_config,
            commands::rate_emulator_config,
            commands::get_performance_tools,
            commands::install_mangohud,
            commands::list_performance_reports,
            commands::delete_performance_report,
            commands::share_performance_report,
            commands::get_game_performance,
            commands::check_can_run,
            commands::get_progression,
            commands::add_goal,
            commands::delete_goal,
            commands::get_launch_scripts,
            commands::save_launch_scripts,
            commands::get_controller_combos,
            commands::save_game_controller_combos,
            commands::get_remap_status,
            commands::get_game_layout,
            commands::save_game_layout,
            commands::list_shared_layouts,
            commands::share_layout,
            commands::use_shared_layout,
            commands::rate_shared_layout,
            commands::delete_shared_layout,
            commands::list_depot_builds,
            commands::install_depot_version,
            commands::pick_games,
            commands::get_space_forecast,
            commands::get_move_suggestions,
            commands::get_movable_game,
            commands::move_game,
            commands::get_game_archive,
            commands::get_system_capabilities,
            commands::get_soundtrack,
            commands::read_screenshot,
            commands::set_game_night,
            commands::set_game_night_seat,
            commands::get_game_prices,
            commands::get_catalog_prices,
            commands::save_edited_screenshot,
            commands::get_speedrun,
            commands::create_splits,
            commands::import_splits,
            commands::speedrun_action,
            commands::get_auto_splitter,
            commands::set_auto_splitter,
            commands::remove_auto_splitter,
            commands::set_auto_splitter_setting,
            commands::allow_auto_splitter_process,
            commands::send_quick_state,
            commands::set_quick_power,
            commands::set_quick_fps_limit,
            commands::set_quick_hud,
            commands::set_quick_power_limit,
            commands::set_quick_resolution_scale,
            commands::get_game_system_settings,
            commands::set_game_system_settings,
            commands::export_game_to_drive,
            commands::inspect_drive_game,
            commands::install_from_drive,
            commands::archive_game,
            commands::restore_game,
            commands::delete_game_archive,
            commands::get_obs_scenes,
            commands::get_now_playing_path,
            commands::list_my_devices,
            commands::wake_device,
            commands::get_sunshine_status,
            commands::register_sunshine_games,
            commands::unregister_sunshine_games,
            commands::get_game_ports,
            commands::install_native_port,
            commands::uninstall_native_port,
            commands::get_game_scans,
            commands::get_scan_file,
            commands::open_scan_manual,
            commands::read_scan_manual,
            commands::get_series_games,
            commands::get_game_save_states,
            commands::send_save_state,
            commands::install_save_state,
            commands::delete_save_state,
            commands::get_shader_pack_status,
            commands::install_shader_pack,
            commands::get_game_display_filter,
            commands::set_game_display_filter,
            commands::list_rom_patches,
            commands::add_rom_patch,
            commands::set_active_rom_patch,
            commands::delete_rom_patch,
            commands::resume_game,
            commands::get_quick_resume,
            commands::delete_quick_resume,
            commands::spin_backlog_roulette,
            commands::skip_game_tonight,
            commands::get_modpack_comments,
            commands::add_modpack_comment,
            commands::delete_modpack_comment,
            commands::install_modpack,
            commands::get_year_in_review,
            commands::get_review_years,
            commands::get_personal_recap,
            commands::get_depot_recap,
            commands::get_public_link,
            commands::create_public_link,
            commands::delete_public_link,
            commands::export_backup,
            commands::import_backup,
            commands::get_screenshots,
            commands::add_screenshots,
            commands::delete_screenshot,
            commands::upload_screenshot,
            commands::download_screenshot,
            commands::delete_depot_screenshot,
            commands::get_game_community,
            commands::get_game_compatibility,
            commands::save_compat_report,
            commands::delete_compat_report,
            commands::list_themes,
            commands::import_theme,
            commands::delete_theme,
            commands::edit_game,
            commands::set_game_art,
            commands::reset_game_edit,
            commands::list_collections,
            commands::create_collection,
            commands::rename_collection,
            commands::delete_collection,
            commands::set_collection_member,
            commands::install_app_update,
            commands::get_app_update,
            commands::repair_app,
            commands::cancel_app_update,
            commands::dismiss_app_update,
            commands::show_app_update,
            commands::open_app_update_log,
            commands::confirm_app_started,
        ])
        .build(tauri::generate_context!())?;

    app.run(|_app, event| {
        if let RunEvent::ExitRequested { .. } = event {
            tracing::info!("Patina is closing");
        } else if let RunEvent::Exit = event {
            update_guard::closing();
        }
    });
    Ok(())
}

/// Opens the library. After a failed update, the copy from before it steps in
/// when the newer version left one that this version cannot read.
fn open_database(path: &std::path::Path) -> anyhow::Result<sqlx::SqlitePool> {
    let folder = update_guard::folder()?;
    // Nothing would tell a library that is gone from a first start.
    if !path.try_exists()? && update_guard::restore_database(&folder, path)? {
        tracing::warn!("the library was missing after an update that failed");
    }
    let error = match tauri::async_runtime::block_on(open_and_migrate(path, &folder)) {
        Ok(pool) => return Ok(pool),
        Err(error) => error,
    };
    tracing::error!(%error, "could not open the library");
    if !db::is_unreadable(&error) || !update_guard::restore_database(&folder, path)? {
        return Err(error.into());
    }
    Ok(tauri::async_runtime::block_on(open_and_migrate(
        path, &folder,
    ))?)
}

/// Copies the library before this version changes its layout, unless the update
/// did: an older Patina may not open it afterwards.
async fn open_and_migrate(
    path: &std::path::Path,
    folder: &std::path::Path,
) -> Result<sqlx::SqlitePool, sqlx::Error> {
    let pool = db::connect(path).await?;
    if let Some(schema) = db::schema_to_change(&pool).await?
        && !update_guard::has_library_copy(folder, update_guard::VERSION)
        && let Err(error) = keep_library_copy(&pool, folder, schema).await
    {
        // No reason to stay closed: a change that fails is undone by SQLite.
        tracing::error!(%error, "could not copy the library before changing it");
    }
    db::migrate(pool).await
}

async fn keep_library_copy(
    pool: &sqlx::SqlitePool,
    folder: &std::path::Path,
    schema: i64,
) -> anyhow::Result<()> {
    std::fs::create_dir_all(folder)?;
    let copy = update_guard::library_copy_path(folder, update_guard::VERSION, schema);
    let partial = copy.with_extension("part");
    update_guard::remove_if_there(&partial)?;
    let written = async {
        db::copy_to(pool, &partial).await?;
        std::fs::File::options()
            .write(true)
            .open(&partial)?
            .sync_all()?;
        std::fs::rename(&partial, &copy)?;
        anyhow::Ok(())
    };
    if let Err(error) = written.await {
        update_guard::remove_if_there(&partial)?;
        return Err(error);
    }
    update_guard::note_library_copy(folder, copy)?;
    tracing::info!(schema, "copied the library before changing it");
    Ok(())
}

fn setup(app: &AppHandle) -> anyhow::Result<()> {
    let paths = AppPaths::new(app.path().app_data_dir()?);
    paths.create_all()?;

    let pool = open_database(&paths.data_dir.join(DATABASE_FILE))?;
    let profile_id = tauri::async_runtime::block_on(db::ensure_active_profile(&pool))?;
    let settings = tauri::async_runtime::block_on(db::load_settings(&pool))?;

    app.manage(AppState {
        pool,
        search: Arc::new(patina_search::SearchIndex::new()?),
        http: state::http_client(),
        paths,
        profile_id: RwLock::new(profile_id),
        running: Mutex::new(HashMap::new()),
        close_to_tray: AtomicBool::new(settings.close_to_tray),
        import_lock: tokio::sync::Mutex::new(()),
        background_lock: tokio::sync::Mutex::new(()),
        pin_attempts: Mutex::new(profiles::PinAttempts::default()),
        catalog_lock: tokio::sync::Mutex::new(()),
        library_watch: library_watch::LibraryWatch::default(),
        downloads: downloads::DownloadControl::default(),
        app_update: self_update::UpdateControl::default(),
        restart_gate: restart_gate::RestartGate::default(),
        pending_depot_link: Mutex::new(None),
        discord_login: discord_login::PendingLogin::default(),
        notifications: notifications::Feed::default(),
        live_restart: tokio::sync::Notify::new(),
        depot_sync_lock: tokio::sync::Mutex::new(()),
        depot_sync_queued: AtomicBool::new(false),
        saves: saves::SaveControl::default(),
        lan: lan_share::LanControl::default(),
        big_picture: big_picture::BigPictureControl::default(),
        social: social::SocialControl::default(),
        discord: discord::DiscordControl::start(),
        clips: clips::ClipControl::default(),
        combos: combos::ComboControl::default(),
        remap: remap::RemapControl::default(),
    });
    app.state::<AppState>()
        .combos
        .set_global(&settings.controller_combos);
    hotkeys::apply(app, &settings);
    app.state::<AppState>().big_picture.set_triggers(&settings);
    // Coming back from an update, Patina shows itself however it was started
    // before: Windows starts it with the old arguments.
    let restart = update_guard::folder()
        .ok()
        .and_then(|folder| update_guard::take_restart(&folder));
    let is_updated = restart.is_some();
    let is_autostart = !is_updated && std::env::args().any(|argument| argument == MINIMIZED_FLAG);
    let is_big_picture_start = std::env::args()
        .any(|argument| argument == big_picture::BIG_PICTURE_FLAG)
        || big_picture::is_session()
        || restart == Some(true)
        || (is_autostart && settings.big_picture_at_login);

    if is_big_picture_start {
        big_picture::set(app, true);
    } else if is_autostart && let Some(window) = app.get_webview_window("main") {
        let _ = window.hide();
    }
    big_picture::start_watchers(app);
    // A first launch left before setup finishes must not install itself at login.
    if settings.is_onboarded {
        commands::apply_autostart(app, settings.start_with_os);
    }
    register_deep_links(app, is_updated);
    #[cfg(target_os = "linux")]
    menu_entry::start(app);
    controller::start_quit_combo_watcher(app.clone());
    tauri::async_runtime::spawn(downloads::run_worker(app.clone()));
    let recover_app = app.clone();
    tauri::async_runtime::spawn(async move {
        crate::system_profile::recover(&recover_app.state::<AppState>()).await;
    });
    tauri::async_runtime::spawn(depot_sync_loop(app.clone()));
    tauri::async_runtime::spawn(live::run(app.clone()));
    tauri::async_runtime::spawn(lan_share::run(app.clone()));
    tauri::async_runtime::spawn(social::run(app.clone()));
    tauri::async_runtime::spawn(self_update::run(app.clone()));
    tauri::async_runtime::spawn(screenshots::run(app.clone()));
    tauri::async_runtime::spawn(progress::run(app.clone()));
    tauri::async_runtime::spawn(recap::run(app.clone()));
    tauri::async_runtime::spawn(clips::run(app.clone()));
    tauri::async_runtime::spawn(remote::run(app.clone()));
    tauri::async_runtime::spawn(forward_notifications(app.clone()));

    let handle = app.clone();
    tauri::async_runtime::spawn(async move {
        if let Err(error) = allow_library_artwork(&handle).await {
            tracing::warn!(?error, "could not allow library folders for artwork");
        }
        if let Err(error) = library_watch::remember(&handle.state::<AppState>()).await {
            tracing::warn!(?error, "could not note the library as it starts");
        }
        if let Err(error) = import::reindex(&handle.state::<AppState>()).await {
            tracing::warn!(?error, "could not build the search index");
        }
        if let Err(error) = tray::install(&handle).await {
            tracing::warn!(?error, "could not create the tray icon");
        }
        auto_scan_loop(handle, settings.is_onboarded).await;
    });
    Ok(())
}

async fn allow_library_artwork(app: &AppHandle) -> error::CommandResult<()> {
    let state = app.state::<AppState>();
    let folders = sqlx::query_scalar!("SELECT path FROM library_folders")
        .fetch_all(&state.pool)
        .await?;
    for folder in folders {
        import::allow_artwork_folder(app, std::path::Path::new(&folder));
    }
    Ok(())
}

/// How often the linked Depot's catalog is synced, to find new games and
/// new builds of installed ones.
const DEPOT_SYNC_INTERVAL: std::time::Duration = std::time::Duration::from_secs(15 * 60);
/// Leaves startup work (scans, artwork) a head start.
const DEPOT_SYNC_DELAY: std::time::Duration = std::time::Duration::from_secs(10);

/// Syncs the linked Depot shortly after startup, then every
/// `DEPOT_SYNC_INTERVAL`. An unreachable Depot is logged and tried again.
async fn depot_sync_loop(app: AppHandle) {
    tokio::time::sleep(DEPOT_SYNC_DELAY).await;
    loop {
        let state = app.state::<AppState>();
        match depot::status(&state.pool, &state.profile_id()).await {
            Ok(status) if status.is_linked => live::request_sync(&app),
            Ok(_) => {}
            Err(error) => tracing::warn!(?error, "could not read the Depot link"),
        }
        tokio::time::sleep(DEPOT_SYNC_INTERVAL).await;
    }
}

/// Syncs the Depot catalog, then refreshes search and the library views.
/// Callers hold `depot_sync_lock`.
pub async fn sync_depot_now(app: &AppHandle) -> error::CommandResult<usize> {
    let state = app.state::<AppState>();
    let count = depot::sync_catalog(&state).await?;
    import::reindex(&state).await?;
    // Remote installs need the catalog the sync just brought, and the
    // Depot this PC's folders and free space.
    if let Err(error) = remote::report_device(&state).await {
        tracing::warn!(?error, "could not report this PC to the Depot");
    }
    if let Err(error) = remote::take_queue(&state).await {
        tracing::warn!(?error, "could not take this PC's remote installs");
    }
    library_watch::announce_changes(app).await?;
    Ok(count)
}

/// Hands each new notification to the UI, and to the desktop when the
/// window is not in front and the setting for its kind is on.
async fn forward_notifications(app: AppHandle) {
    use tauri_plugin_notification::NotificationExt;
    let mut receiver = app.state::<AppState>().notifications.subscribe();
    loop {
        let notification = match receiver.recv().await {
            Ok(notification) => notification,
            Err(tokio::sync::broadcast::error::RecvError::Lagged(_)) => continue,
            Err(tokio::sync::broadcast::error::RecvError::Closed) => return,
        };
        let _ = app.emit(notifications::NOTIFICATION_EVENT, &notification);
        let is_in_front = app.get_webview_window("main").is_some_and(|window| {
            window.is_visible().unwrap_or(false) && window.is_focused().unwrap_or(false)
        });
        if is_in_front {
            continue;
        }
        let settings = match db::load_settings(&app.state::<AppState>().pool).await {
            Ok(settings) => settings,
            Err(error) => {
                tracing::warn!(?error, "could not read the notification settings");
                continue;
            }
        };
        let Some((title, body)) = notifications::desktop_text(&settings, &notification.body) else {
            continue;
        };
        if let Err(error) = app.notification().builder().title(title).body(body).show() {
            tracing::warn!(%error, "could not show a desktop notification");
        }
    }
}

/// Imports at startup, then again every `auto_scan_minutes` while enabled.
async fn auto_scan_loop(app: AppHandle, is_onboarded: bool) {
    let mut last_scan: Option<tokio::time::Instant> = None;
    let mut should_scan_now = is_onboarded;
    loop {
        let settings = db::load_settings(&app.state::<AppState>().pool)
            .await
            .unwrap_or_default();
        let interval = Duration::from_secs(u64::from(settings.auto_scan_minutes) * 60);
        let is_due = last_scan.is_none_or(|last| last.elapsed() >= interval);
        if settings.is_onboarded && (should_scan_now || settings.auto_scan && is_due) {
            if let Err(error) = import::import_all(&app).await {
                tracing::warn!(?error, "automatic library scan failed");
            }
            let _ = tray::refresh(&app).await;
            last_scan = Some(tokio::time::Instant::now());
            should_scan_now = false;
        }
        tokio::time::sleep(AUTO_SCAN_CHECK_INTERVAL).await;
    }
}

/// `is_updated`: the link in the arguments was opened before the restart.
fn register_deep_links(app: &AppHandle, is_updated: bool) {
    // Registration writes OS handler entries, so debug builds leave the system alone.
    #[cfg(all(not(debug_assertions), any(windows, target_os = "linux")))]
    if let Err(error) = app.deep_link().register_all() {
        tracing::warn!(%error, "could not register the patina:// link handler");
    }

    // nxm:// is registered at run time, so the plugin leaves its links to us.
    if !is_updated && let Some(link) = std::env::args().find(|argument| nexus::is_link(argument)) {
        nexus::open_link(app, &link);
    }

    let handle = app.clone();
    app.deep_link().on_open_url(move |event| {
        for url in event.urls() {
            open_launch_link(&handle, url.as_str());
        }
    });
    if !is_updated && let Ok(Some(urls)) = app.deep_link().get_current() {
        for url in urls {
            open_launch_link(app, url.as_str());
        }
    }
}

/// Sent to the UI, which asks before linking: a link from a web page must
/// never link a Depot silently.
pub const DEPOT_LINK_EVENT: &str = "depot-link";

fn open_launch_link(app: &AppHandle, url: &str) {
    if url.starts_with(patina_core::discord::LOGIN_LINK_PREFIX) {
        if let Some(window) = app.get_webview_window("main") {
            let _ = window.show();
            let _ = window.set_focus();
        }
        let app = app.clone();
        let url = url.to_owned();
        tauri::async_runtime::spawn(async move { discord_login::finish(&app, &url).await });
        return;
    }
    if url.starts_with("patina://depot/link?") {
        if let Some(window) = app.get_webview_window("main") {
            let _ = window.show();
            let _ = window.set_focus();
        }
        *app.state::<AppState>()
            .pending_depot_link
            .lock()
            .expect("link lock is never poisoned") = Some(url.to_owned());
        let _ = app.emit(DEPOT_LINK_EVENT, url.to_owned());
        return;
    }
    let Some(game_id) = shortcuts::game_id_from_url(url) else {
        return;
    };
    let app = app.clone();
    let game_id = game_id.to_owned();
    tauri::async_runtime::spawn(async move {
        if let Err(error) = launch::launch_game(&app, &game_id).await {
            tracing::warn!(?error, "could not launch a game from a link");
        }
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The newest migration 0.1.5 knows.
    const OLDER_SCHEMA: i64 = 38;

    async fn older_library(path: &std::path::Path) -> String {
        let pool = db::open_older(path, OLDER_SCHEMA).await;
        let profile = db::create_profile(&pool, "Player").await.unwrap();
        pool.close().await;
        profile
    }

    #[tokio::test]
    async fn copies_an_older_library_before_changing_it() {
        let folder = tempfile::tempdir().unwrap();
        let updates = folder.path().join("update");
        let path = folder.path().join("patina.db");
        let profile = older_library(&path).await;
        let pool = open_and_migrate(&path, &updates).await.unwrap();
        assert_eq!(db::ensure_active_profile(&pool).await.unwrap(), profile);
        assert_eq!(db::schema_to_change(&pool).await.unwrap(), None);

        let copy = update_guard::library_copy_path(&updates, update_guard::VERSION, OLDER_SCHEMA);
        assert_eq!(
            update_guard::read(&updates).library_copies,
            std::slice::from_ref(&copy)
        );
        // Still what 0.1.5 knows, with everything in it.
        let copied = db::connect(&copy).await.unwrap();
        assert_eq!(
            db::schema_to_change(&copied).await.unwrap(),
            Some(OLDER_SCHEMA)
        );
        assert_eq!(db::ensure_active_profile(&copied).await.unwrap(), profile);

        // Nothing to change the second time, so nothing to copy.
        std::fs::remove_file(&copy).unwrap();
        pool.close().await;
        open_and_migrate(&path, &updates).await.unwrap();
        assert!(!copy.exists());
    }

    #[tokio::test]
    async fn a_library_that_cannot_be_copied_still_opens() {
        let folder = tempfile::tempdir().unwrap();
        let path = folder.path().join("patina.db");
        let profile = older_library(&path).await;
        let blocked = folder.path().join("update");
        std::fs::write(&blocked, "a file where the folder should be").unwrap();
        let pool = open_and_migrate(&path, &blocked).await.unwrap();
        assert_eq!(db::ensure_active_profile(&pool).await.unwrap(), profile);
    }
}
