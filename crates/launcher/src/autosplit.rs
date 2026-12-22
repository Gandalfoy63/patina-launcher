//! Auto-splitting for the speedrun timer (section 8.16): a LiveSplit
//! auto-splitter (a WebAssembly module) per game, run by `patina-autosplit`
//! while the game plays. The module has no file, network or environment
//! access, and sees only the processes Patina allows: the game's own
//! process tree, processes inside its folder, and names the person approved
//! for that game. Every other process it asks for is listed for approval.

use std::collections::{BTreeSet, HashMap};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::{Arc, LazyLock, Mutex};
use std::time::{Duration, Instant};
use std::{fmt, thread};

use livesplit_core::{TimeSpan, TimerPhase};
use patina_autosplit::settings::{self, Value, WidgetKind};
use patina_autosplit::{
    AutoSplitter, Config, LogLevel, ProcessCandidate, Runtime, Timer as AutoTimer, TimerState, time,
};
use serde::{Deserialize, Serialize};
use tauri::{AppHandle, Emitter, Manager};
use ts_rs::TS;

use crate::error::{CommandError, CommandResult, ErrorCode};
use crate::speedrun::{self, AutoAction};
use crate::state::AppState;

pub const AUTO_SPLITTER_EVENT: &str = "auto-splitter";
const MODULE_EXTENSION: &str = "wasm";
const STORED_EXTENSION: &str = "autosplit.json";
/// Real auto-splitters are well under a few MiB.
pub const MAX_MODULE_BYTES: u64 = 32 * 1024 * 1024;
const MAX_STORED_BYTES: u64 = 1024 * 1024;
/// An update that runs this long is stuck: it is stopped for good.
const UPDATE_TIMEOUT: Duration = Duration::from_secs(5);
/// The first update, run when the module is picked, to learn its settings.
const INSPECT_TIMEOUT: Duration = Duration::from_secs(2);
const WATCHDOG_INTERVAL: Duration = Duration::from_millis(250);
/// How often to look for the splits again while there are none to drive.
const RELOAD_INTERVAL: Duration = Duration::from_secs(1);
const MAX_ASKED_PROCESSES: usize = 20;
const MAX_ALLOWED_PROCESSES: usize = 50;
const MAX_PROCESS_NAME_CHARS: usize = 255;
const MAX_TEXT_SETTING_CHARS: usize = 1000;
const MAX_LOG_CHARS: usize = 500;
/// Settings nest maps and lists; deeper than this is not a real one.
const MAX_SETTING_DEPTH: usize = 16;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, TS)]
#[serde(rename_all = "snake_case")]
#[ts(export)]
pub enum AutoSplitterStatus {
    /// No game running with it.
    Idle,
    Running,
    /// It failed or got stuck, and stays stopped until the game starts again.
    Stopped,
}

#[derive(Debug, Clone, Serialize, TS)]
#[ts(export)]
pub struct ChoiceOptionView {
    pub key: String,
    pub description: String,
}

#[derive(Debug, Clone, Serialize, TS)]
#[serde(tag = "kind", rename_all = "snake_case")]
#[ts(export)]
pub enum SettingKindView {
    Title {
        heading_level: u32,
    },
    Bool {
        value: bool,
    },
    Choice {
        value: String,
        options: Vec<ChoiceOptionView>,
    },
    Text {
        value: String,
    },
    /// The auto-splitter wants a file, which it could not read here.
    FileSelect,
}

#[derive(Debug, Clone, Serialize, TS)]
#[ts(export)]
pub struct AutoSplitterSetting {
    pub key: String,
    pub description: String,
    pub tooltip: Option<String>,
    pub kind: SettingKindView,
}

#[derive(Debug, Clone, Serialize, TS)]
#[ts(export)]
pub struct AutoSplitterView {
    pub is_set: bool,
    pub status: AutoSplitterStatus,
    pub settings: Vec<AutoSplitterSetting>,
    /// Processes it asked for that are not the game's: approve or ignore.
    pub asked_processes: Vec<String>,
    pub allowed_processes: Vec<String>,
}

#[derive(Debug, Clone, Deserialize, TS)]
#[serde(tag = "kind", content = "value", rename_all = "snake_case")]
#[ts(export)]
pub enum SettingInput {
    Bool(bool),
    Choice(String),
    Text(String),
}

