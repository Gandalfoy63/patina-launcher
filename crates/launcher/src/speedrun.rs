//! Speedrun timer (section 8.16): a LiveSplit-style timer with splits per
//! game, kept as LiveSplit `.lss` files, with LiveSplit and other splits
//! files importable. livesplit-core does the timing and the files.
//!
//! Auto-splitters drive the same timer through `autosplit.rs`.

use std::path::{Path, PathBuf};
use std::sync::{LazyLock, Mutex};

use livesplit_core::run::parser::composite;
use livesplit_core::run::saver::livesplit::save_run;
use livesplit_core::{Run, Segment, Time, TimeSpan, Timer, TimerPhase};
use serde::{Deserialize, Serialize};
use tauri::{AppHandle, Emitter, Manager};
use ts_rs::TS;

use crate::error::{CommandError, CommandResult, ErrorCode};
use crate::state::AppState;

const SPLITS_FOLDER: &str = "splits";
/// Splits files are small; anything bigger is not one.
const MAX_SPLITS_BYTES: u64 = 10 * 1024 * 1024;
pub const MAX_SEGMENTS: usize = 200;
pub const MAX_NAME_CHARS: usize = 100;
pub const TIMER_EVENT: &str = "speedrun-timer";

/// The one timer that can run, and the game it times.
struct Active {
    game_id: String,
    timer: Timer,
}

static ACTIVE: LazyLock<Mutex<Option<Active>>> = LazyLock::new(|| Mutex::new(None));

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "snake_case")]
#[ts(export)]
pub enum TimerAction {
    StartOrSplit,
    UndoSplit,
    SkipSplit,
    TogglePause,
    /// Ends the attempt and saves its times and personal bests.
    Reset,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, TS)]
#[serde(rename_all = "snake_case")]
#[ts(export)]
pub enum RunPhase {
    NotRunning,
    Running,
    Paused,
    Ended,
}

#[derive(Debug, Clone, Serialize, TS)]
#[ts(export)]
pub struct SplitView {
    pub name: String,
    /// The personal best's time at this split.
    pub personal_best_ms: Option<f64>,
    pub best_segment_ms: Option<f64>,
    /// This attempt's time at this split, once split.
    pub attempt_ms: Option<f64>,
}

#[derive(Debug, Clone, Serialize, TS)]
#[ts(export)]
pub struct SpeedrunView {
    pub has_splits: bool,
    pub category: String,
    pub attempts: u32,
    pub phase: RunPhase,
    /// The timer's time when this view was made.
    pub current_ms: f64,
    pub current_index: Option<u32>,
    /// Game time, once an auto-splitter set it: real time minus loads.
    pub game_time_ms: Option<f64>,
    pub splits: Vec<SplitView>,
}

fn milliseconds(time: Time) -> Option<f64> {
    time.real_time.map(|span| span.total_milliseconds())
}

fn view_of(run: &Run, phase: RunPhase, current: Option<(TimeSpan, Option<usize>)>) -> SpeedrunView {
    SpeedrunView {
        has_splits: true,
        category: run.category_name().to_owned(),
        attempts: run.attempt_count(),
        phase,
        current_ms: current.map_or(0.0, |(time, _)| time.total_milliseconds()),
        current_index: current
            .and_then(|(_, index)| index)
            .and_then(|index| u32::try_from(index).ok()),
        game_time_ms: None,
        splits: run
            .segments()
            .iter()
            .map(|segment| SplitView {
                name: segment.name().to_owned(),
                personal_best_ms: milliseconds(segment.personal_best_split_time()),
                best_segment_ms: milliseconds(segment.best_segment_time()),
                attempt_ms: (phase != RunPhase::NotRunning)
                    .then(|| milliseconds(segment.split_time()))
                    .flatten(),
            })
            .collect(),
    }
}

fn timer_view(timer: &Timer) -> SpeedrunView {
    let phase = match timer.current_phase() {
        TimerPhase::NotRunning => RunPhase::NotRunning,
        TimerPhase::Running => RunPhase::Running,
        TimerPhase::Paused => RunPhase::Paused,
        TimerPhase::Ended => RunPhase::Ended,
    };
    let snapshot = timer.snapshot();
    let current = snapshot.current_time();
    let time = current.real_time.unwrap_or_default();
    let mut view = view_of(
        timer.run(),
        phase,
        Some((time, timer.current_split_index())),
    );
    view.game_time_ms = current
        .game_time
        .filter(|_| timer.is_game_time_initialized() && phase != RunPhase::NotRunning)
        .map(|span| span.total_milliseconds());
    view
}

