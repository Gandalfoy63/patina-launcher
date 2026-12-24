//! Launching games and recording play sessions.

use patina_core::netplay::{NetplaySession, is_valid_session};
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::Duration;

use patina_core::game::{Runner, Store};
use sysinfo::{ProcessRefreshKind, ProcessesToUpdate, RefreshKind, System, UpdateKind};
use tauri::{AppHandle, Emitter, Manager};

use crate::db::{self, now_seconds};
use crate::emulators;
use crate::error::{CommandError, CommandResult, ErrorCode};
use crate::launch_progress::{self, LaunchStep, Started};
use crate::library;
use crate::model::{LaunchOptions, SessionEvent};
use crate::restart_gate::Work;
use crate::runners::{self, WindowsLaunch};
use crate::state::{AppState, RunningGame};

pub const SESSION_EVENT: &str = "session";
/// Sessions shorter than this are crashes or misclicks, not play.
const MIN_SESSION_SECONDS: i64 = 30;
const PROCESS_POLL_INTERVAL: Duration = Duration::from_secs(5);
/// How long a store client may take to start the game.
const STORE_START_GRACE: Duration = Duration::from_secs(180);

pub(crate) struct SourceRow {
    store: String,
    install_path: Option<String>,
    pub(crate) launch_kind: Option<String>,
    pub(crate) launch_target: Option<String>,
    launch_arguments: String,
    launch_working_directory: Option<String>,
}

/// Stops a remapping started for a launch that then failed.
struct RemapGuard<'a> {
    state: &'a AppState,
    game_id: &'a str,
    is_armed: bool,
}

impl Drop for RemapGuard<'_> {
    fn drop(&mut self) {
        if self.is_armed {
            crate::remap::after_session(self.state, self.game_id);
        }
    }
}

enum Tracking {
    Child(tokio::process::Child),
    Folder(PathBuf),
}

/// The game folder to follow when `executable` lives outside it.
fn store_client_folder(executable: &Path, install_path: Option<&str>) -> Option<PathBuf> {
    let folder = PathBuf::from(install_path?);
    (!executable.starts_with(&folder)).then_some(folder)
}

/// Opens the store app that can install a game the user owns there.
pub async fn install_from_store(app: &AppHandle, game_id: &str) -> CommandResult<()> {
    let state = app.state::<AppState>();
    let sources = sqlx::query!(
        "SELECT store, external_id FROM game_sources WHERE game_id = ? AND is_installed = 0 ORDER BY store",
        game_id
    )
    .fetch_all(&state.pool)
    .await?;
    let uri = sources
        .iter()
        .filter_map(|source| {
            let store = Store::from_id(&source.store)?;
            patina_importers::store_install_uri(store, &source.external_id)
        })
        .next()
        .ok_or_else(|| {
            CommandError::new(ErrorCode::NotInstalled, "no store can install this game")
        })?;
    crate::host::open_url(app, &uri)
        .map_err(|error| CommandError::new(ErrorCode::LaunchFailed, error.to_string()))
}

pub async fn launch_game(app: &AppHandle, game_id: &str) -> CommandResult<()> {
    launch_with(app, game_id, None, false).await
}

/// Starts a game, optionally hosting or joining netplay in its emulator, or
/// from its quick-resume state.
pub async fn launch_with(
    app: &AppHandle,
    game_id: &str,
    netplay: Option<NetplaySession>,
    is_resume: bool,
) -> CommandResult<()> {
    let state = app.state::<AppState>();
    // Until the game counts as running, which an update waits for by itself.
    let _work = state.restart_gate.enter()?;
    if state.is_running(game_id) {
        return Err(CommandError::new(
            ErrorCode::AlreadyRunning,
            "the game is already running",
        ));
    }
    let launched = prepare_and_start(app, game_id, netplay, is_resume).await;
    if launched.is_err() {
        launch_progress::tell(app, game_id, None);
    }
    launched
}