/// A settings value as saved next to the splits.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(tag = "type", content = "value", rename_all = "snake_case")]
enum StoredValue {
    Bool(bool),
    I64(i64),
    F64(f64),
    String(String),
    List(Vec<StoredValue>),
    Map(Vec<(String, StoredValue)>),
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
struct Stored {
    #[serde(default)]
    settings: Vec<(String, StoredValue)>,
    #[serde(default)]
    allowed_processes: Vec<String>,
}

fn stored_of(value: &Value, depth: usize) -> Option<StoredValue> {
    if depth > MAX_SETTING_DEPTH {
        return None;
    }
    Some(match value {
        Value::Bool(value) => StoredValue::Bool(*value),
        Value::I64(value) => StoredValue::I64(*value),
        Value::F64(value) => StoredValue::F64(*value),
        Value::String(value) => StoredValue::String(value.to_string()),
        Value::List(list) => StoredValue::List(
            list.iter()
                .filter_map(|value| stored_of(value, depth + 1))
                .collect(),
        ),
        Value::Map(map) => StoredValue::Map(stored_map_of(map, depth + 1)),
        // A kind a newer runtime adds is not kept.
        _ => return None,
    })
}

fn stored_map_of(map: &settings::Map, depth: usize) -> Vec<(String, StoredValue)> {
    map.iter()
        .filter_map(|(key, value)| Some((key.to_owned(), stored_of(value, depth)?)))
        .collect()
}

fn value_of(stored: &StoredValue, depth: usize) -> Option<Value> {
    if depth > MAX_SETTING_DEPTH {
        return None;
    }
    Some(match stored {
        StoredValue::Bool(value) => Value::Bool(*value),
        StoredValue::I64(value) => Value::I64(*value),
        StoredValue::F64(value) => Value::F64(*value),
        StoredValue::String(value) => Value::String(value.as_str().into()),
        StoredValue::List(values) => {
            let mut list = settings::List::new();
            for value in values {
                list.push(value_of(value, depth + 1)?);
            }
            Value::List(list)
        }
        StoredValue::Map(entries) => Value::Map(map_of(entries, depth + 1)),
    })
}

fn map_of(entries: &[(String, StoredValue)], depth: usize) -> settings::Map {
    let mut map = settings::Map::new();
    for (key, value) in entries {
        if let Some(value) = value_of(value, depth) {
            map.insert(key.as_str().into(), value);
        }
    }
    map
}

/// Who the timer answers to: a game that runs, or a first look at a module
/// that may drive nothing and see no process.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Mode {
    Live,
    Inspect,
}

/// The processes approved and asked for, shared with the running module.
#[derive(Default)]
struct Processes {
    allowed: Vec<String>,
    asked: BTreeSet<String>,
}

struct PatinaTimer {
    app: AppHandle,
    game_id: String,
    mode: Mode,
    processes: Arc<Mutex<Processes>>,
}

impl PatinaTimer {
    fn act(&self, action: AutoAction) {
        if self.mode == Mode::Live {
            speedrun::auto_act(&self.app, &self.game_id, action);
        }
    }

    fn is_the_games(&self, candidate: &ProcessCandidate<'_>) -> bool {
        let state = self.app.state::<AppState>();
        let running = state
            .running
            .lock()
            .expect("running lock is never poisoned");
        let Some(game) = running.get(&self.game_id) else {
            return false;
        };
        let is_in_tree = game.process_id.is_some_and(|game_pid| {
            candidate.pid == game_pid || candidate.ancestors.contains(&game_pid)
        });
        let is_in_folder = game
            .folder
            .as_deref()
            .zip(candidate.path)
            .is_some_and(|(folder, path)| path.starts_with(folder));
        is_in_tree || is_in_folder
    }
}

fn shorten(message: fmt::Arguments) -> String {
    message.to_string().chars().take(MAX_LOG_CHARS).collect()
}

impl AutoTimer for PatinaTimer {
    fn state(&self) -> TimerState {
        let phase = speedrun::query(&self.game_id, |timer| timer.current_phase());
        match phase {
            Some(TimerPhase::Running) => TimerState::Running,
            Some(TimerPhase::Paused) => TimerState::Paused,
            Some(TimerPhase::Ended) => TimerState::Ended,
            Some(TimerPhase::NotRunning) | None => TimerState::NotRunning,
        }
    }

    fn current_split_index(&self) -> Option<usize> {
        speedrun::query(&self.game_id, |timer| timer.current_split_index()).flatten()
    }

