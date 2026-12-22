//! Programs a person runs before a game starts and after it stops, such as
//! a script that switches the display or starts a voice app (section 8.14).
//!
//! Local only: they are chosen on this computer, kept in their own table,
//! and never exported, backed up, shared or taken from the Depot. Each runs
//! directly, with no shell, under a time limit. A script before launch that
//! fails stops the launch; one after stops only logs.

use std::path::Path;
use std::process::Stdio;
use std::time::Duration;

use serde::{Deserialize, Serialize};
use sqlx::SqlitePool;
use ts_rs::TS;

use crate::error::{CommandError, CommandResult, ErrorCode};

/// Longest a script may run before Patina stops it.
const SCRIPT_TIMEOUT: Duration = Duration::from_secs(120);
const MAX_ARGUMENTS: usize = 64;
const MAX_ARGUMENT_CHARS: usize = 4096;

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[ts(export)]
pub struct LaunchScript {
    /// An absolute path to the program.
    pub program: String,
    pub arguments: Vec<String>,
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(default)]
#[ts(export)]
pub struct LaunchScripts {
    pub before: Option<LaunchScript>,
    pub after: Option<LaunchScript>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Phase {
    Before,
    After,
}

impl Phase {
    fn as_str(self) -> &'static str {
        match self {
            Self::Before => "before",
            Self::After => "after",
        }
    }
}

/// Why a script is refused, or `None` when it may be saved.
pub fn problem(script: &LaunchScript) -> Option<&'static str> {
    let program = Path::new(&script.program);
    if !program.is_absolute() {
        return Some("the program needs a full path");
    }
    if !program.is_file() {
        return Some("the program was not found");
    }
    if script.arguments.len() > MAX_ARGUMENTS {
        return Some("the script has too many arguments");
    }
    let is_argument_bad = |argument: &String| {
        argument.contains('\0') || argument.chars().count() > MAX_ARGUMENT_CHARS
    };
    if script.arguments.iter().any(is_argument_bad) {
        return Some("an argument is too long or holds a null character");
    }
    None
}

pub async fn load(pool: &SqlitePool, game_id: &str) -> CommandResult<LaunchScripts> {
    let rows = sqlx::query!(
        "SELECT phase, program, arguments FROM launch_scripts WHERE game_id = ?",
        game_id
    )
    .fetch_all(pool)
    .await?;
    let mut scripts = LaunchScripts::default();
    for row in rows {
        let script = LaunchScript {
            program: row.program,
            arguments: serde_json::from_str(&row.arguments).unwrap_or_default(),
        };
        match row.phase.as_str() {
            "before" => scripts.before = Some(script),
            "after" => scripts.after = Some(script),
            _ => {}
        }
    }
    Ok(scripts)
}

pub async fn save(pool: &SqlitePool, game_id: &str, scripts: &LaunchScripts) -> CommandResult<()> {
    for script in [&scripts.before, &scripts.after].into_iter().flatten() {
        if let Some(problem) = problem(script) {
            return Err(CommandError::new(ErrorCode::InvalidInput, problem));
        }
    }
    let mut transaction = pool.begin().await?;
    sqlx::query!("DELETE FROM launch_scripts WHERE game_id = ?", game_id)
        .execute(&mut *transaction)
        .await?;
    for (phase, script) in [
        (Phase::Before, &scripts.before),
        (Phase::After, &scripts.after),
    ] {
        let Some(script) = script else { continue };
        let phase = phase.as_str();
        let arguments = serde_json::to_string(&script.arguments).expect("strings serialize");
        sqlx::query!(
            "INSERT INTO launch_scripts (game_id, phase, program, arguments) VALUES (?, ?, ?, ?)",
            game_id,
            phase,
            script.program,
            arguments
        )
        .execute(&mut *transaction)
        .await?;
    }
    transaction.commit().await?;
    Ok(())
}

