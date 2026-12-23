//! What Patina remembers about its last update, so a version that does not
//! start gives its place back to the one before. The new version is on trial
//! until its window has worked for a moment.
//!
//! Read in `main`, before the window toolkit and the database: those are what
//! a bad version fails at.

use std::fs::{File, TryLockError};
use std::io::{self, Write};
use std::path::{Path, PathBuf};
use std::sync::Mutex;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::time::{Duration, SystemTime};

use serde::{Deserialize, Serialize};

const APP_FOLDER: &str = "app.patina.launcher";
const UPDATE_FOLDER: &str = "update";
const STATE_FILE: &str = "state.json";
const LOCK_FILE: &str = "running.lock";
/// One digit: the starts of a version on trial. Written over in place, which
/// works on a full disk, where a new state file does not.
const COUNTER_FILE: &str = "starts";
/// How often a version may start without its window working.
const MAX_FAILED_STARTS: u32 = 2;
/// How often the installer of the version before is run to go back. Patina
/// closes for it, so one that always fails would keep Patina from opening.
const MAX_ROLLBACK_TRIES: u32 = 2;
/// How long the window must work before the new version is trusted.
const TRIAL_AFTER_WINDOW: Duration = Duration::from_secs(10);

pub const VERSION: &str = env!("CARGO_PKG_VERSION");

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Phase {
    /// In place, and not yet known to work.
    Trial,
    Confirmed,
    /// It did not work: the version before is back, or about to be.
    RolledBack,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct UpdateRecord {
    pub from: String,
    pub to: String,
    /// The AppImage, or the installed program on Windows.
    pub target: PathBuf,
    /// What brings the version before back: its AppImage on Linux, its
    /// installer on Windows. None when there was nothing to keep.
    pub backup: Option<PathBuf>,
    /// BLAKE3 of the backup, for the installer that is run and not swapped.
    #[serde(default)]
    pub backup_checksum: Option<String>,
    /// The library database as it was before the update.
    #[serde(default)]
    pub database_copy: Option<PathBuf>,
    /// Starts of the new version whose window has not worked yet.
    #[serde(default)]
    pub starts: u32,
    pub phase: Phase,
    /// Big Picture was on when the update restarted Patina.
    #[serde(default)]
    pub is_big_picture: bool,
    /// The restart after the update has not happened yet.
    #[serde(default)]
    pub is_restart_pending: bool,
    /// How often the installer of the version before was run to go back.
    #[serde(default)]
    pub rollback_tries: u32,
    /// The program that was rejected. Another one there now was put by hand.
    #[serde(default)]
    pub rejected_program: Option<ProgramStamp>,
}

/// Tells one program file from the next without reading it.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct ProgramStamp {
    size: u64,
    changed_at: Option<SystemTime>,
}