    fn segment_splitted(&self, index: usize) -> Option<bool> {
        speedrun::query(&self.game_id, |timer| {
            if index >= timer.current_split_index()? {
                return None;
            }
            let segment = timer.run().segments().get(index)?;
            Some(segment.split_time().real_time.is_some())
        })
        .flatten()
    }

    fn start(&mut self) {
        self.act(AutoAction::Start);
    }

    fn split(&mut self) {
        self.act(AutoAction::Split);
    }

    fn skip_split(&mut self) {
        self.act(AutoAction::SkipSplit);
    }

    fn undo_split(&mut self) {
        self.act(AutoAction::UndoSplit);
    }

    fn reset(&mut self) {
        self.act(AutoAction::Reset);
    }

    fn set_game_time(&mut self, time: time::Duration) {
        self.act(AutoAction::SetGameTime(TimeSpan::from(time)));
    }

    fn pause_game_time(&mut self) {
        self.act(AutoAction::PauseGameTime);
    }

    fn resume_game_time(&mut self) {
        self.act(AutoAction::ResumeGameTime);
    }

    fn set_variable(&mut self, key: &str, value: &str) {
        self.act(AutoAction::SetVariable(key.to_owned(), value.to_owned()));
    }

    fn log_auto_splitter(&mut self, message: fmt::Arguments) {
        tracing::debug!(target: "autosplit", message = shorten(message), "auto-splitter");
    }

    fn log_runtime(&mut self, message: fmt::Arguments, log_level: LogLevel) {
        let message = shorten(message);
        match log_level {
            LogLevel::Warning | LogLevel::Error => {
                tracing::info!(target: "autosplit", message, "auto-splitting runtime");
            }
            LogLevel::Trace | LogLevel::Debug | LogLevel::Info => {
                tracing::debug!(target: "autosplit", message, "auto-splitting runtime");
            }
        }
    }

    fn may_attach(&mut self, candidate: &ProcessCandidate<'_>) -> bool {
        if self.mode == Mode::Inspect {
            return false;
        }
        if self.is_the_games(candidate) {
            return true;
        }
        let name = candidate.name.to_string_lossy();
        let mut processes = self
            .processes
            .lock()
            .expect("auto-splitter process lock is never poisoned");
        if processes.allowed.iter().any(|allowed| *allowed == name) {
            return true;
        }
        let is_new = processes.asked.len() < MAX_ASKED_PROCESSES
            && name.chars().count() <= MAX_PROCESS_NAME_CHARS
            && processes.asked.insert(name.into_owned());
        drop(processes);
        if is_new {
            let _ = self.app.emit(AUTO_SPLITTER_EVENT, &self.game_id);
        }
        false
    }
}

/// The module running for the running game, one at a time like the timer.
struct Live {
    game_id: String,
    is_stopping: Arc<AtomicBool>,
    is_stopped: Arc<AtomicBool>,
    auto_splitter: Arc<AutoSplitter<PatinaTimer>>,
    processes: Arc<Mutex<Processes>>,
    runner: thread::JoinHandle<()>,
}

impl Live {
    /// Stops the module and waits for its thread, which saves its settings
    /// last. Blocking, for at most one update.
    fn stop(self) {
        self.is_stopping.store(true, Ordering::Relaxed);
        self.auto_splitter.interrupt_handle().interrupt();
        if self.runner.join().is_err() {
            tracing::error!("the auto-splitter thread panicked");
        }
    }
}

static LIVE: LazyLock<Mutex<Option<Live>>> = LazyLock::new(|| Mutex::new(None));

/// The settings each module showed, kept from its last run or first look.
static WIDGETS: LazyLock<Mutex<HashMap<String, Arc<Vec<settings::Widget>>>>> =
    LazyLock::new(|| Mutex::new(HashMap::new()));

fn live() -> std::sync::MutexGuard<'static, Option<Live>> {
    LIVE.lock().expect("auto-splitter lock is never poisoned")
}

fn widgets() -> std::sync::MutexGuard<'static, HashMap<String, Arc<Vec<settings::Widget>>>> {
    WIDGETS
        .lock()
        .expect("auto-splitter widgets lock is never poisoned")
}

fn module_path(state: &AppState, game_id: &str) -> CommandResult<PathBuf> {
    speedrun::game_file(state, game_id, MODULE_EXTENSION)
}

fn stored_path(state: &AppState, game_id: &str) -> CommandResult<PathBuf> {
    speedrun::game_file(state, game_id, STORED_EXTENSION)
}