/// Runs `script` and waits for it, stopping it past the time limit.
async fn run(script: &LaunchScript, phase: Phase, game_id: &str, title: &str) -> CommandResult<()> {
    let program = Path::new(&script.program);
    let mut command = tokio::process::Command::new(program);
    command
        .args(&script.arguments)
        .env("PATINA_GAME_ID", game_id)
        .env("PATINA_GAME_TITLE", title)
        .env("PATINA_SCRIPT_PHASE", phase.as_str())
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .kill_on_drop(true);
    if let Some(folder) = program.parent() {
        command.current_dir(folder);
    }
    let mut child = command.spawn().map_err(|error| {
        CommandError::new(
            ErrorCode::LaunchFailed,
            format!(
                "the script {} launch could not start: {error}",
                phase.as_str()
            ),
        )
    })?;
    let status = match tokio::time::timeout(SCRIPT_TIMEOUT, child.wait()).await {
        Ok(status) => status?,
        Err(_) => {
            if let Err(error) = child.kill().await {
                tracing::warn!(%error, "could not stop a launch script past its time limit");
            }
            return Err(CommandError::new(
                ErrorCode::LaunchFailed,
                format!(
                    "the script {} launch ran past {} seconds and was stopped",
                    phase.as_str(),
                    SCRIPT_TIMEOUT.as_secs()
                ),
            ));
        }
    };
    if status.success() {
        return Ok(());
    }
    let code = status
        .code()
        .map_or_else(|| "a signal".to_owned(), |code| format!("code {code}"));
    Err(CommandError::new(
        ErrorCode::LaunchFailed,
        format!("the script {} launch exited with {code}", phase.as_str()),
    ))
}

async fn title_of(pool: &SqlitePool, game_id: &str) -> CommandResult<String> {
    Ok(
        sqlx::query_scalar!("SELECT title FROM games WHERE id = ?", game_id)
            .fetch_optional(pool)
            .await?
            .unwrap_or_default(),
    )
}

/// Runs the game's script before launch, if it has one. An error stops the launch.
pub async fn before_launch(pool: &SqlitePool, game_id: &str) -> CommandResult<()> {
    let Some(script) = load(pool, game_id).await?.before else {
        return Ok(());
    };
    let title = title_of(pool, game_id).await?;
    run(&script, Phase::Before, game_id, &title).await
}

/// Runs the game's script after it stops, if it has one, and logs a failure.
pub async fn after_session(pool: &SqlitePool, game_id: &str) {
    let result = async {
        let Some(script) = load(pool, game_id).await?.after else {
            return Ok(());
        };
        let title = title_of(pool, game_id).await?;
        run(&script, Phase::After, game_id, &title).await
    }
    .await;
    if let Err(error) = result {
        tracing::warn!(%error, "the script after a game stopped failed");
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn script(program: &str, arguments: &[&str]) -> LaunchScript {
        LaunchScript {
            program: program.to_owned(),
            arguments: arguments
                .iter()
                .map(|&argument| argument.to_owned())
                .collect(),
        }
    }

    #[test]
    fn programs_need_a_full_existing_path() {
        let folder = tempfile::tempdir().unwrap();
        let program = folder.path().join("prepare");
        std::fs::write(&program, "").unwrap();
        let program = program.to_string_lossy().into_owned();
        assert_eq!(problem(&script(&program, &["--fast"])), None);
        assert!(problem(&script("prepare", &[])).is_some());
        let missing = folder.path().join("missing").to_string_lossy().into_owned();
        assert!(problem(&script(&missing, &[])).is_some());
        assert!(problem(&script(&program, &["a\0b"])).is_some());
        let many = vec!["x"; MAX_ARGUMENTS + 1];
        assert!(problem(&script(&program, &many)).is_some());
    }

    #[cfg(unix)]
    #[tokio::test]
    async fn a_failing_script_reports_its_code() {
        let ok = script("/bin/sh", &["-c", "test \"$PATINA_GAME_ID\" = game"]);
        assert!(run(&ok, Phase::Before, "game", "Game").await.is_ok());
        let failing = script("/bin/sh", &["-c", "exit 3"]);
        let error = run(&failing, Phase::Before, "game", "Game")
            .await
            .unwrap_err();
        assert!(error.detail.contains("code 3"), "{}", error.detail);
    }
}