impl ProgramStamp {
    fn of(program: &Path) -> Option<Self> {
        let metadata = std::fs::metadata(program).ok()?;
        Some(Self {
            size: metadata.len(),
            changed_at: metadata.modified().ok(),
        })
    }
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct UpdateFile {
    #[serde(default)]
    pub last: Option<UpdateRecord>,
    /// Versions that did not start here. Offered again only when asked for.
    #[serde(default)]
    pub rejected: Vec<String>,
    /// An update that closed Patina and then did not start.
    #[serde(default)]
    pub failed_restart: Option<FailedRestart>,
    /// This version failed, and the one before could not be put back.
    #[serde(default)]
    pub failed_rollback: Option<String>,
    /// The library as it was before this version changed its layout, when no
    /// update made a copy: this version was installed by hand, or by 0.1.5.
    #[serde(default)]
    pub library_copies: Vec<PathBuf>,
    /// This version worked once since those copies were made.
    #[serde(default)]
    pub has_library_worked: bool,
    /// Files of past updates that are still to be removed.
    #[serde(default)]
    pub leftovers: Vec<PathBuf>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct FailedRestart {
    pub version: String,
    pub is_big_picture: bool,
}

/// Patina's folder for updates.
pub fn folder() -> io::Result<PathBuf> {
    dirs::data_local_dir()
        .map(|data| data.join(APP_FOLDER).join(UPDATE_FOLDER))
        .ok_or_else(|| io::Error::new(io::ErrorKind::NotFound, "no data folder"))
}

/// A missing or damaged file means no update is pending: it must never undo
/// a version that works.
pub fn read(folder: &Path) -> UpdateFile {
    let content = match std::fs::read(folder.join(STATE_FILE)) {
        Ok(content) => content,
        Err(error) if error.kind() == io::ErrorKind::NotFound => return UpdateFile::default(),
        Err(error) => {
            tracing::warn!(%error, "could not read the update state");
            return UpdateFile::default();
        }
    };
    serde_json::from_slice(&content).unwrap_or_else(|error| {
        tracing::warn!(%error, "the update state is damaged and starts over");
        UpdateFile::default()
    })
}

/// Written beside the old one, flushed, then renamed: never half a file.
pub fn write(folder: &Path, state: &UpdateFile) -> io::Result<()> {
    std::fs::create_dir_all(folder)?;
    let partial = folder.join("state.part");
    let mut file = File::create(&partial)?;
    file.write_all(&serde_json::to_vec_pretty(state)?)?;
    file.sync_all()?;
    drop(file);
    std::fs::rename(&partial, folder.join(STATE_FILE))?;
    // Windows has no flush for a folder.
    #[cfg(unix)]
    File::open(folder)?.sync_all()?;
    Ok(())
}

/// [`write`], and on a full disk once more after making some room.
fn write_in_need(folder: &Path, state: &UpdateFile) -> io::Result<()> {
    let Err(error) = write(folder, state) else {
        return Ok(());
    };
    tracing::warn!(%error, "could not write the update state, making room");
    make_room(folder, state);
    write(folder, state)
}

/// Removes what no update needs any more. Best effort: whoever calls this
/// goes on without the room too.
fn make_room(folder: &Path, state: &UpdateFile) {
    crate::update_log::shrink(folder);
    let mut unused = vec![folder.join("state.part")];
    #[cfg(target_os = "linux")]
    if let Some(last) = &state.last {
        unused.extend(crate::app_image_swap::staged_file(&last.target));
    }
    #[cfg(not(target_os = "linux"))]
    let _ = state;
    unused.retain(|path| remove_if_there(path).is_err());
    if !unused.is_empty() {
        tracing::warn!(count = unused.len(), "could not make all the room");
    }
}

fn reset_counter(folder: &Path) -> io::Result<()> {
    std::fs::create_dir_all(folder)?;
    let mut file = File::create(folder.join(COUNTER_FILE))?;
    file.write_all(b"0")?;
    file.sync_all()
}

fn write_counter(folder: &Path, starts: u32) -> io::Result<()> {
    let digit = char::from_digit(starts.min(9), 10).expect("at most nine");
    let mut file = File::options()
        .write(true)
        .open(folder.join(COUNTER_FILE))?;
    file.write_all(digit.to_string().as_bytes())?;
    file.sync_data()
}

fn read_counter(folder: &Path) -> u32 {
    std::fs::read_to_string(folder.join(COUNTER_FILE))
        .ok()
        .and_then(|digit| digit.trim().parse().ok())
        .unwrap_or(0)
}

static LOCK: Mutex<Option<File>> = Mutex::new(None);

/// Makes this process the one that counts starts and installs updates.
/// Without a session bus two Patinas can run at once. Held until this process
/// ends or is replaced. False when another Patina holds it.
pub fn hold(folder: &Path) -> io::Result<bool> {
    let mut held = LOCK.lock().expect("update lock is never poisoned");
    if held.is_some() {
        return Ok(true);
    }
    std::fs::create_dir_all(folder)?;
    let file = File::options()
        .create(true)
        .truncate(false)
        .write(true)
        .open(folder.join(LOCK_FILE))?;
    match file.try_lock() {
        Ok(()) => {
            *held = Some(file);
            Ok(true)
        }
        Err(TryLockError::WouldBlock) => Ok(false),
        Err(TryLockError::Error(error)) => Err(error),
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum StartAction {
    Continue,
    CountTrial,
    RollBack,
    /// The record is about something that is over.
    Forget,
    /// The version before cannot be put back: this one is all there is.
    GiveUp,
}

/// What `version`, started from `program`, does about the last update.
pub fn on_start(
    state: &UpdateFile,
    version: &str,
    program: &Path,
    is_backup_usable: bool,
) -> StartAction {
    let is_replaced = |last: &UpdateRecord| {
        last.rejected_program.is_some() && last.rejected_program != ProgramStamp::of(program)
    };
    let Some(last) = &state.last else {
        return StartAction::Continue;
    };
    // Another copy of Patina on this PC, such as a development build.
    if last.target != program {
        return StartAction::Continue;
    }
    match last.phase {
        // Stopped before the swap, or another version was put here by hand.
        Phase::Trial | Phase::Confirmed if version != last.to => StartAction::Forget,
        Phase::Trial if last.starts >= MAX_FAILED_STARTS && is_backup_usable => {
            StartAction::RollBack
        }
        Phase::Trial => StartAction::CountTrial,
        Phase::Confirmed => StartAction::Continue,
        // The person put the same version there again.
        Phase::RolledBack if version == last.to && is_replaced(last) => StartAction::Forget,
        Phase::RolledBack if version == last.to && last.rollback_tries >= MAX_ROLLBACK_TRIES => {
            StartAction::GiveUp
        }
        // Stopped between noting the rollback and doing it.
        Phase::RolledBack if version == last.to && is_backup_usable => StartAction::RollBack,
        Phase::RolledBack if version == last.from => StartAction::Continue,
        Phase::RolledBack => StartAction::Forget,
    }
}

/// Whether the backup can take the new version's place.
fn is_backup_usable(record: &UpdateRecord) -> bool {
    record.backup.as_deref().is_some_and(is_complete)
}

#[cfg(target_os = "linux")]
fn is_complete(backup: &Path) -> bool {
    crate::app_image_swap::check_file(backup).is_ok()
}

#[cfg(not(target_os = "linux"))]
fn is_complete(backup: &Path) -> bool {
    backup.is_file()
}

/// The file an update of this Patina replaces.
pub fn program() -> io::Result<PathBuf> {
    #[cfg(target_os = "linux")]
    if let Some(appimage) = std::env::var_os("APPIMAGE") {
        return Ok(crate::app_image_swap::resolve(Path::new(&appimage)));
    }
    std::env::current_exe()
}

/// Call early in `main`. Counts a start of a version on trial, and gives its
/// place back when it had its chances. Does not return then.
pub fn begin() {
    let folder = match folder() {
        Ok(folder) => folder,
        Err(error) => {
            eprintln!("Patina cannot watch over its updates: {error}");
            return;
        }
    };
    // No update was ever made here: nothing to read or to log.
    if !folder.join(STATE_FILE).is_file() {
        return;
    }
    crate::update_log::during(&folder, || {
        #[cfg(target_os = "linux")]
        note_running_backup(&folder);
        if let Err(error) = check_start(&folder) {
            tracing::error!(%error, "could not follow up on the last update");
        }
    });
}

fn check_start(folder: &Path) -> io::Result<()> {
    // Opening Patina again while it runs is not a failed start.
    if !hold(folder)? {
        return Ok(());
    }
    if RUNS_FROM_BACKUP.load(Ordering::SeqCst) {
        // The record is about the version at the other path, not this one.
        return leave_backup(folder);
    }
    let mut state = read(folder);
    let program = program()?;
    if follow_move(&mut state, VERSION, &program) {
        tracing::info!("Patina was moved since the last update");
        if let Err(error) = write_in_need(folder, &state) {
            tracing::warn!(%error, "could not note where Patina is now");
        }
    }
    if let Some(last) = &mut state.last {
        last.starts = last.starts.max(read_counter(folder));
    }
    let is_usable = state.last.as_ref().is_some_and(is_backup_usable);
    match on_start(&state, VERSION, &program, is_usable) {
        StartAction::Continue => Ok(()),
        StartAction::CountTrial => match count_start(folder, &mut state) {
            // A start that cannot be counted would be tried for ever.
            Err(error) if is_usable => {
                tracing::error!(%error, "could not count this start");
                go_back(folder);
                Ok(())
            }
            counted => counted,
        },
        StartAction::Forget => {
            tracing::info!(version = VERSION, "the last update is over, cleaning up");
            forget(folder, state)
        }
        StartAction::GiveUp => {
            tracing::error!(version = VERSION, "the version before cannot be put back");
            state.failed_rollback = Some(VERSION.to_owned());
            forget(folder, state)
        }
        StartAction::RollBack => {
            go_back(folder);
            Ok(())
        }
    }
}

/// Counts a start of the version on trial, in two places: one of them is
/// enough. Fails when neither could be written.
fn count_start(folder: &Path, state: &mut UpdateFile) -> io::Result<()> {
    let Some(last) = &mut state.last else {
        return Ok(());
    };
    last.starts += 1;
    tracing::info!(
        version = last.to,
        start = last.starts,
        "a new version starts"
    );
    let counted = write_counter(folder, last.starts);
    match write_in_need(folder, state) {
        Err(error) if counted.is_ok() => {
            tracing::warn!(%error, "could not note this start in the update state");
            Ok(())
        }
        written => written,
    }
}

/// The AppImage was moved, by the person or by a tool that keeps them in one
/// folder: the record goes with it. Whether it did.
fn follow_move(state: &mut UpdateFile, version: &str, program: &Path) -> bool {
    let Some(last) = &mut state.last else {
        return false;
    };
    let is_moved = last.target != program
        && last.to == version
        && matches!(last.target.try_exists(), Ok(false))
        && is_installed_program(program);
    if is_moved {
        // Its files beside the old path are still known by the backup's.
        last.target = program.to_path_buf();
    }
    is_moved
}

/// Not a development build, which an update must never replace.
#[cfg(target_os = "linux")]
fn is_installed_program(program: &Path) -> bool {
    is_complete(program)
}

#[cfg(not(target_os = "linux"))]
fn is_installed_program(_program: &Path) -> bool {
    !cfg!(debug_assertions)
}

/// Returns only when this version has to go on.
fn go_back(folder: &Path) {
    tracing::error!(version = VERSION, "this version did not start, going back");
    let error = start_previous(folder);
    tracing::error!(%error, "could not go back, starting this version once more");
}

/// The version before runs from the file kept for it, because it could not be
/// put back. Its place still holds the version that does not start.
static RUNS_FROM_BACKUP: AtomicBool = AtomicBool::new(false);

/// Learns whether this is the version before, run from its kept file. The
/// menu, the start at login and links must go on naming Patina's own place:
/// the kept file goes away.
#[cfg(target_os = "linux")]
fn note_running_backup(folder: &Path) {
    let Some(last) = read(folder).last else {
        return;
    };
    let is_backup = std::env::var_os("APPIMAGE").is_some()
        && program().is_ok_and(|program| last.backup.as_ref() == Some(&program));
    if !is_backup {
        return;
    }
    tracing::warn!("this version runs from the file that was kept of it");
    RUNS_FROM_BACKUP.store(true, Ordering::SeqCst);
    // SAFETY: `begin` runs at the start of `main`, before any other thread.
    unsafe { std::env::set_var("APPIMAGE", &last.target) };
}

/// When the version before runs from its kept file, tries again to put it in
/// its place. Nothing may replace or remove that file before this worked.
pub fn leave_backup(folder: &Path) -> io::Result<()> {
    if !RUNS_FROM_BACKUP.load(Ordering::SeqCst) {
        return Ok(());
    }
    // Opened by hand, while the newer version works.
    let is_failed_update = read(folder)
        .last
        .is_some_and(|last| last.phase != Phase::Confirmed);
    #[cfg(target_os = "linux")]
    if is_failed_update {
        roll_back(folder)?;
        RUNS_FROM_BACKUP.store(false, Ordering::SeqCst);
    }
    #[cfg(not(target_os = "linux"))]
    let _ = is_failed_update;
    Ok(())
}

/// Puts the version before back and becomes it. Returns only on failure.
#[cfg(target_os = "linux")]
pub fn start_previous(folder: &Path) -> io::Error {
    let error = match roll_back(folder) {
        Ok(record) => {
            return crate::relaunch::become_app_image(&record.target, record.is_big_picture);
        }
        Err(error) => error,
    };
    // The kept file still runs where it is.
    let Some(last) = read(folder).last.filter(is_backup_usable) else {
        return error;
    };
    tracing::error!(%error, "could not put the version before back, starting its copy");
    match &last.backup {
        Some(backup) => crate::relaunch::become_app_image(backup, last.is_big_picture),
        None => error,
    }
}

/// Runs the installer of the version before, which starts it at its end.
#[cfg(windows)]
fn start_previous(folder: &Path) -> io::Error {
    match run_previous_installer(folder) {
        Ok(()) => std::process::exit(0),
        Err(error) => error,
    }
}

#[cfg(not(any(target_os = "linux", windows)))]
fn start_previous(_folder: &Path) -> io::Error {
    io::Error::from(io::ErrorKind::Unsupported)
}

/// The state once the new version is known not to work here, and its record.
fn rejected(mut state: UpdateFile) -> io::Result<(UpdateFile, UpdateRecord)> {
    let Some(last) = &mut state.last else {
        return Err(io::Error::new(
            io::ErrorKind::NotFound,
            "there is no update to go back from",
        ));
    };
    last.phase = Phase::RolledBack;
    last.is_restart_pending = true;
    last.rejected_program = ProgramStamp::of(&last.target);
    let record = last.clone();
    if !state.rejected.contains(&record.to) {
        state.rejected.push(record.to.clone());
    }
    Ok((state, record))
}

/// Puts the previous AppImage back in place of the one on trial.
#[cfg(target_os = "linux")]
pub fn roll_back(folder: &Path) -> io::Result<UpdateRecord> {
    let state = read(folder);
    let Some(backup) = state
        .last
        .as_ref()
        .filter(|last| is_backup_usable(last))
        .and_then(|last| last.backup.clone())
    else {
        return Err(io::Error::new(
            io::ErrorKind::NotFound,
            "the version before was not kept",
        ));
    };
    let (state, record) = rejected(state)?;
    // Noted before anything moves, so a rollback cut short is finished at the
    // next start. A full disk must not stop it: the rename needs no room.
    let noted = write_in_need(folder, &state);
    crate::app_image_swap::roll_back(&record.target, &backup)?;
    tracing::info!(from = %record.to, to = %record.from, "the version before is back");
    if noted.is_err()
        && let Err(error) = write(folder, &state)
    {
        tracing::error!(%error, "could not note that the version before is back");
    }
    Ok(record)
}

#[cfg(windows)]
fn run_previous_installer(folder: &Path) -> io::Result<()> {
    let state = read(folder);
    let Some((installer, checksum)) = state
        .last
        .as_ref()
        .and_then(|last| Some((last.backup.clone()?, last.backup_checksum.clone()?)))
    else {
        return Err(io::Error::new(
            io::ErrorKind::NotFound,
            "the installer of the version before was not kept",
        ));
    };
    if crate::downloads::blake3_file(&installer)? != checksum {
        return Err(io::Error::new(
            io::ErrorKind::InvalidData,
            "the kept installer is damaged",
        ));
    }
    let (mut state, _) = rejected(state)?;
    if let Some(last) = &mut state.last {
        last.rollback_tries += 1;
    }
    // Uncounted, a failing installer would run at every start.
    write_in_need(folder, &state)?;
    // As the updater does: passive, over the installed copy, then start it.
    std::process::Command::new(installer)
        .args(["/P", "/UPDATE", "/R"])
        .spawn()?;
    Ok(())
}

/// Notes an update that is about to run, in place of the last one.
pub fn begin_update(folder: &Path, record: UpdateRecord) -> io::Result<()> {
    reset_counter(folder)?;
    let mut state = read(folder);
    // Nothing names the files of the last one any more: they are large, and
    // may lie beside a Patina that was elsewhere.
    if let Some(before) = state.last.replace(record) {
        state.leftovers.extend(kept_files(&before));
    }
    write(folder, &state)?;
    if let Err(error) = sweep(folder, state) {
        tracing::warn!(%error, "could not note what is left of earlier updates");
    }
    Ok(())
}

/// Notes that this version comes back because `version` did not start. The
/// restart may carry `--minimized`: without this Patina would stay hidden.
pub fn note_failed_restart(folder: &Path, version: &str, is_big_picture: bool) -> io::Result<()> {
    let mut state = read(folder);
    state.failed_restart = Some(FailedRestart {
        version: version.to_owned(),
        is_big_picture,
    });
    write(folder, &state)
}

/// Blocking. The version that did not start, told once.
pub fn take_failed_restart(folder: &Path) -> io::Result<Option<String>> {
    let mut state = read(folder);
    let Some(failed) = state.failed_restart.take() else {
        return Ok(None);
    };
    write(folder, &state)?;
    Ok(Some(failed.version))
}

/// Blocking. The version that failed and could not be replaced, told once.
pub fn take_failed_rollback(folder: &Path) -> io::Result<Option<String>> {
    let mut state = read(folder);
    let Some(version) = state.failed_rollback.take() else {
        return Ok(None);
    };
    write(folder, &state)?;
    Ok(Some(version))
}

/// Undoes an update that this version was making and that did not get to its
/// restart. The new version was never tried, so it is not to blame.
pub fn abandon(folder: &Path) -> io::Result<()> {
    let mut state = read(folder);
    let is_this_update = |last: &UpdateRecord| last.phase == Phase::Trial && last.from == VERSION;
    let Some(last) = state.last.take_if(|last| is_this_update(last)) else {
        return Ok(());
    };
    #[cfg(target_os = "linux")]
    if crate::app_image_swap::is_swapped(&last.target)? {
        let Some(backup) = &last.backup else {
            // A repair: there was no working file, and now there is one.
            return Ok(());
        };
        crate::app_image_swap::roll_back(&last.target, backup)?;
    }
    state.leftovers.extend(last.database_copy);
    write(folder, &state)?;
    sweep(folder, state)
}

/// Ends the record and removes the files kept for it. Files that cannot be
/// removed are only a matter of room: they never keep the record alive.
fn forget(folder: &Path, mut state: UpdateFile) -> io::Result<()> {
    if let Some(last) = state.last.take() {
        state.leftovers.extend(kept_files(&last));
    }
    write_in_need(folder, &state)?;
    sweep(folder, state)
}

/// What an update keeps until it is over. The installer stays on Windows: it
/// is the way back from the next update.
fn kept_files(record: &UpdateRecord) -> Vec<PathBuf> {
    let mut kept: Vec<PathBuf> = record.database_copy.iter().cloned().collect();
    #[cfg(target_os = "linux")]
    kept.extend(crate::app_image_swap::work_folders(
        &record.target,
        record.backup.as_deref(),
    ));
    kept
}

/// Removes the leftovers of past updates. One that cannot be removed now, as
/// on a drive mounted read-only, is tried again the next time.
fn sweep(folder: &Path, mut state: UpdateFile) -> io::Result<()> {
    // The kept file this process runs from is among them.
    if state.leftovers.is_empty() || RUNS_FROM_BACKUP.load(Ordering::SeqCst) {
        return Ok(());
    }
    let in_use = state.last.as_ref().map(kept_files).unwrap_or_default();
    let count = state.leftovers.len();
    state.leftovers.retain(|path| {
        if in_use.contains(path) {
            return false;
        }
        let Err(error) = remove_leftover(path) else {
            return false;
        };
        tracing::warn!(%error, "could not remove a file of an earlier update");
        true
    });
    if state.leftovers.len() == count {
        return Ok(());
    }
    write(folder, &state)
}

fn remove_leftover(path: &Path) -> io::Result<()> {
    #[cfg(target_os = "linux")]
    if crate::app_image_swap::is_work_folder(path) {
        return crate::app_image_swap::remove_work_folder(path);
    }
    remove_if_there(path)
}

pub(crate) fn remove_if_there(path: &Path) -> io::Result<()> {
    match std::fs::remove_file(path) {
        Err(error) if error.kind() != io::ErrorKind::NotFound => Err(error),
        _ => Ok(()),
    }
}

static HAS_WORKING_WINDOW: AtomicBool = AtomicBool::new(false);
/// Changes when the window reports in and when its web process stops, so only
/// the last wait counts.
static WINDOW_LIFE: AtomicU64 = AtomicU64::new(0);

/// The window has loaded and answers. A new version is trusted once that
/// lasted a moment.
pub async fn window_works() {
    HAS_WORKING_WINDOW.store(true, Ordering::SeqCst);
    let life = WINDOW_LIFE.fetch_add(1, Ordering::SeqCst) + 1;
    tokio::time::sleep(TRIAL_AFTER_WINDOW).await;
    if WINDOW_LIFE.load(Ordering::SeqCst) != life {
        return;
    }
    match tokio::task::spawn_blocking(trust_this_version).await {
        Ok(Ok(())) => {}
        Ok(Err(error)) => tracing::error!(%error, "could not note that this version works"),
        Err(error) => tracing::error!(%error, "could not note that this version works"),
    }
}

/// The window's web process stopped: what it reported before is void.
pub fn window_stopped() {
    HAS_WORKING_WINDOW.store(false, Ordering::SeqCst);
    WINDOW_LIFE.fetch_add(1, Ordering::SeqCst);
}

/// Patina closes the normal way. Closing it soon after an update is no crash.
pub fn closing() {
    if let Err(error) = folder().and_then(|folder| leave_backup(&folder)) {
        tracing::error!(%error, "could not put this version back in its place");
    }
    if HAS_WORKING_WINDOW.load(Ordering::SeqCst)
        && let Err(error) = trust_this_version()
    {
        tracing::error!(%error, "could not note that this version works");
    }
}

static HAS_REPORTED: AtomicBool = AtomicBool::new(false);

/// Blocking. Ends the trial of the version that runs, or cleans up after an
/// earlier one.
pub fn trust_this_version() -> io::Result<()> {
    let folder = folder()?;
    if !hold(&folder)? {
        return Ok(());
    }
    let is_first = !HAS_REPORTED.load(Ordering::SeqCst);
    trust(&folder, VERSION, &program()?, is_first)?;
    HAS_REPORTED.store(true, Ordering::SeqCst);
    Ok(())
}

/// `is_first`: this start had not been noted as a good one yet. What was kept
/// stays through the first good start and goes after the second.
fn trust(folder: &Path, version: &str, program: &Path, is_first: bool) -> io::Result<()> {
    let mut state = read(folder);
    if !is_first {
        return sweep(folder, state);
    }
    let before = state.clone();
    let is_own = |last: &UpdateRecord| last.target == program && last.to == version;
    match state.last.take_if(|last| is_own(last)) {
        Some(mut last) if last.phase == Phase::Trial => {
            last.phase = Phase::Confirmed;
            last.starts = 0;
            tracing::info!(version, "the new version works");
            state.last = Some(last);
        }
        Some(last) if last.phase == Phase::Confirmed => {
            tracing::info!(version, "removing the version before");
            state.leftovers.extend(kept_files(&last));
        }
        Some(last) => state.last = Some(last),
        None => {}
    }
    if state.has_library_worked {
        state.leftovers.append(&mut state.library_copies);
        state.has_library_worked = false;
    } else if !state.library_copies.is_empty() {
        state.has_library_worked = true;
    }
    if state != before {
        write_in_need(folder, &state)?;
    }
    sweep(folder, state)
}

/// Whether the update that brought `version` already copied the library.
pub fn has_library_copy(folder: &Path, version: &str) -> bool {
    read(folder).last.is_some_and(|last| {
        last.to == version
            && last.phase == Phase::Trial
            && last.database_copy.is_some_and(|copy| copy.is_file())
    })
}

/// Where the library goes before `version` changes its layout from `schema`.
/// Named after both: a change that stopped halfway keeps the first copy.
pub fn library_copy_path(folder: &Path, version: &str, schema: i64) -> PathBuf {
    folder.join(format!("patina-before-{version}-from-{schema}.db"))
}

/// Notes a copy, so it goes away once this version has proven itself.
pub fn note_library_copy(folder: &Path, copy: PathBuf) -> io::Result<()> {
    let mut state = read(folder);
    if !state.library_copies.contains(&copy) {
        state.library_copies.push(copy);
    }
    state.has_library_worked = false;
    write(folder, &state)
}

/// Whether the version that runs is on trial.
pub fn is_on_trial(folder: &Path) -> bool {
    read(folder)
        .last
        .is_some_and(|last| last.phase == Phase::Trial && last.to == VERSION)
}

/// The rollback the person was not told about yet.
pub fn unreported_rollback(folder: &Path) -> Option<UpdateRecord> {
    read(folder)
        .last
        .filter(|last| last.phase == Phase::RolledBack && last.from == VERSION)
}

/// The person knows about the rollback: the copy of the database can go, the
/// list of versions that failed stays.
pub fn report_rollback(folder: &Path) -> io::Result<()> {
    // Until this version is back in its place the record says how to get there.
    leave_backup(folder)?;
    let state = read(folder);
    if state
        .last
        .as_ref()
        .is_some_and(|last| last.phase == Phase::RolledBack)
    {
        return forget(folder, state);
    }
    Ok(())
}

/// Whether an update restarted Patina, and into Big Picture. Told once.
pub fn take_restart(folder: &Path) -> Option<bool> {
    let mut state = read(folder);
    if let Some(failed) = &state.failed_restart {
        return Some(failed.is_big_picture);
    }
    let last = state
        .last
        .as_mut()
        .filter(|last| last.is_restart_pending && (last.to == VERSION || last.from == VERSION))?;
    last.is_restart_pending = false;
    let is_big_picture = last.is_big_picture;
    if let Err(error) = write(folder, &state) {
        tracing::warn!(%error, "could not note the restart");
    }
    Some(is_big_picture)
}

/// Blocking. After a rollback, when the version before cannot open the
/// database the newer one changed: puts the copy made before the update back.
/// The other one stays beside it. False when there is no such copy, or when
/// another Patina may have the database open.
pub fn restore_database(folder: &Path, database: &Path) -> io::Result<bool> {
    let Some(last) = read(folder)
        .last
        .filter(|last| last.phase == Phase::RolledBack)
    else {
        return Ok(false);
    };
    let Some(copy) = last.database_copy.filter(|copy| copy.is_file()) else {
        return Ok(false);
    };
    if !hold(folder)? {
        return Ok(false);
    }
    let partial = with_suffix(database, ".restoring");
    std::fs::copy(&copy, &partial)?;
    File::options().write(true).open(&partial)?.sync_all()?;
    // The database keeps its name until the copy takes it in one rename:
    // without one there, Patina would start with an empty library.
    let aside = free_name(&with_suffix(database, &format!(".{}", last.to)))?;
    if database.try_exists()? && std::fs::hard_link(database, &aside).is_err() {
        std::fs::copy(database, &aside)?;
        File::options().write(true).open(&aside)?.sync_all()?;
    }
    // Its log must not be applied to the copy.
    for suffix in ["-wal", "-shm"] {
        match std::fs::rename(with_suffix(database, suffix), with_suffix(&aside, suffix)) {
            Err(error) if error.kind() != io::ErrorKind::NotFound => return Err(error),
            _ => {}
        }
    }
    std::fs::rename(&partial, database)?;
    #[cfg(unix)]
    if let Some(parent) = database.parent() {
        File::open(parent)?.sync_all()?;
    }
    tracing::warn!("the library from before the update is back");
    Ok(true)
}

fn with_suffix(path: &Path, suffix: &str) -> PathBuf {
    let mut name = path.as_os_str().to_owned();
    name.push(suffix);
    PathBuf::from(name)
}

/// `path`, or the first of `path.2`, `path.3` and so on that is free.
fn free_name(path: &Path) -> io::Result<PathBuf> {
    let mut free = path.to_path_buf();
    let mut number = 2;
    while free.try_exists()? {
        free = with_suffix(path, &format!(".{number}"));
        number += 1;
    }
    Ok(free)
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;

    pub(crate) fn record(target: &Path, phase: Phase, starts: u32) -> UpdateRecord {
        UpdateRecord {
            from: "1.0.0".into(),
            to: "1.1.0".into(),
            target: target.to_path_buf(),
            backup: None,
            backup_checksum: None,
            database_copy: None,
            starts,
            phase,
            is_big_picture: false,
            is_restart_pending: false,
            rollback_tries: 0,
            rejected_program: None,
        }
    }

    fn state(phase: Phase, starts: u32) -> UpdateFile {
        UpdateFile {
            last: Some(record(Path::new("/p"), phase, starts)),
            ..UpdateFile::default()
        }
    }

    #[test]
    fn a_new_version_gets_two_starts_then_gives_its_place_back() {
        let start = |starts, is_usable| {
            on_start(
                &state(Phase::Trial, starts),
                "1.1.0",
                Path::new("/p"),
                is_usable,
            )
        };
        assert_eq!(start(0, true), StartAction::CountTrial);
        assert_eq!(start(1, true), StartAction::CountTrial);
        assert_eq!(start(2, true), StartAction::RollBack);
        // Nothing to go back to: trying again is all that is left.
        assert_eq!(start(2, false), StartAction::CountTrial);
    }

    #[test]
    fn a_start_reads_the_record_right() {
        let start = |phase, version: &str, is_usable| {
            on_start(&state(phase, 0), version, Path::new("/p"), is_usable)
        };
        // Stopped before the swap.
        assert_eq!(start(Phase::Trial, "1.0.0", true), StartAction::Forget);
        assert_eq!(
            start(Phase::Confirmed, "1.1.0", true),
            StartAction::Continue
        );
        // Replaced by hand.
        assert_eq!(start(Phase::Confirmed, "1.2.0", true), StartAction::Forget);
        assert_eq!(
            start(Phase::RolledBack, "1.0.0", false),
            StartAction::Continue
        );
        // Stopped in the middle of the rollback.
        assert_eq!(
            start(Phase::RolledBack, "1.1.0", true),
            StartAction::RollBack
        );
        // The person installed the version that failed.
        assert_eq!(
            start(Phase::RolledBack, "1.1.0", false),
            StartAction::Forget
        );
        assert_eq!(
            on_start(&UpdateFile::default(), "1.0.0", Path::new("/p"), false),
            StartAction::Continue
        );
        assert_eq!(
            on_start(&state(Phase::Trial, 2), "1.1.0", Path::new("/other"), true),
            StartAction::Continue
        );
    }

    #[test]
    fn a_damaged_file_means_no_update() {
        let folder = tempfile::tempdir().unwrap();
        assert_eq!(read(folder.path()), UpdateFile::default());
        let written = UpdateFile {
            rejected: vec!["0.9.0".into()],
            ..state(Phase::Trial, 1)
        };
        write(folder.path(), &written).unwrap();
        assert_eq!(read(folder.path()), written);
        for damaged in ["", "{\"last\": {\"from\"", "[]", "null"] {
            std::fs::write(folder.path().join(STATE_FILE), damaged).unwrap();
            assert_eq!(read(folder.path()), UpdateFile::default(), "{damaged}");
        }
        // A field from a later version is not damage.
        let mut later = serde_json::to_value(&written).unwrap();
        later["last"]["from_the_future"] = true.into();
        std::fs::write(folder.path().join(STATE_FILE), later.to_string()).unwrap();
        assert_eq!(read(folder.path()), written);
    }

    #[cfg(target_os = "linux")]
    #[test]
    fn a_rollback_is_noted_before_it_happens() {
        use crate::app_image_swap::tests::fake_app_image;
        let folder = tempfile::tempdir().unwrap();
        let (old, new) = (fake_app_image(1, 5000), fake_app_image(2, 5000));
        let target = folder.path().join("Patina.AppImage");
        let backup = folder.path().join("previous");
        std::fs::write(&target, &new).unwrap();
        let mut last = record(&target, Phase::Trial, 1);
        last.backup = Some(backup.clone());
        let written = UpdateFile {
            last: Some(last),
            ..UpdateFile::default()
        };
        write(folder.path(), &written).unwrap();

        // The backup is not whole: the new version stays, on trial.
        std::fs::write(&backup, &old[..1000]).unwrap();
        assert!(roll_back(folder.path()).is_err());
        assert_eq!(std::fs::read(&target).unwrap(), new);
        assert_eq!(read(folder.path()), written);

        std::fs::write(&backup, &old).unwrap();
        roll_back(folder.path()).unwrap();
        assert_eq!(std::fs::read(&target).unwrap(), old);
        let after = read(folder.path());
        assert_eq!(after.rejected, ["1.1.0"]);
        assert_eq!(after.last.unwrap().phase, Phase::RolledBack);

        report_rollback(folder.path()).unwrap();
        assert_eq!(read(folder.path()).last, None);
        assert_eq!(read(folder.path()).rejected, ["1.1.0"]);
        assert_eq!(std::fs::read(&target).unwrap(), old);
    }

    #[test]
    fn an_update_that_did_not_start_brings_patina_back_visible() {
        let folder = tempfile::tempdir().unwrap();
        assert_eq!(take_restart(folder.path()), None);
        note_failed_restart(folder.path(), "1.1.0", true).unwrap();
        assert_eq!(take_restart(folder.path()), Some(true));
        assert_eq!(
            take_failed_restart(folder.path()).unwrap().as_deref(),
            Some("1.1.0")
        );
        assert_eq!(take_restart(folder.path()), None);
        assert_eq!(take_failed_restart(folder.path()).unwrap(), None);
    }

    #[test]
    fn only_the_latest_copy_of_the_library_is_kept() {
        let folder = tempfile::tempdir().unwrap();
        let begin = |name: &str| {
            let copy = folder.path().join(name);
            std::fs::write(&copy, "library").unwrap();
            let mut next = record(Path::new("/p"), Phase::Trial, 0);
            next.database_copy = Some(copy.clone());
            begin_update(folder.path(), next).unwrap();
            copy
        };
        let first = begin("first.db");
        assert_eq!(begin("first.db"), first);
        assert!(first.is_file());
        let second = begin("second.db");
        assert!(second.is_file());
        assert!(!first.exists());
    }

    #[test]
    fn the_version_before_goes_after_the_second_good_start() {
        let folder = tempfile::tempdir().unwrap();
        let target = folder.path().join("Patina.AppImage");
        let copy = folder.path().join("copy.db");
        std::fs::write(&copy, "library").unwrap();
        let mut last = record(&target, Phase::Trial, 1);
        last.database_copy = Some(copy.clone());
        write(
            folder.path(),
            &UpdateFile {
                last: Some(last),
                ..UpdateFile::default()
            },
        )
        .unwrap();
        trust(folder.path(), "1.1.0", &target, true).unwrap();
        assert_eq!(read(folder.path()).last.unwrap().phase, Phase::Confirmed);
        // Reported again in the same run.
        trust(folder.path(), "1.1.0", &target, false).unwrap();
        assert!(copy.is_file());

        trust(folder.path(), "1.1.0", &target, true).unwrap();
        assert_eq!(read(folder.path()).last, None);
        assert!(!copy.exists());
    }

    #[test]
    fn the_library_comes_back_only_after_a_rollback() {
        let folder = tempfile::tempdir().unwrap();
        let database = folder.path().join("patina.db");
        let copy = folder.path().join("copy.db");
        std::fs::write(&database, "new").unwrap();
        std::fs::write(folder.path().join("patina.db-wal"), "log").unwrap();
        std::fs::write(&copy, "old").unwrap();
        for (phase, is_restored) in [(Phase::Confirmed, false), (Phase::RolledBack, true)] {
            let mut last = record(Path::new("/p"), phase, 0);
            last.database_copy = Some(copy.clone());
            write(
                folder.path(),
                &UpdateFile {
                    last: Some(last),
                    ..UpdateFile::default()
                },
            )
            .unwrap();
            assert_eq!(
                restore_database(folder.path(), &database).unwrap(),
                is_restored
            );
        }
        assert_eq!(std::fs::read(&database).unwrap(), b"old");
        assert!(!folder.path().join("patina.db-wal").exists());
        // What was written since is not thrown away.
        assert_eq!(
            std::fs::read(folder.path().join("patina.db.1.1.0")).unwrap(),
            b"new"
        );
    }

    #[test]
    fn an_installer_that_fails_is_not_run_for_ever() {
        let mut tried = state(Phase::RolledBack, 2);
        let start = |state: &UpdateFile| on_start(state, "1.1.0", Path::new("/p"), true);
        assert_eq!(start(&tried), StartAction::RollBack);
        tried.last.as_mut().unwrap().rollback_tries = 1;
        assert_eq!(start(&tried), StartAction::RollBack);
        tried.last.as_mut().unwrap().rollback_tries = 2;
        assert_eq!(start(&tried), StartAction::GiveUp);
        // The version before came back after all.
        assert_eq!(
            on_start(&tried, "1.0.0", Path::new("/p"), true),
            StartAction::Continue
        );
    }

    #[test]
    fn a_failed_version_put_back_by_hand_may_start() {
        let folder = tempfile::tempdir().unwrap();
        let program = folder.path().join("patina");
        std::fs::write(&program, "fails").unwrap();
        let tried = UpdateFile {
            last: Some(record(&program, Phase::Trial, 2)),
            ..UpdateFile::default()
        };
        let (noted, _) = rejected(tried).unwrap();
        assert_eq!(
            on_start(&noted, "1.1.0", &program, true),
            StartAction::RollBack
        );
        std::fs::write(&program, "another file").unwrap();
        assert_eq!(
            on_start(&noted, "1.1.0", &program, true),
            StartAction::Forget
        );
    }

    /// Makes every later write of the state fail, as on a full disk.
    fn fill(folder: &Path) {
        std::fs::create_dir(folder.join("state.part")).unwrap();
    }

    #[test]
    fn counts_starts_on_a_full_disk() {
        let folder = tempfile::tempdir().unwrap();
        begin_update(folder.path(), record(Path::new("/p"), Phase::Trial, 0)).unwrap();
        fill(folder.path());
        for expected in 1..=2 {
            let mut state = read(folder.path());
            state.last.as_mut().unwrap().starts = read_counter(folder.path());
            count_start(folder.path(), &mut state).unwrap();
            assert_eq!(read_counter(folder.path()), expected);
        }
        // Neither place can be written: the start must not pass as counted.
        std::fs::remove_file(folder.path().join(COUNTER_FILE)).unwrap();
        assert!(count_start(folder.path(), &mut read(folder.path())).is_err());
    }

    #[test]
    fn an_update_starts_counting_again() {
        let folder = tempfile::tempdir().unwrap();
        begin_update(folder.path(), record(Path::new("/p"), Phase::Trial, 0)).unwrap();
        write_counter(folder.path(), 2).unwrap();
        begin_update(folder.path(), record(Path::new("/p"), Phase::Trial, 0)).unwrap();
        assert_eq!(read_counter(folder.path()), 0);
        // A damaged counter counts nothing.
        std::fs::write(folder.path().join(COUNTER_FILE), "x").unwrap();
        assert_eq!(read_counter(folder.path()), 0);
    }

    #[cfg(target_os = "linux")]
    #[test]
    fn a_full_disk_does_not_stop_a_rollback() {
        use crate::app_image_swap::tests::fake_app_image;
        let folder = tempfile::tempdir().unwrap();
        let target = folder.path().join("Patina.AppImage");
        let backup = folder.path().join("previous");
        std::fs::write(&target, fake_app_image(2, 5000)).unwrap();
        std::fs::write(&backup, fake_app_image(1, 5000)).unwrap();
        let mut last = record(&target, Phase::Trial, 2);
        last.backup = Some(backup);
        begin_update(folder.path(), last).unwrap();
        fill(folder.path());
        roll_back(folder.path()).unwrap();
        assert_eq!(std::fs::read(&target).unwrap(), fake_app_image(1, 5000));
    }

    #[cfg(target_os = "linux")]
    #[test]
    fn an_app_image_that_moves_stays_on_trial() {
        use crate::app_image_swap::tests::fake_app_image;
        let folder = tempfile::tempdir().unwrap();
        let downloads = folder.path().join("Downloads");
        let kept = downloads.join(".patina-update");
        std::fs::create_dir_all(&kept).unwrap();
        let (before, after) = (
            downloads.join("Patina.AppImage"),
            folder.path().join("Patina.AppImage"),
        );
        let backup = kept.join("previous.AppImage");
        std::fs::write(&backup, fake_app_image(1, 5000)).unwrap();
        std::fs::write(&after, fake_app_image(2, 5000)).unwrap();
        let mut last = record(&before, Phase::Trial, 1);
        last.backup = Some(backup.clone());
        let moved = UpdateFile {
            last: Some(last),
            ..UpdateFile::default()
        };

        let mut state = moved.clone();
        assert!(follow_move(&mut state, "1.1.0", &after));
        assert_eq!(state.last.as_ref().unwrap().target, after);
        write(folder.path(), &state).unwrap();
        // The folder beside the old place is still known, and goes at the end.
        trust(folder.path(), "1.1.0", &after, true).unwrap();
        assert!(backup.is_file());
        trust(folder.path(), "1.1.0", &after, true).unwrap();
        assert!(!kept.exists());
        assert!(downloads.is_dir() && after.is_file());

        // A second copy while the first is still there, another version, and
        // a development build are not this AppImage.
        std::fs::write(&before, "still there").unwrap();
        assert!(!follow_move(&mut moved.clone(), "1.1.0", &after));
        std::fs::remove_file(&before).unwrap();
        assert!(!follow_move(&mut moved.clone(), "1.0.0", &after));
        let build = folder.path().join("patina");
        std::fs::write(&build, "a program").unwrap();
        assert!(!follow_move(&mut moved.clone(), "1.1.0", &build));
    }

    #[cfg(target_os = "linux")]
    #[test]
    fn an_update_elsewhere_removes_what_the_last_one_kept() {
        let folder = tempfile::tempdir().unwrap();
        let kept = |name: &str| {
            let work = folder.path().join(name).join(".patina-update");
            std::fs::create_dir_all(&work).unwrap();
            work
        };
        let (first, second) = (kept("first"), kept("second"));
        let begin = |name: &str| {
            let target = folder.path().join(name).join("Patina.AppImage");
            begin_update(folder.path(), record(&target, Phase::Trial, 0)).unwrap();
        };
        begin("first");
        begin("first");
        assert!(first.is_dir());
        begin("second");
        assert!(!first.exists());
        assert!(second.is_dir());
    }

    #[cfg(target_os = "linux")]
    #[test]
    fn files_that_cannot_be_removed_do_not_keep_the_notice() {
        use std::os::unix::fs::PermissionsExt;
        let folder = tempfile::tempdir().unwrap();
        let home = folder.path().join("home");
        let work = home.join(".patina-update");
        std::fs::create_dir_all(&work).unwrap();
        std::fs::write(work.join("previous.AppImage"), "old").unwrap();
        let state_folder = folder.path().join("update");
        let last = record(&home.join("Patina.AppImage"), Phase::RolledBack, 0);
        let written = UpdateFile {
            last: Some(last),
            ..UpdateFile::default()
        };
        write(&state_folder, &written).unwrap();
        let set = |mode| {
            std::fs::set_permissions(&work, std::fs::Permissions::from_mode(mode)).unwrap();
        };
        set(0o555);
        // Root may remove anything.
        let is_root = std::fs::write(work.join("root"), "").is_ok();
        report_rollback(&state_folder).unwrap();
        assert_eq!(read(&state_folder).last, None);
        assert_eq!(work.exists(), !is_root);
        // Later, the drive can be written again.
        set(0o755);
        trust(&state_folder, "1.0.0", Path::new("/p"), false).unwrap();
        assert!(!work.exists());
        assert!(read(&state_folder).leftovers.is_empty());
    }

    #[test]
    fn a_library_copy_goes_after_the_second_good_start() {
        let folder = tempfile::tempdir().unwrap();
        let copies: Vec<PathBuf> = [38, 39]
            .into_iter()
            .map(|schema| {
                let copy = library_copy_path(folder.path(), "1.1.0", schema);
                std::fs::write(&copy, "library").unwrap();
                note_library_copy(folder.path(), copy.clone()).unwrap();
                copy
            })
            .collect();
        let program = Path::new("/p");
        trust(folder.path(), "1.1.0", program, true).unwrap();
        trust(folder.path(), "1.1.0", program, false).unwrap();
        assert!(copies.iter().all(|copy| copy.is_file()));
        trust(folder.path(), "1.1.0", program, true).unwrap();
        assert!(!copies.iter().any(|copy| copy.exists()));
        assert_eq!(read(folder.path()), UpdateFile::default());
    }

    #[test]
    fn a_library_put_back_twice_loses_neither() {
        let folder = tempfile::tempdir().unwrap();
        let database = folder.path().join("patina.db");
        let copy = folder.path().join("copy.db");
        std::fs::write(&copy, "old").unwrap();
        let mut last = record(Path::new("/p"), Phase::RolledBack, 0);
        last.database_copy = Some(copy);
        let written = UpdateFile {
            last: Some(last),
            ..UpdateFile::default()
        };
        write(folder.path(), &written).unwrap();
        for content in ["first", "second"] {
            std::fs::write(&database, content).unwrap();
            assert!(restore_database(folder.path(), &database).unwrap());
            assert_eq!(std::fs::read(&database).unwrap(), b"old");
        }
        let aside = |name: &str| std::fs::read(folder.path().join(name)).unwrap();
        assert_eq!(aside("patina.db.1.1.0"), b"first");
        assert_eq!(aside("patina.db.1.1.0.2"), b"second");
        // Cut off by an older way of doing this, or removed: it comes back.
        std::fs::remove_file(&database).unwrap();
        assert!(restore_database(folder.path(), &database).unwrap());
        assert_eq!(std::fs::read(&database).unwrap(), b"old");
    }

    const RESTORE_FOLDER: &str = "PATINA_TEST_RESTORE_FOLDER";
    const LARGE_LIBRARY: usize = 24 * 1024 * 1024;

    /// Not a test by itself: the process the next one starts and kills.
    #[test]
    fn killed_restore() {
        if let Some(folder) = std::env::var_os(RESTORE_FOLDER).map(PathBuf::from) {
            restore_database(&folder, &folder.join("patina.db")).unwrap();
        }
    }

    #[test]
    fn a_kill_never_leaves_an_empty_library() {
        for delay in (0..60).step_by(4) {
            let folder = tempfile::tempdir().unwrap();
            let database = folder.path().join("patina.db");
            let copy = folder.path().join("copy.db");
            std::fs::write(&database, "new").unwrap();
            std::fs::write(&copy, vec![b'o'; LARGE_LIBRARY]).unwrap();
            let mut last = record(Path::new("/p"), Phase::RolledBack, 0);
            last.database_copy = Some(copy);
            let written = UpdateFile {
                last: Some(last),
                ..UpdateFile::default()
            };
            write(folder.path(), &written).unwrap();
            let mut worker = std::process::Command::new(std::env::current_exe().unwrap())
                .args(["--exact", "update_guard::tests::killed_restore"])
                .env(RESTORE_FOLDER, folder.path())
                .stdout(std::process::Stdio::null())
                .stderr(std::process::Stdio::null())
                .spawn()
                .unwrap();
            std::thread::sleep(Duration::from_millis(delay));
            worker.kill().unwrap();
            worker.wait().unwrap();
            let size = std::fs::metadata(&database).unwrap().len();
            assert!(size == 3 || size == LARGE_LIBRARY as u64, "{delay}: {size}");
        }
    }
}