/// Blocking.
fn read_stored(path: &Path) -> Stored {
    let Ok(metadata) = std::fs::metadata(path) else {
        return Stored::default();
    };
    if metadata.len() > MAX_STORED_BYTES {
        tracing::warn!("auto-splitter settings file too big, ignored");
        return Stored::default();
    }
    match std::fs::read(path).map(|bytes| serde_json::from_slice::<Stored>(&bytes)) {
        Ok(Ok(stored)) => stored,
        Ok(Err(error)) => {
            tracing::warn!(?error, "auto-splitter settings unreadable, ignored");
            Stored::default()
        }
        Err(error) => {
            tracing::warn!(?error, "could not read the auto-splitter settings");
            Stored::default()
        }
    }
}

/// Blocking.
fn write_stored(path: &Path, stored: &Stored) -> CommandResult<()> {
    let text = serde_json::to_vec_pretty(stored).map_err(|_| {
        CommandError::new(
            ErrorCode::Internal,
            "could not save the auto-splitter settings",
        )
    })?;
    if let Some(parent) = path.parent() {
        std::fs::create_dir_all(parent)?;
    }
    let partial = path.with_extension("json.partial");
    std::fs::write(&partial, text)?;
    std::fs::rename(&partial, path)?;
    Ok(())
}

fn not_runnable() -> CommandError {
    CommandError::new(
        ErrorCode::InvalidInput,
        "that file is not an auto-splitter Patina can run",
    )
}

/// Compiles and instantiates a module. Blocking: compiling takes a while.
fn instantiate(
    bytes: &[u8],
    timer: PatinaTimer,
    settings: settings::Map,
) -> CommandResult<AutoSplitter<PatinaTimer>> {
    let runtime = Runtime::new(Config::default()).map_err(|error| {
        tracing::error!(?error, "could not start the auto-splitting runtime");
        CommandError::new(ErrorCode::Internal, "could not start auto-splitting")
    })?;
    let compiled = runtime.compile(bytes).map_err(|_| not_runnable())?;
    compiled
        .instantiate(timer, Some(settings))
        .map_err(|_| not_runnable())
}

/// Runs one update, stopped after `timeout`. Blocking.
fn update_once(auto_splitter: &AutoSplitter<PatinaTimer>, timeout: Duration) -> bool {
    let (done, finished) = std::sync::mpsc::channel::<()>();
    let interrupt = auto_splitter.interrupt_handle();
    let watcher = thread::spawn(move || {
        if finished.recv_timeout(timeout).is_err() {
            interrupt.interrupt();
        }
    });
    let is_ok = auto_splitter.lock().update().is_ok();
    let _ = done.send(());
    let _ = watcher.join();
    is_ok
}

/// Reads a module, checks it runs, and learns its settings, without letting
/// it drive the timer or see a process. Blocking.
fn inspect(app: &AppHandle, game_id: &str, path: &Path, stored: &Stored) -> CommandResult<()> {
    let size = std::fs::metadata(path)?.len();
    if size > MAX_MODULE_BYTES {
        return Err(CommandError::new(
            ErrorCode::InvalidInput,
            "that file is too big to be an auto-splitter",
        ));
    }
    let bytes = std::fs::read(path)?;
    let timer = PatinaTimer {
        app: app.clone(),
        game_id: game_id.to_owned(),
        mode: Mode::Inspect,
        processes: Arc::default(),
    };
    let auto_splitter = instantiate(&bytes, timer, map_of(&stored.settings, 0))?;
    if !update_once(&auto_splitter, INSPECT_TIMEOUT) {
        return Err(CommandError::new(
            ErrorCode::InvalidInput,
            "that auto-splitter stopped on its first run",
        ));
    }
    widgets().insert(game_id.to_owned(), auto_splitter.settings_widgets());
    Ok(())
}

fn setting_view(widget: &settings::Widget, map: &settings::Map) -> AutoSplitterSetting {
    let current = map.get(&widget.key);
    let kind = match &widget.kind {
        WidgetKind::Title { heading_level } => SettingKindView::Title {
            heading_level: *heading_level,
        },
        WidgetKind::Bool { default_value } => SettingKindView::Bool {
            value: current.and_then(Value::to_bool).unwrap_or(*default_value),
        },
        WidgetKind::Choice {
            default_option_key,
            options,
        } => SettingKindView::Choice {
            value: current
                .and_then(Value::as_string)
                .unwrap_or(default_option_key)
                .to_string(),
            options: options
                .iter()
                .map(|option| ChoiceOptionView {
                    key: option.key.to_string(),
                    description: option.description.to_string(),
                })
                .collect(),
        },
        WidgetKind::TextInput { default_value } => SettingKindView::Text {
            value: current
                .and_then(Value::as_string)
                .unwrap_or(default_value)
                .to_string(),
        },
        WidgetKind::FileSelect { .. } => SettingKindView::FileSelect,
    };
    AutoSplitterSetting {
        key: widget.key.to_string(),
        description: widget.description.to_string(),
        tooltip: widget.tooltip.as_ref().map(ToString::to_string),
        kind,
    }
}

