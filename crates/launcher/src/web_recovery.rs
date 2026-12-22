//! Brings the window back after its web process crashed. WebKitGTK leaves a
//! blank window behind, and since only one Patina runs at a time, opening it
//! again would only show that blank window.

use std::cell::RefCell;
use std::collections::VecDeque;
use std::time::{Duration, Instant};

use tauri::{AppHandle, Manager};
use webkit2gtk::{WebProcessTerminationReason, WebViewExt};

/// More crashes than this within [`WINDOW`] would only repeat: the window
/// is then left alone.
const MAX_RELOADS: usize = 3;
const WINDOW: Duration = Duration::from_secs(60);

#[derive(Default)]
struct Reloads(VecDeque<Instant>);

impl Reloads {
    /// Whether to reload after a crash at `now`, which it counts.
    fn allows(&mut self, now: Instant) -> bool {
        self.0
            .retain(|reload| now.saturating_duration_since(*reload) < WINDOW);
        if self.0.len() >= MAX_RELOADS {
            return false;
        }
        self.0.push_back(now);
        true
    }
}

pub fn install(app: &AppHandle) {
    let Some(window) = app.get_webview_window("main") else {
        return;
    };
    let installed = window.with_webview(|webview| {
        let reloads = RefCell::new(Reloads::default());
        webview
            .inner()
            .connect_web_process_terminated(move |view, reason| {
                if reason == WebProcessTerminationReason::TerminatedByApi {
                    return;
                }
                let is_reloading = reloads.borrow_mut().allows(Instant::now());
                tracing::error!(?reason, is_reloading, "the window's web process stopped");
                if is_reloading {
                    view.reload();
                }
            });
    });
    if let Err(error) = installed {
        tracing::warn!(%error, "could not watch the window's web process");
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reloads_a_few_times_then_stops_until_the_crashes_are_old() {
        let mut reloads = Reloads::default();
        let start = Instant::now();
        for second in 0..3 {
            assert!(reloads.allows(start + Duration::from_secs(second)));
        }
        assert!(!reloads.allows(start + Duration::from_secs(4)));
        assert!(reloads.allows(start + WINDOW + Duration::from_secs(1)));
    }
}