fn empty_view() -> SpeedrunView {
    SpeedrunView {
        has_splits: false,
        category: String::new(),
        attempts: 0,
        phase: RunPhase::NotRunning,
        current_ms: 0.0,
        current_index: None,
        game_time_ms: None,
        splits: Vec::new(),
    }
}

fn splits_path(state: &AppState, game_id: &str) -> CommandResult<PathBuf> {
    game_file(state, game_id, "lss")
}

/// A file of the game's in the splits folder. Game ids name files here:
/// only the characters ids are made of.
pub(crate) fn game_file(
    state: &AppState,
    game_id: &str,
    extension: &str,
) -> CommandResult<PathBuf> {
    let is_safe = !game_id.is_empty()
        && game_id
            .chars()
            .all(|character| character.is_ascii_alphanumeric() || "-_".contains(character));
    if !is_safe {
        return Err(CommandError::not_found("game"));
    }
    Ok(state
        .paths
        .data_dir
        .join(SPLITS_FOLDER)
        .join(format!("{game_id}.{extension}")))
}

/// Reads and parses a splits file, refusing big ones. Images and other
/// files a splits file names are never loaded. Blocking.
pub fn read_run(path: &Path) -> CommandResult<Run> {
    let size = std::fs::metadata(path)?.len();
    if size > MAX_SPLITS_BYTES {
        return Err(CommandError::new(
            ErrorCode::InvalidInput,
            "that file is too big to be splits",
        ));
    }
    let bytes = std::fs::read(path)?;
    let parsed = composite::parse_and_fix(&bytes, None).map_err(|_| {
        CommandError::new(
            ErrorCode::InvalidInput,
            "that file is not a splits file Patina knows",
        )
    })?;
    let run = parsed.run;
    if run.segments().is_empty() || run.segments().len() > MAX_SEGMENTS {
        return Err(CommandError::new(
            ErrorCode::InvalidInput,
            "the splits need between 1 and 200 segments",
        ));
    }
    Ok(run)
}

/// Writes a run as a LiveSplit file, through a temporary file. Blocking.
pub fn write_run(path: &Path, run: &Run) -> CommandResult<()> {
    let mut text = String::new();
    save_run(run, &mut text)
        .map_err(|_| CommandError::new(ErrorCode::Internal, "could not write the splits"))?;
    if let Some(parent) = path.parent() {
        std::fs::create_dir_all(parent)?;
    }
    let partial = path.with_extension("lss.partial");
    std::fs::write(&partial, text)?;
    std::fs::rename(&partial, path)?;
    Ok(())
}

fn lock() -> std::sync::MutexGuard<'static, Option<Active>> {
    ACTIVE.lock().expect("speedrun lock is never poisoned")
}

/// The game's splits and, when it is the one timing, the timer.
pub async fn view(state: &AppState, game_id: &str) -> CommandResult<SpeedrunView> {
    if let Some(active) = lock().as_ref().filter(|active| active.game_id == game_id) {
        return Ok(timer_view(&active.timer));
    }
    let path = splits_path(state, game_id)?;
    tokio::task::spawn_blocking(move || {
        if !path.is_file() {
            return Ok(empty_view());
        }
        let run = read_run(&path)?;
        Ok(view_of(&run, RunPhase::NotRunning, None))
    })
    .await?
}

fn ensure_idle_for(game_id: &str) -> CommandResult<()> {
    let mut active = lock();
    let is_timing = active
        .as_ref()
        .is_some_and(|active| active.timer.current_phase() != TimerPhase::NotRunning);
    if is_timing {
        return Err(CommandError::new(
            ErrorCode::InvalidInput,
            "reset the running timer first",
        ));
    }
    if active
        .as_ref()
        .is_some_and(|active| active.game_id == game_id)
    {
        *active = None;
    }
    Ok(())
}

async fn save_new(state: &AppState, game_id: &str, run: Run) -> CommandResult<SpeedrunView> {
    ensure_idle_for(game_id)?;
    let path = splits_path(state, game_id)?;
    let view = view_of(&run, RunPhase::NotRunning, None);
    tokio::task::spawn_blocking(move || write_run(&path, &run)).await??;
    Ok(view)
}