/// The game's auto-splitter, its settings and the processes it asked for.
pub async fn view(app: &AppHandle, game_id: &str) -> CommandResult<AutoSplitterView> {
    let state = app.state::<AppState>();
    let path = module_path(&state, game_id)?;
    let stored_path = stored_path(&state, game_id)?;
    let app = app.clone();
    let game_id = game_id.to_owned();
    tokio::task::spawn_blocking(move || {
        if !path.is_file() {
            return Ok(AutoSplitterView {
                is_set: false,
                status: AutoSplitterStatus::Idle,
                settings: Vec::new(),
                asked_processes: Vec::new(),
                allowed_processes: Vec::new(),
            });
        }
        let stored = read_stored(&stored_path);
        let running = live()
            .as_ref()
            .filter(|live| live.game_id == game_id)
            .map(|live| {
                let processes = live
                    .processes
                    .lock()
                    .expect("auto-splitter process lock is never poisoned");
                let status = if live.is_stopped.load(Ordering::Relaxed) {
                    AutoSplitterStatus::Stopped
                } else {
                    AutoSplitterStatus::Running
                };
                (
                    status,
                    live.auto_splitter.settings_map(),
                    processes.asked.iter().cloned().collect::<Vec<_>>(),
                )
            });
        let (status, map, asked_processes) = match running {
            Some(running) => running,
            None => {
                let has_widgets = widgets().contains_key(&game_id);
                if !has_widgets && let Err(error) = inspect(&app, &game_id, &path, &stored) {
                    tracing::info!(?error, "could not read the auto-splitter's settings");
                }
                (
                    AutoSplitterStatus::Idle,
                    map_of(&stored.settings, 0),
                    Vec::new(),
                )
            }
        };
        let settings = widgets()
            .get(&game_id)
            .map(|widgets| {
                widgets
                    .iter()
                    .map(|widget| setting_view(widget, &map))
                    .collect()
            })
            .unwrap_or_default();
        Ok(AutoSplitterView {
            is_set: true,
            status,
            settings,
            asked_processes,
            allowed_processes: stored.allowed_processes,
        })
    })
    .await?
}

/// Picks the game's auto-splitter from a `.wasm` file, after checking it
/// runs. Restarts it when the game is running.
pub async fn set(app: &AppHandle, game_id: &str, file: PathBuf) -> CommandResult<AutoSplitterView> {
    let is_wasm = file
        .extension()
        .is_some_and(|extension| extension.eq_ignore_ascii_case(MODULE_EXTENSION));
    if !is_wasm {
        return Err(CommandError::new(
            ErrorCode::InvalidInput,
            "pick an auto-splitter's .wasm file",
        ));
    }
    let state = app.state::<AppState>();
    let target = module_path(&state, game_id)?;
    let stored_path = stored_path(&state, game_id)?;
    {
        let app = app.clone();
        let game_id = game_id.to_owned();
        tokio::task::spawn_blocking(move || {
            stop(&game_id);
            // Settings from another module mean nothing to this one.
            inspect(&app, &game_id, &file, &Stored::default())?;
            if let Some(parent) = target.parent() {
                std::fs::create_dir_all(parent)?;
            }
            let partial = target.with_extension("wasm.partial");
            std::fs::copy(&file, &partial)?;
            std::fs::rename(&partial, &target)?;
            let allowed_processes = read_stored(&stored_path).allowed_processes;
            write_stored(
                &stored_path,
                &Stored {
                    settings: Vec::new(),
                    allowed_processes,
                },
            )
        })
        .await??;
    }
    if state.is_running(game_id) {
        game_started(app, game_id);
    }
    view(app, game_id).await
}

