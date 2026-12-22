//! Installs that run in the background (emulators, Proton, streaming
//! tools) and show in the downloads bar at the bottom of the window,
//! beside Depot downloads, which report through `downloads`.

use std::sync::Mutex;

use serde::Serialize;
use tauri::{AppHandle, Emitter};
use ts_rs::TS;

pub const BACKGROUND_TASK_EVENT: &str = "background-task";

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, TS)]
#[serde(rename_all = "snake_case")]
#[ts(export)]
pub enum TaskKind {
    Emulator,
    Runner,
    Streaming,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, TS)]
#[serde(rename_all = "snake_case")]
#[ts(export)]
pub enum TaskPhase {
    Downloading,
    Installing,
    Completed,
    Failed,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, TS)]
#[ts(export)]
pub struct BackgroundTask {
    /// Stable for one install: `emulator:pcsx2`, `runner:proton-ge`.
    pub id: String,
    pub kind: TaskKind,
    pub name: String,
    pub phase: TaskPhase,
    #[ts(type = "number")]
    pub received: u64,
    #[ts(type = "number | null")]
    pub total: Option<u64>,
}

/// Sends a task's state as it moves from download to install to its end.
pub struct TaskReporter {
    app: AppHandle,
    task: Mutex<BackgroundTask>,
}

impl TaskReporter {
    pub fn start(app: &AppHandle, kind: TaskKind, key: &str, name: &str) -> Self {
        let reporter = Self {
            app: app.clone(),
            task: Mutex::new(new_task(kind, key, name)),
        };
        reporter.send(|_| {});
        reporter
    }

    pub fn downloading(&self, received: u64, total: Option<u64>) {
        self.send(|task| {
            task.phase = TaskPhase::Downloading;
            task.received = received;
            task.total = total;
        });
    }

    pub fn installing(&self) {
        self.send(|task| task.phase = TaskPhase::Installing);
    }

    /// Ends the task with the install's outcome and hands the outcome back.
    pub fn finish<T, E>(&self, result: Result<T, E>) -> Result<T, E> {
        let phase = if result.is_ok() {
            TaskPhase::Completed
        } else {
            TaskPhase::Failed
        };
        self.send(|task| task.phase = phase);
        result
    }

    fn send(&self, change: impl FnOnce(&mut BackgroundTask)) {
        let snapshot = {
            let mut task = self
                .task
                .lock()
                .unwrap_or_else(|poisoned| poisoned.into_inner());
            change(&mut task);
            task.clone()
        };
        if let Err(error) = self.app.emit(BACKGROUND_TASK_EVENT, snapshot) {
            tracing::debug!(%error, "could not send background task progress");
        }
    }
}

fn new_task(kind: TaskKind, key: &str, name: &str) -> BackgroundTask {
    let prefix = match kind {
        TaskKind::Emulator => "emulator",
        TaskKind::Runner => "runner",
        TaskKind::Streaming => "streaming",
    };
    BackgroundTask {
        id: format!("{prefix}:{key}"),
        kind,
        name: name.to_owned(),
        phase: TaskPhase::Downloading,
        received: 0,
        total: None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn task_ids_are_stable_per_kind_and_key() {
        let task = new_task(TaskKind::Emulator, "pcsx2", "PCSX2");
        assert_eq!(task.id, "emulator:pcsx2");
        assert_eq!(task.phase, TaskPhase::Downloading);
        assert_eq!(
            new_task(TaskKind::Runner, "proton-ge", "GE-Proton").id,
            "runner:proton-ge"
        );
    }
}