async fn prepare_and_start(
    app: &AppHandle,
    game_id: &str,
    netplay: Option<NetplaySession>,
    is_resume: bool,
) -> CommandResult<()> {
    let state = app.state::<AppState>();
    launch_progress::tell(app, game_id, Some(LaunchStep::CheckingSaves));
    // Newest save wins: a newer snapshot from the Depot replaces the files
    // here, which are snapshotted first. The game still starts when the
    // Depot is away.
    if let Err(error) = crate::saves::before_launch(app, game_id).await {
        tracing::warn!(%error, "could not check the Depot for newer saves");
    }
    launch_progress::tell(app, game_id, Some(LaunchStep::Preparing));
    crate::launch_scripts::before_launch(&state.pool, game_id).await?;
    // The display mode and power profile change before the game opens, and
    // go back if it does not start.
    crate::system_profile::before_launch(&state, game_id).await;
    let started = start(app, game_id, netplay, is_resume).await;
    if started.is_err() {
        crate::system_profile::after_session(&state, game_id).await;
    }
    started
}

async fn start(
    app: &AppHandle,
    game_id: &str,
    netplay: Option<NetplaySession>,
    is_resume: bool,
) -> CommandResult<()> {
    let state = app.state::<AppState>();
    let options = library::load_launch_options(&state.pool, game_id).await?;
    let source = pick_source(&state, game_id, &options).await?;
    let kind = source.launch_kind.as_deref().unwrap_or_default();
    if netplay.is_some() && kind != "rom" {
        return Err(CommandError::new(
            ErrorCode::InvalidInput,
            "netplay is only for emulated games",
        ));
    }
    let target = source
        .launch_target
        .clone()
        .ok_or_else(|| CommandError::new(ErrorCode::NotInstalled, "no launch target"))?;

    let mut performance = None;
    let mut has_cheats = false;
    // Store URIs start the game elsewhere, so there is nothing to remap.
    let remap_environment = if kind == "uri" {
        Vec::new()
    } else {
        crate::remap::before_launch(&state, game_id).await
    };
    let mut remap_guard = RemapGuard {
        state: &state,
        game_id,
        is_armed: true,
    };
    let mut combos = patina_core::controller::HotkeyCombos::default();
    let mut quits_on_combo = false;
    let is_windows_on_linux = cfg!(target_os = "linux")
        && kind == "executable"
        && options.runner != Some(Runner::Native)
        && Path::new(&target)
            .extension()
            .is_some_and(|extension| extension.eq_ignore_ascii_case("exe"));
    let mut is_first_windows_start = false;
    let tracking = match kind {
        "uri" => {
            crate::host::open_url(app, &target)
                .map_err(|error| CommandError::new(ErrorCode::LaunchFailed, error.to_string()))?;
            match source.install_path.as_deref() {
                Some(path) => Tracking::Folder(PathBuf::from(path)),
                None => {
                    // Nothing to follow: the store's app takes it from here.
                    launch_progress::tell(app, game_id, None);
                    return Ok(());
                }
            }
        }
        "executable" => {
            let manifest_arguments: Vec<String> =
                serde_json::from_str(&source.launch_arguments).unwrap_or_default();
            let arguments = if options.arguments.is_empty() {
                manifest_arguments
            } else {
                options.arguments.clone()
            };
            let working_directory = options
                .working_directory
                .clone()
                .or(source.launch_working_directory.clone())
                .map(PathBuf::from)
                .or_else(|| Path::new(&target).parent().map(Path::to_path_buf));
            is_first_windows_start =
                is_windows_on_linux && !state.paths.prefixes_dir.join(game_id).join("pfx").exists();
            let command = build_executable_command(
                &state,
                game_id,
                Path::new(&target),
                &arguments,
                &options,
            )?;
            #[cfg(target_os = "linux")]
            let mut command = command;
            #[cfg(target_os = "linux")]
            if let Some(plan) = crate::mods::plan_for_launch(&state, game_id).await? {
                use std::os::unix::process::CommandExt;
                let prepared = patina_mods::linux::prepare(&plan).map_err(|error| {
                    CommandError::new(ErrorCode::LaunchFailed, error.to_string())
                })?;
                // SAFETY: `enter` allocates nothing and only makes system
                // calls, which is what may run between fork and exec.
                unsafe { command.pre_exec(move || patina_mods::linux::enter(&prepared)) };
            }
            #[cfg(windows)]
            let command = match crate::mods::plan_for_launch(&state, game_id).await? {
                Some(_) => crate::mods::through_usvfs(&state, game_id, command).await?,
                None => command,
            };
            let mut command = tokio::process::Command::from(command);
            command.env(launch_progress::GAME_VARIABLE, game_id);
            command.envs(&options.environment);
            command.envs(remap_environment.iter().cloned());
            if let Some(directory) = working_directory {
                command.current_dir(directory);
            }
            performance = crate::performance::attach(&state, game_id, &mut command, false).await;
            let child = command
                .spawn()
                .map_err(|error| CommandError::new(ErrorCode::LaunchFailed, error.to_string()))?;
            // A store client (Battle.net, legendary) starts the game and may
            // keep running, or exit at once: follow the game's own folder.
            match store_client_folder(Path::new(&target), source.install_path.as_deref()) {
                Some(folder) => Tracking::Folder(folder),
                None => Tracking::Child(child),
            }
        }
        "rom" => {
            combos = crate::combos::for_game(&state.pool, game_id).await?;
            let rom =
                crate::rom_patches::prepare_launch(&state, game_id, Path::new(&target)).await?;
            let emulator = build_emulator_command(
                &state,
                game_id,
                &rom,
                &options,
                netplay.as_ref(),
                &combos,
                is_resume,
            )
            .await?;
            has_cheats = emulator.has_cheats;
            quits_on_combo = emulator.quits_on_combo;
            let mut command = tokio::process::Command::from(emulator.command);
            command.env(launch_progress::GAME_VARIABLE, game_id);
            command.envs(&options.environment);
            command.envs(remap_environment.iter().cloned());
            performance = crate::performance::attach(&state, game_id, &mut command, true).await;
            let mut child = command
                .spawn()
                .map_err(|error| CommandError::new(ErrorCode::LaunchFailed, error.to_string()))?;
            if emulator.takes_commands
                && let Some(stdin) = child.stdin.take()
            {
                state.combos.attach(game_id, stdin);
            }
            Tracking::Child(child)
        }
        _ => {
            return Err(CommandError::new(
                ErrorCode::NotInstalled,
                format!("store {} has no launch target", source.store),
            ));
        }
    };

    // The game is running: its session end stops the remapping from here.
    remap_guard.is_armed = false;
    let started_at = now_seconds();
    let is_game_night = state.big_picture.is_game_night();
    let is_paused = db::load_settings(&state.pool).await?.pause_tracking;
    let is_tracked = !is_paused && !is_game_night;
    let seated_profiles = if is_game_night && !is_paused {
        state.big_picture.seated_profiles()
    } else {
        Vec::new()
    };
    let (process_id, folder) = match &tracking {
        Tracking::Child(child) => (child.id(), None),
        Tracking::Folder(folder) => (None, Some(folder.clone())),
    };
    state
        .running
        .lock()
        .expect("running lock is never poisoned")
        .insert(
            game_id.to_owned(),
            RunningGame {
                started_at,
                process_id,
                folder,
                is_emulated: kind == "rom",
                is_tracked,
                seated_profiles,
                has_cheats,
                combos,
                quits_on_combo,
            },
        );
    state.social.wake.notify_one();
    let _ = app.emit(
        SESSION_EVENT,
        SessionEvent::Started {
            game_id: game_id.to_owned(),
        },
    );
    // Proton shows its window through X11 unless it is told to use Wayland.
    let uses_wayland = options.environment.contains_key("PROTON_ENABLE_WAYLAND");
    launch_progress::follow(
        app,
        game_id,
        Started {
            folder: match kind {
                "rom" => None,
                _ => source.install_path.as_deref().map(PathBuf::from),
            },
            process_id,
            has_visible_window: cfg!(windows) || (is_windows_on_linux && !uses_wayland),
            is_first_windows_start,
        },
    );
    crate::obs::game_started(app, game_id);
    crate::autosplit::game_started(app, game_id);

    let app = app.clone();
    let game_id = game_id.to_owned();
    tauri::async_runtime::spawn(async move {
        let played_from = match tracking {
            Tracking::Child(mut child) => {
                if let Err(error) = child.wait().await {
                    tracing::warn!(%error, "lost track of a game process");
                }
                Some(started_at)
            }
            Tracking::Folder(folder) => watch_folder_processes(folder).await,
        };
        // Before the game stops counting as running: an update that waits for
        // it must not restart Patina while the session is written down.
        let work = Arc::new(app.state::<AppState>().restart_gate.enter_when_open().await);
        finish_session(&app, &game_id, played_from, work.clone()).await;
        crate::launch_scripts::after_session(&app.state::<AppState>().pool, &game_id).await;
        if let Some(session) = performance {
            let state = app.state::<AppState>();
            crate::performance::after_session(&state, &game_id, session, started_at).await;
            let _ = app.emit(
                crate::performance::REPORT_EVENT,
                crate::performance::ReportEvent {
                    game_id: game_id.clone(),
                },
            );
        }
    });
    Ok(())
}