/// Stops and forgets the game's auto-splitter and its settings.
pub async fn remove(app: &AppHandle, game_id: &str) -> CommandResult<AutoSplitterView> {
    let state = app.state::<AppState>();
    let module = module_path(&state, game_id)?;
    let stored = stored_path(&state, game_id)?;
    let game_id_owned = game_id.to_owned();
    tokio::task::spawn_blocking(move || {
        stop(&game_id_owned);
        widgets().remove(&game_id_owned);
        for path in [module, stored] {
            match std::fs::remove_file(&path) {
                Err(error) if error.kind() != std::io::ErrorKind::NotFound => {
                    return Err(CommandError::from(error));
                }
                _ => {}
            }
        }
        Ok(())
    })
    .await??;
    view(app, game_id).await
}

/// Checks a setting against what the module showed and turns it into the
/// value it stores.
fn checked_value(
    widgets: &[settings::Widget],
    key: &str,
    input: SettingInput,
) -> CommandResult<Value> {
    let refused = || CommandError::new(ErrorCode::InvalidInput, "that setting cannot take that");
    let widget = widgets
        .iter()
        .find(|widget| &*widget.key == key)
        .ok_or_else(|| CommandError::not_found("setting"))?;
    match (&widget.kind, input) {
        (WidgetKind::Bool { .. }, SettingInput::Bool(value)) => Ok(Value::Bool(value)),
        (WidgetKind::Choice { options, .. }, SettingInput::Choice(choice)) => {
            if !options.iter().any(|option| *option.key == choice) {
                return Err(refused());
            }
            Ok(Value::String(choice.as_str().into()))
        }
        (WidgetKind::TextInput { .. }, SettingInput::Text(text)) => {
            if text.chars().count() > MAX_TEXT_SETTING_CHARS || text.chars().any(char::is_control) {
                return Err(refused());
            }
            Ok(Value::String(text.as_str().into()))
        }
        _ => Err(refused()),
    }
}

/// Changes one setting, in the running module too.
pub async fn set_setting(
    app: &AppHandle,
    game_id: &str,
    key: &str,
    input: SettingInput,
) -> CommandResult<AutoSplitterView> {
    let shown = widgets()
        .get(game_id)
        .cloned()
        .ok_or_else(|| CommandError::not_found("setting"))?;
    let value = checked_value(&shown, key, input)?;
    let state = app.state::<AppState>();
    let stored_path = stored_path(&state, game_id)?;
    let key: Arc<str> = key.into();
    let game_id_owned = game_id.to_owned();
    tokio::task::spawn_blocking(move || {
        let mut stored = read_stored(&stored_path);
        let mut map = map_of(&stored.settings, 0);
        map.insert(Arc::clone(&key), value.clone());
        stored.settings = stored_map_of(&map, 0);
        write_stored(&stored_path, &stored)?;
        if let Some(live) = live().as_ref().filter(|live| live.game_id == game_id_owned) {
            // The module may change its own settings meanwhile: retry on
            // its latest map until ours lands.
            loop {
                let current = live.auto_splitter.settings_map();
                let mut changed = current.clone();
                changed.insert(Arc::clone(&key), value.clone());
                if live
                    .auto_splitter
                    .set_settings_map_if_unchanged(&current, changed)
                {
                    break;
                }
            }
        }
        Ok::<_, CommandError>(())
    })
    .await??;
    view(app, game_id).await
}

/// Lets the game's auto-splitter see processes with this name, or stops it.
pub async fn allow_process(
    app: &AppHandle,
    game_id: &str,
    name: &str,
    is_allowed: bool,
) -> CommandResult<AutoSplitterView> {
    let is_valid = !name.is_empty()
        && name.chars().count() <= MAX_PROCESS_NAME_CHARS
        && !name.chars().any(char::is_control);
    if !is_valid {
        return Err(CommandError::new(
            ErrorCode::InvalidInput,
            "that is not a process name",
        ));
    }
    let state = app.state::<AppState>();
    let stored_path = stored_path(&state, game_id)?;
    let name = name.to_owned();
    let game_id_owned = game_id.to_owned();
    tokio::task::spawn_blocking(move || {
        let mut stored = read_stored(&stored_path);
        stored.allowed_processes.retain(|allowed| *allowed != name);
        if is_allowed {
            if stored.allowed_processes.len() >= MAX_ALLOWED_PROCESSES {
                return Err(CommandError::new(
                    ErrorCode::InvalidInput,
                    "remove an approved process first",
                ));
            }
            stored.allowed_processes.push(name.clone());
        }
        write_stored(&stored_path, &stored)?;
        if let Some(live) = live().as_ref().filter(|live| live.game_id == game_id_owned) {
            let mut processes = live
                .processes
                .lock()
                .expect("auto-splitter process lock is never poisoned");
            processes.asked.remove(&name);
            processes.allowed = stored.allowed_processes;
        }
        Ok(())
    })
    .await??;
    view(app, game_id).await
}

