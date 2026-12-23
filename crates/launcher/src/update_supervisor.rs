//! Watches over the first run of a new version. The old Patina becomes this:
//! it starts the new AppImage, waits for it to end, and brings the old one
//! back when the new one fails while on trial.
//!
//! It waits to the end, trial over or not: a login session, and a service
//! that starts Patina at login, end with the program they started.

use std::os::unix::process::ExitStatusExt;
use std::path::{Path, PathBuf};
use std::process::{Command, ExitStatus};
use std::time::Duration;

use tokio::signal::unix::{Signal, SignalKind, signal};

use crate::big_picture::BIG_PICTURE_FLAG;
use crate::relaunch::{Keep, SUPERVISE_FLAG};
use crate::update_guard::{self, Phase};

/// How often the new version's output is kept short.
const OUTPUT_CHECK: Duration = Duration::from_secs(60);
/// Shells report a program ended by signal n as 128 + n.
const SIGNAL_EXIT_BASE: i32 = 128;
const START_FAILED: i32 = 127;
/// A logout ends the programs of a session in any order: the request to stop
/// can reach this supervisor just after the new version is gone.
const LATE_REQUEST: Duration = Duration::from_millis(1500);

/// The exit code when this process was started to supervise an update.
/// Call first in `main`.
pub fn run_if_asked() -> Option<anyhow::Result<i32>> {
    let mut arguments = std::env::args_os().skip(1);
    if arguments.next()? != SUPERVISE_FLAG {
        return None;
    }
    let (folder, target) = (arguments.next()?, arguments.next()?);
    let is_big_picture = arguments.any(|argument| argument == *BIG_PICTURE_FLAG);
    Some(run(
        &PathBuf::from(folder),
        &PathBuf::from(target),
        is_big_picture,
    ))
}

fn run(folder: &Path, target: &Path, is_big_picture: bool) -> anyhow::Result<i32> {
    use tracing_subscriber::layer::SubscriberExt;
    use tracing_subscriber::util::SubscriberInitExt;
    tracing_subscriber::registry()
        .with(crate::update_log::layer(folder))
        .init();
    // The new version must not keep this one's files in use.
    if let Err(error) = crate::relaunch::close_files_on_exec(Keep::None) {
        tracing::warn!(%error, "could not list the open files");
    }
    let runtime = tokio::runtime::Builder::new_current_thread()
        .enable_all()
        .build()?;
    runtime.block_on(watch(
        folder,
        target,
        |file| crate::relaunch::app_image_command(file, is_big_picture),
        is_display_there,
    ))
}

/// How a program ended.
struct Ending {
    /// None when it did not start at all.
    status: Option<ExitStatus>,
    /// Someone asked this supervisor to stop: a logout, not a crash.
    was_asked: bool,
}

impl Ending {
    fn is_failure(&self) -> bool {
        !self.was_asked && !self.was_stopped() && self.status.is_none_or(|status| !status.success())
    }

    /// The program itself was asked to stop. A start script in between turns
    /// that signal into an exit code.
    fn was_stopped(&self) -> bool {
        use rustix::process::Signal;
        const REQUESTS: [Signal; 3] = [Signal::TERM, Signal::INT, Signal::HUP];
        self.status.is_some_and(|status| {
            REQUESTS.iter().map(|signal| signal.as_raw()).any(|signal| {
                status.signal() == Some(signal) || status.code() == Some(SIGNAL_EXIT_BASE + signal)
            })
        })
    }

    fn code(&self) -> i32 {
        let Some(status) = self.status else {
            return START_FAILED;
        };
        status
            .code()
            .or_else(|| status.signal().map(|signal| SIGNAL_EXIT_BASE + signal))
            .unwrap_or(START_FAILED)
    }
}

/// Starts `target`, and the version before it when `target` fails on trial.
async fn watch(
    folder: &Path,
    target: &Path,
    command: impl Fn(&Path) -> Command,
    is_display_there: impl Fn() -> bool,
) -> anyhow::Result<i32> {
    let mut signals = Signals::listen()?;
    let tried = update_guard::read(folder).last.map(|last| last.to);
    tracing::info!(version = tried.as_deref(), "starting the new version");
    let mut ending = run_to_end(folder, command(target), &mut signals).await;
    if should_go_back(folder, tried.as_deref(), &ending) {
        ending.was_asked = tokio::time::timeout(LATE_REQUEST, signals.next())
            .await
            .is_ok();
    }
    if !should_go_back(folder, tried.as_deref(), &ending) {
        return Ok(ending.code());
    }
    if !is_display_there() {
        // The session is over and took the window with it. This start stays
        // counted, so a version that is really broken still goes back.
        tracing::warn!(
            code = ending.code(),
            "the display is gone, so the new version is not to blame yet"
        );
        return Ok(ending.code());
    }
    let printed = crate::update_log::start_output_tail(folder).unwrap_or_default();
    tracing::error!(
        code = ending.code(),
        printed,
        "the new version did not start"
    );
    let previous = match update_guard::roll_back(folder) {
        Ok(record) => record.target,
        Err(error) => {
            tracing::error!(%error, "could not put the version before back");
            // Its copy still runs where it is, which beats no Patina at all.
            let backup = update_guard::read(folder)
                .last
                .and_then(|last| last.backup)
                .filter(|backup| crate::app_image_swap::check_file(backup).is_ok());
            match backup {
                Some(backup) => backup,
                None => return Ok(ending.code()),
            }
        }
    };
    let ending = run_to_end(folder, command(&previous), &mut signals).await;
    if ending.is_failure() {
        tracing::error!(code = ending.code(), "the version before ended early too");
    }
    Ok(ending.code())
}