pub(crate) async fn pick_source(
    state: &AppState,
    game_id: &str,
    options: &LaunchOptions,
) -> CommandResult<SourceRow> {
    let preferred = options.preferred_source_id.unwrap_or(-1);
    sqlx::query_as!(
        SourceRow,
        "SELECT store, install_path, launch_kind, launch_target, launch_arguments, launch_working_directory
         FROM game_sources
         WHERE game_id = ? AND is_installed = 1 AND launch_kind IS NOT NULL
         ORDER BY id = ? DESC, store = 'manual' DESC, instr(external_id, '#') > 0, id
         LIMIT 1",
        game_id,
        preferred
    )
    .fetch_optional(&state.pool)
    .await?
    .ok_or_else(|| CommandError::new(ErrorCode::NotInstalled, "no installed copy"))
}

pub(crate) async fn game_platform(
    state: &AppState,
    game_id: &str,
) -> CommandResult<patina_core::platform::Platform> {
    let platform_folder = sqlx::query_scalar!("SELECT platform FROM games WHERE id = ?", game_id)
        .fetch_one(&state.pool)
        .await?;
    patina_core::platform::Platform::from_folder(&platform_folder)
        .ok_or_else(|| CommandError::new(ErrorCode::EmulatorMissing, "unknown platform"))
}