/// Starts the game's auto-splitter, when it has one, as the game starts.
pub fn game_started(app: &AppHandle, game_id: &str) {
    let app = app.clone();
    let game_id = game_id.to_owned();
    tauri::async_runtime::spawn_blocking(move || {
        if let Err(error) = start(&app, &game_id) {
            tracing::info!(?error, "the auto-splitter did not start");
        }
    });
}

/// Blocking.
fn start(app: &AppHandle, game_id: &str) -> CommandResult<()> {
    let state = app.state::<AppState>();
    let path = module_path(&state, game_id)?;
    if !path.is_file() {
        return Ok(());
    }
    let size = std::fs::metadata(&path)?.len();
    if size > MAX_MODULE_BYTES {
        return Err(not_runnable());
    }
    let bytes = std::fs::read(&path)?;
    let stored_path = stored_path(&state, game_id)?;
    let stored = read_stored(&stored_path);
    let processes = Arc::new(Mutex::new(Processes {
        allowed: stored.allowed_processes.clone(),
        asked: BTreeSet::new(),
    }));
    let timer = PatinaTimer {
        app: app.clone(),
        game_id: game_id.to_owned(),
        mode: Mode::Live,
        processes: Arc::clone(&processes),
    };
    let auto_splitter = Arc::new(instantiate(&bytes, timer, map_of(&stored.settings, 0))?);
    let is_stopping = Arc::new(AtomicBool::new(false));
    let is_stopped = Arc::new(AtomicBool::new(false));
    // One module at a time, like the timer.
    let previous = live().take();
    if let Some(previous) = previous {
        previous.stop();
    }
    let runner = Runner {
        app: app.clone(),
        game_id: game_id.to_owned(),
        auto_splitter: Arc::clone(&auto_splitter),
        is_stopping: Arc::clone(&is_stopping),
        is_stopped: Arc::clone(&is_stopped),
        stored_path,
    };
    let runner = thread::Builder::new()
        .name("auto-splitter".into())
        .spawn(move || runner.run())?;
    *live() = Some(Live {
        game_id: game_id.to_owned(),
        is_stopping,
        is_stopped,
        auto_splitter,
        processes,
        runner,
    });
    let _ = app.emit(AUTO_SPLITTER_EVENT, game_id);
    Ok(())
}

/// Stops the game's auto-splitter, if it runs. Blocking, for at most one
/// update.
fn stop(game_id: &str) {
    let previous = {
        let mut live = live();
        if live.as_ref().is_some_and(|live| live.game_id == game_id) {
            live.take()
        } else {
            None
        }
    };
    if let Some(previous) = previous {
        previous.stop();
    }
}

/// Stops the auto-splitter as its game ends.
pub fn game_stopped(app: &AppHandle, game_id: &str) {
    let app = app.clone();
    let game_id = game_id.to_owned();
    tauri::async_runtime::spawn_blocking(move || {
        stop(&game_id);
        let _ = app.emit(AUTO_SPLITTER_EVENT, &game_id);
    });
}

struct Runner {
    app: AppHandle,
    game_id: String,
    auto_splitter: Arc<AutoSplitter<PatinaTimer>>,
    is_stopping: Arc<AtomicBool>,
    is_stopped: Arc<AtomicBool>,
    stored_path: PathBuf,
}