/// New splits for the game, one segment per name.
pub async fn create(
    state: &AppState,
    game_id: &str,
    category: &str,
    names: &[String],
) -> CommandResult<SpeedrunView> {
    let names: Vec<&str> = names.iter().map(|name| name.trim()).collect();
    let is_valid = !names.is_empty()
        && names.len() <= MAX_SEGMENTS
        && names
            .iter()
            .chain(std::iter::once(&category.trim()))
            .all(|name| {
                !name.is_empty()
                    && name.chars().count() <= MAX_NAME_CHARS
                    && !name.chars().any(char::is_control)
            });
    if !is_valid {
        return Err(CommandError::new(
            ErrorCode::InvalidInput,
            "give each split and the category a name of up to 100 characters",
        ));
    }
    let title = sqlx::query_scalar!("SELECT title FROM games WHERE id = ?", game_id)
        .fetch_optional(&state.pool)
        .await?
        .ok_or_else(|| CommandError::not_found("game"))?;
    let mut run = Run::new();
    run.set_game_name(title);
    run.set_category_name(category.trim());
    for name in names {
        run.push_segment(Segment::new(name));
    }
    save_new(state, game_id, run).await
}

/// Imports a LiveSplit (or other timer's) splits file for the game.
pub async fn import(state: &AppState, game_id: &str, file: PathBuf) -> CommandResult<SpeedrunView> {
    let run = tokio::task::spawn_blocking(move || read_run(&file)).await??;
    save_new(state, game_id, run).await
}

/// Runs `action` on the game's timer, loading its splits when it is not
/// the one timing yet. A reset saves the attempt into the splits file.
pub async fn act(
    app: &AppHandle,
    game_id: &str,
    action: TimerAction,
) -> CommandResult<SpeedrunView> {
    let state = app.state::<AppState>();
    let needs_load = lock()
        .as_ref()
        .is_none_or(|active| active.game_id != game_id);
    if needs_load {
        ensure_idle_for(game_id)?;
        let path = splits_path(&state, game_id)?;
        let run = tokio::task::spawn_blocking(move || {
            if path.is_file() {
                read_run(&path).map(Some)
            } else {
                Ok(None)
            }
        })
        .await??
        .ok_or_else(|| CommandError::new(ErrorCode::InvalidInput, "make or import splits first"))?;
        let timer = Timer::new(run).map_err(|_| {
            CommandError::new(ErrorCode::InvalidInput, "the splits have no segments")
        })?;
        *lock() = Some(Active {
            game_id: game_id.to_owned(),
            timer,
        });
    }
    let (view, to_save) = {
        let mut guard = lock();
        let active = guard
            .as_mut()
            .filter(|active| active.game_id == game_id)
            .ok_or_else(|| CommandError::new(ErrorCode::InvalidInput, "another game is timing"))?;
        let timer = &mut active.timer;
        // A refused action, such as undoing with nothing split, changes nothing.
        let _ = match action {
            TimerAction::StartOrSplit => timer.split_or_start(),
            TimerAction::UndoSplit => timer.undo_split(),
            TimerAction::SkipSplit => timer.skip_split(),
            TimerAction::TogglePause => timer.toggle_pause(),
            TimerAction::Reset => timer.reset(true),
        };
        let to_save = (action == TimerAction::Reset).then(|| timer.run().clone());
        (timer_view(timer), to_save)
    };
    if let Some(run) = to_save {
        let path = splits_path(&state, game_id)?;
        tokio::task::spawn_blocking(move || write_run(&path, &run)).await??;
    }
    let _ = app.emit(TIMER_EVENT, game_id);
    Ok(view)
}

/// What an auto-splitter does to the timer.
pub(crate) enum AutoAction {
    Start,
    Split,
    SkipSplit,
    UndoSplit,
    Reset,
    SetGameTime(TimeSpan),
    PauseGameTime,
    ResumeGameTime,
    SetVariable(String, String),
}

/// Loads the game's splits for an auto-splitter, unless another game is
/// timing. False when there is no timer it may drive. Blocking.
pub(crate) fn load_for_auto_splitter(state: &AppState, game_id: &str) -> CommandResult<bool> {
    if lock()
        .as_ref()
        .is_some_and(|active| active.game_id == game_id)
    {
        return Ok(true);
    }
    if ensure_idle_for(game_id).is_err() {
        return Ok(false);
    }
    let path = splits_path(state, game_id)?;
    if !path.is_file() {
        return Ok(false);
    }
    let Ok(timer) = Timer::new(read_run(&path)?) else {
        return Ok(false);
    };
    let mut active = lock();
    if active
        .as_ref()
        .is_some_and(|active| active.game_id != game_id)
    {
        return Ok(false);
    }
    *active = Some(Active {
        game_id: game_id.to_owned(),
        timer,
    });
    Ok(true)
}