/// The emulator command for a ROM: the game's own emulator choice, else the
/// platform's. Refuses early, with a reason the UI can show, when the
/// emulator or its system files are missing.
/// The emulator a console game runs in: its own choice, else the
/// platform's, and the copy that runs it.
pub(crate) async fn game_emulator(
    state: &AppState,
    game_id: &str,
    options: &LaunchOptions,
) -> CommandResult<(
    &'static patina_emulators::registry::EmulatorInfo,
    patina_emulators::launch::Installation,
)> {
    let platform = game_platform(state, game_id).await?;
    let settings = crate::db::load_settings(&state.pool).await?;
    let emulator = options
        .emulator_id
        .as_deref()
        .and_then(patina_emulators::registry::find)
        .filter(|emulator| emulator.platforms.contains(&platform))
        .or_else(|| emulators::selected_for(&settings, &state.paths, platform))
        .ok_or_else(|| {
            CommandError::new(ErrorCode::EmulatorMissing, "no emulator for this platform")
        })?;
    let installation = emulators::installation(&state.paths, emulator)
        .ok_or_else(|| CommandError::new(ErrorCode::EmulatorMissing, emulator.id))?;
    Ok((emulator, installation))
}

/// An emulator ready to start a game.
struct EmulatorCommand {
    command: std::process::Command,
    /// Patina placed cheats, so the session earns no XP.
    has_cheats: bool,
    /// RetroArch reads the combos' commands on standard input.
    takes_commands: bool,
    /// PCSX2 quits on its own hotkey for the quit combo.
    quits_on_combo: bool,
}