impl Runner {
    fn run(self) {
        // Milliseconds since `epoch` at which the running update began; 0
        // while none runs.
        let epoch = Instant::now();
        let update_began = Arc::new(AtomicU64::new(0));
        let watchdog = {
            let update_began = Arc::clone(&update_began);
            let is_stopping = Arc::clone(&self.is_stopping);
            let interrupt = self.auto_splitter.interrupt_handle();
            thread::spawn(move || {
                while !is_stopping.load(Ordering::Relaxed) {
                    thread::sleep(WATCHDOG_INTERVAL);
                    let began = update_began.load(Ordering::Relaxed);
                    let elapsed = elapsed_millis(epoch).saturating_sub(began);
                    if began != 0 && elapsed > millis(UPDATE_TIMEOUT) {
                        interrupt.interrupt();
                    }
                }
            })
        };
        let mut next_load_check = Instant::now();
        let mut has_timer = false;
        while !self.is_stopping.load(Ordering::Relaxed) {
            if !has_timer && Instant::now() >= next_load_check {
                let state = self.app.state::<AppState>();
                has_timer = speedrun::load_for_auto_splitter(&state, &self.game_id)
                    .inspect_err(|error| tracing::info!(?error, "no splits to auto-split"))
                    .unwrap_or(false);
                next_load_check = Instant::now() + RELOAD_INTERVAL;
            }
            update_began.store(elapsed_millis(epoch).max(1), Ordering::Relaxed);
            let result = self.auto_splitter.lock().update();
            update_began.store(0, Ordering::Relaxed);
            if let Err(error) = result {
                tracing::info!(?error, "the auto-splitter stopped");
                self.is_stopped.store(true, Ordering::Relaxed);
                let _ = self.app.emit(AUTO_SPLITTER_EVENT, &self.game_id);
                break;
            }
            // Another game may have taken the timer since.
            has_timer = has_timer && speedrun::query(&self.game_id, |_| ()).is_some();
            widgets().insert(self.game_id.clone(), self.auto_splitter.settings_widgets());
            thread::sleep(self.auto_splitter.tick_rate());
        }
        self.is_stopping.store(true, Ordering::Relaxed);
        let _ = watchdog.join();
        self.save_settings();
    }

    fn save_settings(&self) {
        let mut stored = read_stored(&self.stored_path);
        stored.settings = stored_map_of(&self.auto_splitter.settings_map(), 0);
        if let Err(error) = write_stored(&self.stored_path, &stored) {
            tracing::error!(?error, "could not save the auto-splitter settings");
        }
    }
}

fn millis(duration: Duration) -> u64 {
    u64::try_from(duration.as_millis()).unwrap_or(u64::MAX)
}

fn elapsed_millis(epoch: Instant) -> u64 {
    millis(epoch.elapsed())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn settings_survive_saving_and_loading() {
        let mut inner = settings::Map::new();
        inner.insert("level".into(), Value::I64(3));
        let mut list = settings::List::new();
        list.push(Value::F64(1.5));
        list.push(Value::String("any%".into()));
        let mut map = settings::Map::new();
        map.insert("split_on_boss".into(), Value::Bool(true));
        map.insert("nested".into(), Value::Map(inner));
        map.insert("list".into(), Value::List(list));

        let stored = Stored {
            settings: stored_map_of(&map, 0),
            allowed_processes: vec!["game.exe".to_owned()],
        };
        let text = serde_json::to_string(&stored).unwrap();
        let loaded: Stored = serde_json::from_str(&text).unwrap();
        assert!(map_of(&loaded.settings, 0) == map);
        assert_eq!(loaded.allowed_processes, ["game.exe"]);
    }

    #[test]
    fn settings_nested_too_deep_are_dropped() {
        let mut value = StoredValue::Bool(true);
        for _ in 0..=MAX_SETTING_DEPTH + 1 {
            value = StoredValue::List(vec![value]);
        }
        let map = map_of(&[("deep".to_owned(), value)], 0);
        assert!(map.get("deep").is_none());
    }

    fn widget(key: &str, kind: WidgetKind) -> settings::Widget {
        settings::Widget::new(key.into(), key.into(), kind)
    }

    #[test]
    fn only_values_the_setting_offers_are_taken() {
        let widgets = vec![
            widget(
                "split_on_boss",
                WidgetKind::Bool {
                    default_value: false,
                },
            ),
            widget(
                "route",
                WidgetKind::Choice {
                    default_option_key: "any".into(),
                    options: Arc::new(vec![settings::ChoiceOption {
                        key: "any".into(),
                        description: "Any%".into(),
                    }]),
                },
            ),
            widget(
                "note",
                WidgetKind::TextInput {
                    default_value: "".into(),
                },
            ),
        ];
        assert!(checked_value(&widgets, "split_on_boss", SettingInput::Bool(true)).is_ok());
        assert!(checked_value(&widgets, "split_on_boss", SettingInput::Text("x".into())).is_err());
        assert!(checked_value(&widgets, "route", SettingInput::Choice("any".into())).is_ok());
        assert!(
            checked_value(&widgets, "route", SettingInput::Choice("glitchless".into())).is_err()
        );
        assert!(checked_value(&widgets, "note", SettingInput::Text("hello".into())).is_ok());
        assert!(checked_value(&widgets, "note", SettingInput::Text("a\nb".into())).is_err());
        assert!(checked_value(&widgets, "missing", SettingInput::Bool(true)).is_err());
    }
}
