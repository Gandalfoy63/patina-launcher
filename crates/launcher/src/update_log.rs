//! The log of Patina's own updates. Patina started from a menu writes nowhere
//! else, so without it a failed update leaves no trace.

use std::fs::{File, OpenOptions};
use std::io;
use std::path::{Path, PathBuf};
use std::sync::Mutex;

use tracing_subscriber::Layer;
use tracing_subscriber::filter::filter_fn;
use tracing_subscriber::layer::SubscriberExt;
use tracing_subscriber::registry::LookupSpan;

const LOG_FILE: &str = "update.log";
/// What the new version prints on its first start, kept apart: the window's
/// libraries can print a lot.
#[cfg(target_os = "linux")]
const START_FILE: &str = "start.log";
const MAX_LOG_BYTES: u64 = 256 * 1024;
/// How much of a failed start's output goes into the log.
#[cfg(target_os = "linux")]
const TAIL_BYTES: usize = 4 * 1024;

/// The modules that take part in an update.
const TARGETS: [&str; 6] = [
    "patina_launcher::app_image_swap",
    "patina_launcher::relaunch",
    "patina_launcher::self_update",
    "patina_launcher::update_guard",
    "patina_launcher::update_supervisor",
    "patina_launcher::web_recovery",
];

pub fn path(folder: &Path) -> PathBuf {
    folder.join(LOG_FILE)
}

fn open(folder: &Path) -> io::Result<File> {
    std::fs::create_dir_all(folder)?;
    let path = path(folder);
    if std::fs::metadata(&path).is_ok_and(|log| log.len() > MAX_LOG_BYTES) {
        std::fs::rename(&path, path.with_extension("log.old"))?;
    }
    OpenOptions::new().create(true).append(true).open(path)
}

/// Writes what the update modules report into the log. None when the log
/// cannot be opened: an update does not depend on it.
pub fn layer<S>(folder: &Path) -> Option<impl Layer<S> + Send + Sync + 'static>
where
    S: tracing::Subscriber + for<'span> LookupSpan<'span>,
{
    let file = match open(folder) {
        Ok(file) => file,
        Err(error) => {
            eprintln!("could not open the update log: {error}");
            return None;
        }
    };
    let layer = tracing_subscriber::fmt::layer()
        .with_ansi(false)
        .with_writer(Mutex::new(file))
        .with_filter(filter_fn(|metadata| {
            *metadata.level() <= tracing::Level::INFO && TARGETS.contains(&metadata.target())
        }));
    Some(layer)
}

/// Runs `work` with the log open, before the rest of Patina logs.
pub fn during<T>(folder: &Path, work: impl FnOnce() -> T) -> T {
    let subscriber = tracing_subscriber::registry().with(layer(folder));
    tracing::subscriber::with_default(subscriber, work)
}

/// An empty file for what a new version prints while it starts.
#[cfg(target_os = "linux")]
pub fn start_output(folder: &Path) -> io::Result<File> {
    let path = folder.join(START_FILE);
    File::create(&path)?;
    OpenOptions::new().append(true).open(path)
}

/// Empties the start output once it is large. The program that writes to it
/// goes on at its new end.
#[cfg(target_os = "linux")]
pub fn trim_start_output(folder: &Path) -> io::Result<()> {
    let file = OpenOptions::new()
        .write(true)
        .open(folder.join(START_FILE))?;
    if file.metadata()?.len() > MAX_LOG_BYTES {
        file.set_len(0)?;
    }
    Ok(())
}

/// Frees what the logs take, on a full disk. Best effort.
pub fn shrink(folder: &Path) {
    let old = path(folder).with_extension("log.old");
    if let Err(error) = crate::update_guard::remove_if_there(&old) {
        tracing::debug!(%error, "could not remove the old update log");
    }
    #[cfg(target_os = "linux")]
    if let Ok(file) = OpenOptions::new().write(true).open(folder.join(START_FILE))
        && let Err(error) = file.set_len(0)
    {
        tracing::debug!(%error, "could not empty the start output");
    }
}

/// The last lines a failed start printed.
#[cfg(target_os = "linux")]
pub fn start_output_tail(folder: &Path) -> io::Result<String> {
    let bytes = std::fs::read(folder.join(START_FILE))?;
    let tail = &bytes[bytes.len().saturating_sub(TAIL_BYTES)..];
    Ok(String::from_utf8_lossy(tail).trim().to_owned())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn keeps_what_updates_report_and_starts_over_when_large() {
        let folder = tempfile::tempdir().unwrap();
        during(folder.path(), || {
            tracing::info!(target: "patina_launcher::self_update", "downloaded");
            tracing::info!(target: "patina_launcher::launch", "a game started");
        });
        let log = std::fs::read_to_string(path(folder.path())).unwrap();
        assert!(log.contains("downloaded"));
        assert!(!log.contains("a game started"));

        std::fs::write(path(folder.path()), vec![b'x'; 300 * 1024]).unwrap();
        during(folder.path(), || {
            tracing::warn!(target: "patina_launcher::relaunch", "again");
        });
        assert!(std::fs::metadata(path(folder.path())).unwrap().len() < 1024);
    }
}