async fn build_emulator_command(
    state: &AppState,
    game_id: &str,
    rom: &Path,
    options: &LaunchOptions,
    netplay: Option<&NetplaySession>,
    combos: &patina_core::controller::HotkeyCombos,
    is_resume: bool,
) -> CommandResult<EmulatorCommand> {
    let settings = crate::db::load_settings(&state.pool).await?;
    let (emulator, installation) = game_emulator(state, game_id, options).await?;
    if netplay.is_some_and(|session| !is_valid_session(session)) {
        return Err(CommandError::new(
            ErrorCode::InvalidInput,
            "bad netplay details",
        ));
    }
    let platform = game_platform(state, game_id).await?;
    if netplay.is_some() && !emulator.has_netplay(platform) {
        return Err(CommandError::new(
            ErrorCode::InvalidInput,
            "this emulator has no netplay for this game",
        ));
    }
    let core = match emulator.data_layout {
        patina_emulators::registry::DataLayout::RetroArchConfig => {
            Some(emulators::ensure_core(state, emulator, platform).await?)
        }
        _ => None,
    };
    let missing = emulators::missing_system_files(&installation, emulator);
    if !missing.is_empty() {
        let names: Vec<String> = missing.iter().map(|kind| format!("{kind:?}")).collect();
        return Err(CommandError::new(
            ErrorCode::SystemFilesMissing,
            names.join(","),
        ));
    }
    let has_cheats = crate::mods::deploy_for_emulator(
        state,
        game_id,
        emulator,
        &installation,
        netplay.is_some(),
    )
    .await?;
    crate::emulator_data::before_launch(state, game_id, emulator, &installation, rom).await?;
    // Only copies Patina installed: a system copy keeps its own settings.
    let mut takes_commands = false;
    let mut quits_on_combo = false;
    let mut state_file = None;
    if let patina_emulators::launch::Installation::Managed { data_dir, .. } = &installation {
        use patina_emulators::quick_resume::{self, ResumeMode};
        let mode = match (netplay.is_some(), is_resume) {
            (true, _) => ResumeMode::Off,
            (false, true) => ResumeMode::LoadAndSave,
            (false, false) => ResumeMode::SaveOnQuit,
        };
        if emulator.id == "pcsx2" {
            let (folder, game_combos) = (data_dir.clone(), combos.clone());
            tokio::task::spawn_blocking(move || {
                patina_emulators::pcsx2::write_hotkeys(&folder, &game_combos)?;
                quick_resume::enable_pcsx2_resume(&folder)
            })
            .await??;
            quits_on_combo = !combos.quit.is_empty();
            if mode == ResumeMode::LoadAndSave {
                state_file = crate::quick_resume::pcsx2_state(state, game_id, data_dir).await?;
            }
        }
        if emulator.data_layout == patina_emulators::registry::DataLayout::RetroArchConfig {
            takes_commands = true;
            let shader =
                crate::display::shader_for_launch(state, game_id, platform, data_dir).await?;
            let config = patina_emulators::retroarch::LaunchConfig {
                resume: mode,
                shader,
            };
            let data_dir = data_dir.clone();
            tokio::task::spawn_blocking(move || {
                patina_emulators::retroarch::write_launch_config(&data_dir, &config)
            })
            .await??;
        }
    }
    let built = patina_emulators::launch::game_command(
        emulator,
        &installation,
        &patina_emulators::launch::GameLaunch {
            game: rom,
            is_fullscreen: settings.emulators_fullscreen,
            core: core.as_deref(),
            netplay,
            state_file: state_file.as_deref(),
        },
    );
    let mut command = crate::host::command(&built.program);
    command.args(&built.arguments);
    command.args(&options.arguments);
    if let Some(directory) = &built.working_directory {
        command.current_dir(directory);
    }
    if takes_commands {
        command.stdin(std::process::Stdio::piped());
    }
    Ok(EmulatorCommand {
        command,
        has_cheats,
        takes_commands,
        quits_on_combo,
    })
}