/// Whether the desktop still answers: a window program ends with an error when
/// it goes away. True when nothing says where the desktop is.
fn is_display_there() -> bool {
    let wayland = std::env::var_os("WAYLAND_DISPLAY")
        .filter(|name| !name.is_empty())
        .and_then(|name| {
            let name = PathBuf::from(name);
            if name.is_absolute() {
                return Some(name);
            }
            Some(PathBuf::from(std::env::var_os("XDG_RUNTIME_DIR")?).join(name))
        });
    let x11 = std::env::var("DISPLAY")
        .ok()
        .and_then(|name| x11_socket(&name));
    let sockets: Vec<PathBuf> = [wayland, x11].into_iter().flatten().collect();
    sockets.is_empty() || sockets.iter().any(|socket| answers(socket))
}

/// The socket of a display on this PC, such as `:0` or `:1.0`.
fn x11_socket(display: &str) -> Option<PathBuf> {
    let number = display.strip_prefix(':')?.split('.').next()?;
    let is_number = !number.is_empty() && number.bytes().all(|byte| byte.is_ascii_digit());
    is_number.then(|| PathBuf::from(format!("/tmp/.X11-unix/X{number}")))
}

/// X servers may listen on the same name without a file.
fn answers(socket: &Path) -> bool {
    use std::os::linux::net::SocketAddrExt;
    use std::os::unix::net::{SocketAddr, UnixStream};
    if UnixStream::connect(socket).is_ok() {
        return true;
    }
    SocketAddr::from_abstract_name(socket.as_os_str().as_encoded_bytes())
        .is_ok_and(|address| UnixStream::connect_addr(&address).is_ok())
}

/// Only a failure of the version this supervisor started, still on trial.
fn should_go_back(folder: &Path, tried: Option<&str>, ending: &Ending) -> bool {
    ending.is_failure()
        && update_guard::read(folder)
            .last
            .is_some_and(|last| last.phase == Phase::Trial && Some(last.to.as_str()) == tried)
}

/// The ways a session or a person asks a program to end.
struct Signals {
    terminate: Signal,
    interrupt: Signal,
    hang_up: Signal,
}

impl Signals {
    fn listen() -> std::io::Result<Self> {
        Ok(Self {
            terminate: signal(SignalKind::terminate())?,
            interrupt: signal(SignalKind::interrupt())?,
            hang_up: signal(SignalKind::hangup())?,
        })
    }

    async fn next(&mut self) -> rustix::process::Signal {
        tokio::select! {
            _ = self.terminate.recv() => rustix::process::Signal::TERM,
            _ = self.interrupt.recv() => rustix::process::Signal::INT,
            _ = self.hang_up.recv() => rustix::process::Signal::HUP,
        }
    }
}

async fn run_to_end(folder: &Path, mut command: Command, signals: &mut Signals) -> Ending {
    match crate::update_log::start_output(folder) {
        Ok(file) => {
            command.stderr(file);
        }
        Err(error) => tracing::warn!(%error, "could not keep what the program prints"),
    }
    let mut ending = Ending {
        status: None,
        was_asked: false,
    };
    let mut child = match tokio::process::Command::from(command).spawn() {
        Ok(child) => child,
        Err(error) => {
            tracing::error!(%error, "the program could not be started");
            return ending;
        }
    };
    let mut output_check = tokio::time::interval(OUTPUT_CHECK);
    loop {
        tokio::select! {
            status = child.wait() => {
                match status {
                    Ok(status) => ending.status = Some(status),
                    Err(error) => tracing::error!(%error, "could not wait for the program"),
                }
                return ending;
            }
            asked = signals.next() => {
                ending.was_asked = true;
                pass_on(&child, asked);
            }
            _ = output_check.tick() => {
                if let Err(error) = crate::update_log::trim_start_output(folder) {
                    tracing::debug!(%error, "could not shorten the output");
                }
            }
        }
    }
}