/// Reads the game's timer, when it is the one loaded.
pub(crate) fn query<R>(game_id: &str, read: impl FnOnce(&Timer) -> R) -> Option<R> {
    lock()
        .as_ref()
        .filter(|active| active.game_id == game_id)
        .map(|active| read(&active.timer))
}

/// Runs an auto-splitter's action on the game's timer, saving the attempt
/// on a reset. Blocking: it runs on the auto-splitter's own thread.
pub(crate) fn auto_act(app: &AppHandle, game_id: &str, action: AutoAction) {
    let is_visible = !matches!(
        action,
        AutoAction::SetGameTime(_) | AutoAction::SetVariable(..)
    );
    let is_reset = matches!(action, AutoAction::Reset);
    let to_save = {
        let mut guard = lock();
        let Some(active) = guard.as_mut().filter(|active| active.game_id == game_id) else {
            return;
        };
        let timer = &mut active.timer;
        // As in LiveSplit, an action the timer refuses (splitting before
        // the start, say) changes nothing and is not an error.
        let _ = match action {
            AutoAction::Start => timer.start().and_then(|_| timer.initialize_game_time()),
            AutoAction::Split => timer.split(),
            AutoAction::SkipSplit => timer.skip_split(),
            AutoAction::UndoSplit => timer.undo_split(),
            AutoAction::Reset => timer.reset(true),
            AutoAction::SetGameTime(time) => timer.set_game_time(time),
            AutoAction::PauseGameTime => timer.pause_game_time(),
            AutoAction::ResumeGameTime => timer.resume_game_time(),
            AutoAction::SetVariable(name, value) => {
                timer.set_custom_variable(name.as_str(), value.as_str());
                Ok(livesplit_core::event::Event::CustomVariableSet)
            }
        };
        is_reset.then(|| timer.run().clone())
    };
    if let Some(run) = to_save {
        let state = app.state::<AppState>();
        let saved = splits_path(&state, game_id).and_then(|path| write_run(&path, &run));
        if let Err(error) = saved {
            tracing::error!(?error, "could not save the auto-split attempt");
        }
    }
    if is_visible {
        let _ = app.emit(TIMER_EVENT, game_id);
    }
}

/// The split hotkey: the timing game, else the running game.
pub fn hotkey_split(app: &AppHandle) {
    let timing = lock().as_ref().map(|active| active.game_id.clone());
    let game_id = timing.or_else(|| {
        app.state::<AppState>()
            .running
            .lock()
            .expect("running lock is never poisoned")
            .keys()
            .next()
            .cloned()
    });
    let Some(game_id) = game_id else {
        return;
    };
    let app = app.clone();
    tauri::async_runtime::spawn(async move {
        if let Err(error) = act(&app, &game_id, TimerAction::StartOrSplit).await {
            tracing::info!(?error, "the split hotkey did nothing");
        }
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    fn run(names: &[&str]) -> Run {
        let mut run = Run::new();
        run.set_game_name("Celeste");
        run.set_category_name("Any%");
        for name in names {
            run.push_segment(Segment::new(*name));
        }
        run
    }

    #[test]
    fn a_finished_attempt_becomes_the_personal_best_in_the_saved_file() {
        let folder = tempfile::tempdir().unwrap();
        let path = folder.path().join("game.lss");
        let mut timer = Timer::new(run(&["Forsaken City", "Old Site"])).unwrap();
        timer.split_or_start().unwrap();
        timer.split_or_start().unwrap();
        timer.split_or_start().unwrap();
        assert_eq!(timer.current_phase(), TimerPhase::Ended);
        timer.reset(true).unwrap();
        write_run(&path, timer.run()).unwrap();

        let saved = read_run(&path).unwrap();
        assert_eq!(saved.attempt_count(), 1);
        assert_eq!(saved.category_name(), "Any%");
        assert!(
            saved.segments()[1]
                .personal_best_split_time()
                .real_time
                .is_some()
        );
        let view = view_of(&saved, RunPhase::NotRunning, None);
        assert_eq!(view.splits.len(), 2);
        assert!(view.splits[0].attempt_ms.is_none());
    }

    #[test]
    fn files_that_are_not_splits_are_refused() {
        let folder = tempfile::tempdir().unwrap();
        let path = folder.path().join("notes.lss");
        std::fs::write(&path, "just some notes").unwrap();
        assert!(read_run(&path).is_err());
    }
}