pub(crate) fn build_executable_command(
    state: &AppState,
    game_id: &str,
    executable: &Path,
    arguments: &[String],
    options: &LaunchOptions,
) -> CommandResult<std::process::Command> {
    let is_windows_executable = executable
        .extension()
        .is_some_and(|extension| extension.eq_ignore_ascii_case("exe"));
    if cfg!(windows) || !is_windows_executable || options.runner == Some(Runner::Native) {
        let mut command = crate::host::command(executable);
        command.args(arguments);
        return Ok(command);
    }

    let steam = patina_importers::steam::SteamSource::detect();
    let runner = resolve_windows_runner(state, options)?;
    runners::windows_command(
        &runner,
        &WindowsLaunch {
            executable,
            arguments,
            prefix: &state.paths.prefixes_dir.join(game_id),
            steam_root: steam.as_ref().map(|steam| steam.root()),
        },
    )
}

/// The Proton build or Wine a Windows game runs with on Linux.
pub(crate) fn resolve_windows_runner(
    state: &AppState,
    options: &LaunchOptions,
) -> CommandResult<crate::model::RunnerInfo> {
    let steam = patina_importers::steam::SteamSource::detect();
    let libraries = steam
        .as_ref()
        .and_then(|steam| steam.library_paths().ok())
        .unwrap_or_default();
    let protons = runners::find_proton_builds(
        steam.as_ref().map(|steam| steam.root()),
        &libraries,
        &state.paths.runners_dir,
    );
    match &options.runner {
        Some(Runner::Proton { version }) => {
            protons.into_iter().find(|build| &build.name == version)
        }
        Some(Runner::Wine) => runners::find_wine(),
        Some(Runner::Native) => None,
        None => protons.into_iter().next().or_else(runners::find_wine),
    }
    .ok_or_else(|| {
        CommandError::new(
            ErrorCode::RunnerMissing,
            "install Proton or Wine to run Windows games",
        )
    })
}

/// Waits for a process from `folder` to appear, then for all of them to end.
/// Returns when the first one was seen, or `None` if none ever started.
async fn watch_folder_processes(folder: PathBuf) -> Option<i64> {
    let folder = folder.canonicalize().unwrap_or(folder);
    let refresh = ProcessRefreshKind::nothing()
        .with_exe(UpdateKind::OnlyIfNotSet)
        .with_cmd(UpdateKind::OnlyIfNotSet)
        .with_cwd(UpdateKind::OnlyIfNotSet);
    let mut system =
        match System::new_with_specifics(RefreshKind::nothing().with_processes(refresh)) {
            Ok(system) => system,
            Err(error) => {
                tracing::warn!(%error, "cannot watch processes, playtime is not recorded");
                return None;
            }
        };
    let deadline = tokio::time::Instant::now() + STORE_START_GRACE;
    let mut first_seen: Option<i64> = None;

    loop {
        tokio::time::sleep(PROCESS_POLL_INTERVAL).await;
        system.refresh_processes_specifics(ProcessesToUpdate::All, true, refresh);
        let is_alive = system.processes().values().any(|process| {
            process.exe().is_some_and(|exe| exe.starts_with(&folder))
                || process.cwd().is_some_and(|cwd| cwd.starts_with(&folder))
                || process
                    .cmd()
                    .iter()
                    .any(|argument| Path::new(argument).starts_with(&folder))
        });
        match (is_alive, first_seen) {
            (true, None) => first_seen = Some(now_seconds()),
            (false, Some(_)) => return first_seen,
            (false, None) if tokio::time::Instant::now() > deadline => return None,
            _ => {}
        }
    }
}

