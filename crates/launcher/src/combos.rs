//! Controller combos for emulated games (section 8.14): quit, save and
//! load a state, take a screenshot. Set in settings, replaced per game.
//! PCSX2 gets them as its own chord hotkeys; RetroArch gets each one as a
//! command on its standard input; Patina quits the emulator itself.

use std::collections::HashMap;
use std::sync::Mutex;

use patina_core::controller::{ComboAction, HotkeyCombos};
use serde::Serialize;
use sqlx::SqlitePool;
use tokio::io::AsyncWriteExt;
use tokio::sync::mpsc::{UnboundedSender, unbounded_channel};
use ts_rs::TS;

use crate::error::{CommandError, CommandResult, ErrorCode};

#[derive(Default)]
pub struct ComboControl {
    /// The combos in settings, for the controller thread, which cannot wait
    /// on the database.
    global: Mutex<HotkeyCombos>,
    /// Lines for each running RetroArch's standard input, by game.
    commands: Mutex<HashMap<String, UnboundedSender<&'static str>>>,
}

impl ComboControl {
    pub fn global(&self) -> HotkeyCombos {
        self.global
            .lock()
            .expect("combos lock is never poisoned")
            .clone()
    }

    pub fn set_global(&self, combos: &HotkeyCombos) {
        combos.clone_into(&mut self.global.lock().expect("combos lock is never poisoned"));
    }

    /// Feeds `stdin` from a channel until the game stops.
    pub fn attach(&self, game_id: &str, mut stdin: tokio::process::ChildStdin) {
        let (sender, mut receiver) = unbounded_channel::<&'static str>();
        self.commands
            .lock()
            .expect("combos lock is never poisoned")
            .insert(game_id.to_owned(), sender);
        tauri::async_runtime::spawn(async move {
            while let Some(line) = receiver.recv().await {
                let written = async {
                    stdin.write_all(line.as_bytes()).await?;
                    stdin.flush().await
                };
                if let Err(error) = written.await {
                    tracing::info!(%error, "the emulator stopped reading commands");
                    break;
                }
            }
        });
    }

    pub fn detach(&self, game_id: &str) {
        self.commands
            .lock()
            .expect("combos lock is never poisoned")
            .remove(game_id);
    }

    /// The game's emulator reads commands from Patina.
    pub fn takes_commands(&self, game_id: &str) -> bool {
        self.commands
            .lock()
            .expect("combos lock is never poisoned")
            .contains_key(game_id)
    }

    /// Sends the combo's command to the game's emulator. False when the
    /// emulator takes no commands or has stopped reading them.
    pub fn send(&self, game_id: &str, action: ComboAction) -> bool {
        let Some(line) = patina_emulators::retroarch::stdin_command(action) else {
            return false;
        };
        let commands = self.commands.lock().expect("combos lock is never poisoned");
        // A closed channel means the game is stopping.
        commands
            .get(game_id)
            .is_some_and(|sender| sender.send(line).is_ok())
    }
}

#[derive(Debug, Clone, Serialize, TS)]
#[ts(export)]
pub struct GameCombos {
    pub global: HotkeyCombos,
    /// `None` uses the global combos.
    pub game: Option<HotkeyCombos>,
}

pub fn check(combos: &HotkeyCombos) -> CommandResult<()> {
    match combos.problem() {
        Some(problem) => Err(CommandError::new(ErrorCode::InvalidInput, problem)),
        None => Ok(()),
    }
}

async fn game_override(pool: &SqlitePool, game_id: &str) -> CommandResult<Option<HotkeyCombos>> {
    let text = sqlx::query_scalar!(
        "SELECT combos FROM game_controller_combos WHERE game_id = ?",
        game_id
    )
    .fetch_optional(pool)
    .await?;
    Ok(text.and_then(|text| serde_json::from_str(&text).ok()))
}

/// The game's combos, or the global ones.
pub async fn for_game(pool: &SqlitePool, game_id: &str) -> CommandResult<HotkeyCombos> {
    match game_override(pool, game_id).await? {
        Some(combos) => Ok(combos),
        None => Ok(crate::db::load_settings(pool).await?.controller_combos),
    }
}

pub async fn game_combos(pool: &SqlitePool, game_id: &str) -> CommandResult<GameCombos> {
    Ok(GameCombos {
        global: crate::db::load_settings(pool).await?.controller_combos,
        game: game_override(pool, game_id).await?,
    })
}

pub async fn save_game_combos(
    pool: &SqlitePool,
    game_id: &str,
    combos: Option<&HotkeyCombos>,
) -> CommandResult<()> {
    let Some(combos) = combos else {
        sqlx::query!(
            "DELETE FROM game_controller_combos WHERE game_id = ?",
            game_id
        )
        .execute(pool)
        .await?;
        return Ok(());
    };
    check(combos)?;
    let text = serde_json::to_string(combos).expect("combos serialize");
    sqlx::query!(
        "INSERT INTO game_controller_combos (game_id, combos) VALUES (?, ?)
         ON CONFLICT (game_id) DO UPDATE SET combos = excluded.combos",
        game_id,
        text
    )
    .execute(pool)
    .await?;
    Ok(())
}