fn pass_on(child: &tokio::process::Child, asked: rustix::process::Signal) {
    let Some(process) = child
        .id()
        .and_then(|id| i32::try_from(id).ok())
        .and_then(rustix::process::Pid::from_raw)
    else {
        return;
    };
    if let Err(error) = rustix::process::kill_process(process, asked) {
        tracing::warn!(%error, "could not pass on a request to stop");
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::app_image_swap::tests::fake_app_image;
    use crate::update_guard::UpdateFile;
    use crate::update_guard::tests::record;

    const OLD: u8 = 1;
    const NEW: u8 = 2;
    const CONTENT_BYTES: usize = 5000;
    /// One test signals this whole process, which every supervisor in it hears.
    static ONE_AT_A_TIME: tokio::sync::Mutex<()> = tokio::sync::Mutex::const_new(());

    /// An update that was just swapped in. `new` is the shell script that
    /// stands in for the new version; the old one always works.
    struct Update {
        folder: tempfile::TempDir,
        target: PathBuf,
        backup: PathBuf,
        new: &'static str,
    }

    impl Update {
        fn swapped_in(phase: Phase, new: &'static str) -> Self {
            let folder = tempfile::tempdir().unwrap();
            let target = folder.path().join("Patina.AppImage");
            let backup = folder.path().join("previous.AppImage");
            std::fs::write(&target, fake_app_image(NEW, CONTENT_BYTES)).unwrap();
            std::fs::write(&backup, fake_app_image(OLD, CONTENT_BYTES)).unwrap();
            let mut last = record(&target, phase, 1);
            last.backup = Some(backup.clone());
            let state = UpdateFile {
                last: Some(last),
                ..UpdateFile::default()
            };
            update_guard::write(folder.path(), &state).unwrap();
            Self {
                folder,
                target,
                backup,
                new,
            }
        }

        /// Runs the script of whichever version is at the path right now.
        async fn watch(&self) -> i32 {
            self.watch_on(true).await
        }

        async fn watch_on(&self, is_display_there: bool) -> i32 {
            let ran = self.folder.path().join("ran");
            watch(
                self.folder.path(),
                &self.target,
                |file| {
                    let version = *std::fs::read(file).unwrap().last().unwrap();
                    let script = if version == OLD { "exit 0" } else { self.new };
                    let mut command = Command::new("sh");
                    command
                        .arg("-c")
                        .arg(format!("echo {version} >> \"$RAN\"; {script}"))
                        .env("RAN", &ran);
                    command
                },
                || is_display_there,
            )
            .await
            .unwrap()
        }

        fn ran(&self) -> String {
            std::fs::read_to_string(self.folder.path().join("ran"))
                .unwrap()
                .replace('\n', " ")
        }

        fn installed(&self) -> u8 {
            *std::fs::read(&self.target).unwrap().last().unwrap()
        }

        fn phase(&self) -> Phase {
            update_guard::read(self.folder.path()).last.unwrap().phase
        }
    }

    #[tokio::test]
    async fn a_version_that_fails_gives_its_place_back() {
        let _alone = ONE_AT_A_TIME.lock().await;
        for crash in ["exit 1", "kill -SEGV $$", "kill -KILL $$", "exec /absent"] {
            let update = Update::swapped_in(Phase::Trial, crash);
            assert_eq!(update.watch().await, 0, "{crash}");
            assert_eq!(update.ran(), "2 1 ", "{crash}");
            assert_eq!(update.installed(), OLD);
            assert_eq!(update.phase(), Phase::RolledBack);
            let state = update_guard::read(update.folder.path());
            assert_eq!(state.rejected, ["1.1.0"]);
        }
    }

    #[tokio::test]
    async fn a_version_that_closes_normally_stays() {
        let _alone = ONE_AT_A_TIME.lock().await;
        let update = Update::swapped_in(Phase::Trial, "exit 0");
        assert_eq!(update.watch().await, 0);
        assert_eq!(update.ran(), "2 ");
        assert_eq!(update.installed(), NEW);
        assert_eq!(update.phase(), Phase::Trial);
    }

    #[tokio::test]
    async fn a_crash_after_the_trial_is_only_a_crash() {
        let _alone = ONE_AT_A_TIME.lock().await;
        let update = Update::swapped_in(Phase::Confirmed, "exit 3");
        assert_eq!(update.watch().await, 3);
        assert_eq!(update.ran(), "2 ");
        assert_eq!(update.installed(), NEW);
    }

    #[tokio::test]
    async fn a_file_that_cannot_run_gives_its_place_back() {
        let _alone = ONE_AT_A_TIME.lock().await;
        let update = Update::swapped_in(Phase::Trial, "");
        let code = watch(
            update.folder.path(),
            &update.target,
            |file| {
                let is_old = *std::fs::read(file).unwrap().last().unwrap() == OLD;
                Command::new(if is_old { "true" } else { "/absent" })
            },
            || true,
        )
        .await
        .unwrap();
        assert_eq!(code, 0);
        assert_eq!(update.installed(), OLD);
    }

    #[tokio::test]
    async fn a_damaged_copy_never_replaces_the_new_version() {
        let _alone = ONE_AT_A_TIME.lock().await;
        let update = Update::swapped_in(Phase::Trial, "exit 5");
        std::fs::write(&update.backup, "half").unwrap();
        assert_eq!(update.watch().await, 5);
        assert_eq!(update.installed(), NEW);
        assert_eq!(update.phase(), Phase::Trial);
    }

    #[tokio::test]
    async fn a_program_that_was_stopped_did_not_crash() {
        let _alone = ONE_AT_A_TIME.lock().await;
        for stop in ["kill -TERM $$", "kill -HUP $$", "exit 143", "exit 130"] {
            let update = Update::swapped_in(Phase::Trial, stop);
            assert_ne!(update.watch().await, 0, "{stop}");
            assert_eq!(update.ran(), "2 ", "{stop}");
            assert_eq!(update.installed(), NEW, "{stop}");
            assert_eq!(update.phase(), Phase::Trial, "{stop}");
        }
    }

    #[tokio::test]
    async fn a_window_that_ends_with_its_desktop_did_not_crash() {
        let _alone = ONE_AT_A_TIME.lock().await;
        let update = Update::swapped_in(Phase::Trial, "exit 1");
        assert_eq!(update.watch_on(false).await, 1);
        assert_eq!(update.ran(), "2 ");
        assert_eq!(update.installed(), NEW);
        let state = update_guard::read(update.folder.path());
        assert!(state.rejected.is_empty());
        assert_eq!(state.last.unwrap().phase, Phase::Trial);
    }

    #[tokio::test]
    async fn a_request_that_comes_late_still_counts() {
        let _alone = ONE_AT_A_TIME.lock().await;
        let update = Update::swapped_in(Phase::Trial, "exit 1");
        let started = update.folder.path().join("ran");
        let log_out = tokio::spawn(async move {
            while !started.exists() {
                tokio::time::sleep(Duration::from_millis(20)).await;
            }
            tokio::time::sleep(Duration::from_millis(300)).await;
            rustix::process::kill_process(rustix::process::getpid(), rustix::process::Signal::TERM)
                .unwrap();
        });
        assert_eq!(update.watch().await, 1);
        log_out.await.unwrap();
        assert_eq!(update.ran(), "2 ");
        assert_eq!(update.installed(), NEW);
        assert_eq!(update.phase(), Phase::Trial);
    }

    #[tokio::test]
    async fn a_full_disk_does_not_stop_the_way_back() {
        let _alone = ONE_AT_A_TIME.lock().await;
        let update = Update::swapped_in(Phase::Trial, "exit 1");
        // Nothing can be written there any more, as when the disk is full.
        std::fs::create_dir(update.folder.path().join("state.part")).unwrap();
        assert_eq!(update.watch().await, 0);
        assert_eq!(update.ran(), "2 1 ");
        assert_eq!(update.installed(), OLD);
    }

    #[test]
    fn finds_the_socket_of_a_display() {
        assert_eq!(x11_socket(":0"), Some("/tmp/.X11-unix/X0".into()));
        assert_eq!(x11_socket(":12.0"), Some("/tmp/.X11-unix/X12".into()));
        // On another PC, over the network.
        assert_eq!(x11_socket("pc:0"), None);
        assert_eq!(x11_socket(":../x"), None);

        let folder = tempfile::tempdir().unwrap();
        let socket = folder.path().join("wayland-1");
        assert!(!answers(&socket));
        let desktop = std::os::unix::net::UnixListener::bind(&socket).unwrap();
        assert!(answers(&socket));
        // The file stays behind when a desktop is killed.
        drop(desktop);
        assert!(!answers(&socket));
    }

    #[tokio::test]
    async fn a_logout_is_no_crash() {
        let _alone = ONE_AT_A_TIME.lock().await;
        let update = Update::swapped_in(Phase::Trial, "exec sleep 20");
        let started = update.folder.path().join("ran");
        let log_out = tokio::spawn(async move {
            while !started.exists() {
                tokio::time::sleep(Duration::from_millis(20)).await;
            }
            // `watch` listens before it starts anything, so this process lives.
            rustix::process::kill_process(rustix::process::getpid(), rustix::process::Signal::TERM)
                .unwrap();
        });
        let code = update.watch().await;
        log_out.await.unwrap();
        assert_ne!(code, 0);
        assert_eq!(update.ran(), "2 ");
        assert_eq!(update.installed(), NEW);
        assert_eq!(update.phase(), Phase::Trial);
    }
}