async fn finish_session(app: &AppHandle, game_id: &str, played_from: Option<i64>, work: Arc<Work>) {
    let state = app.state::<AppState>();
    let running = state
        .running
        .lock()
        .expect("running lock is never poisoned")
        .remove(game_id);
    let is_tracked = running.as_ref().is_none_or(|running| running.is_tracked);
    let has_cheats = running.as_ref().is_some_and(|running| running.has_cheats);
    let players = if is_tracked {
        vec![state.profile_id()]
    } else {
        running
            .map(|running| running.seated_profiles)
            .unwrap_or_default()
    };
    state.combos.detach(game_id);
    crate::autosplit::game_stopped(app, game_id);
    crate::remap::after_session(&state, game_id);
    state.social.wake.notify_one();
    let ended_at = now_seconds();
    let duration = played_from.map(|started| ended_at - started).unwrap_or(0);

    if let Some(started) = played_from
        && duration >= MIN_SESSION_SECONDS
    {
        for profile_id in &players {
            if let Err(error) = library::record_session(
                &state.pool,
                game_id,
                profile_id,
                started,
                ended_at,
                has_cheats,
            )
            .await
            {
                tracing::error!(?error, "could not record a play session");
            }
        }
    }
    crate::emulator_data::after_session(&state).await;
    crate::system_profile::after_session(&state, game_id).await;
    crate::obs::game_stopped(app);
    crate::progression::push_soon(app, true);
    let backup_app = app.clone();
    let backup_game = game_id.to_owned();
    tauri::async_runtime::spawn(async move {
        crate::saves::after_session(&backup_app, &backup_game).await;
        drop(work);
        backup_app.state::<AppState>().app_update.game_ended();
    });
    let _ = app.emit(
        SESSION_EVENT,
        SessionEvent::Stopped {
            game_id: game_id.to_owned(),
            duration_seconds: i32::try_from(duration).unwrap_or(i32::MAX),
        },
    );
}

/// How long an emulator asked to quit gets to save before Patina ends it.
const QUIT_GRACE: std::time::Duration = std::time::Duration::from_secs(20);

/// Quits a game Patina started. An emulator that can be asked to quit
/// (RetroArch through its commands, PCSX2 on its own quit hotkey) closes
/// itself, writing its saves and quick-resume state; it is ended only if
/// still running after [`QUIT_GRACE`]. Anything else ends at once.
pub fn quit_game(app: &AppHandle, game_id: &str, is_from_combo: bool) -> CommandResult<()> {
    let state = app.state::<AppState>();
    let (started_at, quits_on_combo) = state
        .running
        .lock()
        .expect("running lock is never poisoned")
        .get(game_id)
        .map(|running| (running.started_at, running.quits_on_combo))
        .ok_or_else(|| CommandError::not_found("running game"))?;
    let is_asked = state
        .combos
        .send(game_id, patina_core::controller::ComboAction::Quit)
        || (is_from_combo && quits_on_combo);
    if !is_asked {
        return stop_game(&state, game_id);
    }
    let app = app.clone();
    let game_id = game_id.to_owned();
    tauri::async_runtime::spawn(async move {
        tokio::time::sleep(QUIT_GRACE).await;
        let state = app.state::<AppState>();
        let is_same_run = state
            .running
            .lock()
            .expect("running lock is never poisoned")
            .get(&game_id)
            .is_some_and(|running| running.started_at == started_at);
        if is_same_run {
            tracing::info!("the emulator did not quit when asked, ending it");
            if let Err(error) = stop_game(&state, &game_id) {
                tracing::warn!(?error, "could not end the game");
            }
        }
    });
    Ok(())
}

/// Ends a game Patina started directly. Store-launched games are closed in the game.
pub fn stop_game(state: &AppState, game_id: &str) -> CommandResult<()> {
    let process_id = state
        .running
        .lock()
        .expect("running lock is never poisoned")
        .get(game_id)
        .and_then(|running| running.process_id)
        .ok_or_else(|| {
            CommandError::new(
                ErrorCode::InvalidInput,
                "this game was not started by Patina",
            )
        })?;
    let system = System::new_with_specifics(
        RefreshKind::nothing().with_processes(ProcessRefreshKind::nothing()),
    )
    .map_err(|error| CommandError::new(ErrorCode::Internal, error.to_string()))?;
    let process = system
        .process(sysinfo::Pid::from_u32(process_id))
        .ok_or_else(|| CommandError::not_found("game process"))?;
    process.kill();
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn follows_the_game_folder_when_a_store_client_starts_the_game() {
        let client = Path::new("/opt/Battle.net/Battle.net.exe");
        assert_eq!(
            store_client_folder(client, Some("/games/Diablo IV")),
            Some(PathBuf::from("/games/Diablo IV"))
        );
        let own = Path::new("/games/Celeste/Celeste.exe");
        assert_eq!(store_client_folder(own, Some("/games/Celeste")), None);
        assert_eq!(store_client_folder(client, None), None);
    }
}
