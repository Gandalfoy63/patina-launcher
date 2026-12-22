//! Save states sent to and from friends through the Depot (section 8.16).
//! A state is sent with the game, the CRC-32 of the ROM it was made with
//! and the emulator version; a received one says where those differ here,
//! and goes into a free slot, never over one of the user's own states.

use std::path::PathBuf;

use patina_core::save_states::{SaveStateUpload, SharedSaveState};
use patina_emulators::launch::Installation;
use patina_emulators::save_states::{self, LocalState};
use serde::Serialize;
use tauri::{AppHandle, Emitter, Manager};
use ts_rs::TS;

use crate::error::{CommandError, CommandResult, ErrorCode};
use crate::notifications::{self, NotificationBody};
use crate::state::AppState;

pub const CHANGED_EVENT: &str = "save-states-changed";
/// Received states larger than this are refused; PS2 states are tens of MB.
const MAX_STATE_BYTES: u64 = 1024 * 1024 * 1024;

#[derive(Debug, Clone, Serialize, TS)]
#[ts(export)]
pub struct LocalSaveState {
    pub file_name: String,
    #[ts(type = "number")]
    pub size_bytes: i64,
    #[ts(type = "number | null")]
    pub modified_at: Option<i64>,
}

#[derive(Debug, Clone, Serialize, TS)]
#[ts(export)]
pub struct ReceivedSaveState {
    pub shared: SharedSaveState,
    /// The state was made in another emulator than this game uses here.
    pub is_other_emulator: bool,
    pub is_other_version: bool,
    /// The state was made with a different game file.
    pub is_other_rom: bool,
}

#[derive(Debug, Clone, Serialize, TS)]
#[ts(export)]
pub struct GameSaveStates {
    /// RetroArch or PCSX2 installed by Patina runs the game.
    pub is_supported: bool,
    pub local: Vec<LocalSaveState>,
    /// Received from friends for this game.
    pub received: Vec<ReceivedSaveState>,
    /// Sent by this person for this game.
    pub sent: Vec<SharedSaveState>,
}

/// What a game's states need: its emulator, version, data folder and ROM.
struct Context {
    emulator_id: &'static str,
    version: String,
    data_dir: PathBuf,
    rom: PathBuf,
    serial: Option<String>,
    game_key: String,
    title: String,
}

async fn context(state: &AppState, game_id: &str) -> CommandResult<Option<Context>> {
    let options = crate::library::load_launch_options(&state.pool, game_id).await?;
    let Ok(source) = crate::launch::pick_source(state, game_id, &options).await else {
        return Ok(None);
    };
    if source.launch_kind.as_deref() != Some("rom") {
        return Ok(None);
    }
    let Some(rom) = source.launch_target.map(PathBuf::from) else {
        return Ok(None);
    };
    let Ok((emulator, installation)) = crate::launch::game_emulator(state, game_id, &options).await
    else {
        return Ok(None);
    };
    let Installation::Managed { root, data_dir, .. } = installation else {
        return Ok(None);
    };
    let is_retroarch =
        emulator.data_layout == patina_emulators::registry::DataLayout::RetroArchConfig;
    if !is_retroarch && emulator.id != "pcsx2" {
        return Ok(None);
    }
    let Some(record) = patina_emulators::install::read_record(&root) else {
        return Ok(None);
    };
    let game = sqlx::query!(
        r#"SELECT merge_key, title,
                  (SELECT serial FROM game_sources WHERE game_id = games.id AND serial IS NOT NULL LIMIT 1) AS serial
           FROM games WHERE id = ?"#,
        game_id
    )
    .fetch_one(&state.pool)
    .await?;
    // A patched game's states belong to the patched copy.
    let rom = crate::rom_patches::launch_path(state, game_id, &rom).await?;
    Ok(Some(Context {
        emulator_id: emulator.id,
        version: record.version,
        data_dir,
        rom,
        serial: game.serial,
        game_key: game.merge_key,
        title: game.title,
    }))
}

fn local_states(context: &Context) -> Vec<LocalState> {
    match (context.emulator_id, &context.serial) {
        ("pcsx2", Some(serial)) => save_states::pcsx2_states(&context.data_dir, serial),
        ("pcsx2", None) => Vec::new(),
        _ => save_states::retroarch_states(&context.data_dir, &context.rom),
    }
}

fn describe(local: LocalState) -> LocalSaveState {
    let metadata = std::fs::metadata(&local.path).ok();
    LocalSaveState {
        file_name: local.file_name,
        size_bytes: metadata
            .as_ref()
            .and_then(|metadata| i64::try_from(metadata.len()).ok())
            .unwrap_or(0),
        modified_at: metadata
            .and_then(|metadata| metadata.modified().ok())
            .and_then(|time| time.duration_since(std::time::UNIX_EPOCH).ok())
            .and_then(|elapsed| i64::try_from(elapsed.as_secs()).ok()),
    }
}

async fn rom_crc32(rom: PathBuf) -> CommandResult<String> {
    let crc =
        tokio::task::spawn_blocking(move || patina_emulators::rom_patch::crc32_of(&rom)).await??;
    Ok(format!("{crc:08x}"))
}

pub async fn for_game(state: &AppState, game_id: &str) -> CommandResult<GameSaveStates> {
    let Some(context) = context(state, game_id).await? else {
        return Ok(GameSaveStates {
            is_supported: false,
            local: Vec::new(),
            received: Vec::new(),
            sent: Vec::new(),
        });
    };
    let found = {
        let context_states = local_states(&context);
        tokio::task::spawn_blocking(move || {
            context_states.into_iter().map(describe).collect::<Vec<_>>()
        })
        .await?
    };
    let shared = match crate::depot::client(state).await {
        Ok(client) => client.save_states().await?,
        Err(error) if error.code == ErrorCode::NotLinked => Vec::new(),
        Err(error) => return Err(error),
    };
    let (sent, received): (Vec<_>, Vec<_>) = shared
        .into_iter()
        .filter(|shared| shared.game_key == context.game_key)
        .partition(|shared| shared.is_sent_by_me);
    let crc = if received.is_empty() {
        String::new()
    } else {
        rom_crc32(context.rom.clone()).await?
    };
    let received = received
        .into_iter()
        .map(|shared| ReceivedSaveState {
            is_other_emulator: shared.emulator_id != context.emulator_id,
            is_other_version: shared.emulator_version != context.version,
            is_other_rom: shared.rom_crc32 != crc,
            shared,
        })
        .collect();
    Ok(GameSaveStates {
        is_supported: true,
        local: found,
        received,
        sent,
    })
}

/// Sends one of the user's own states, named by its file name.
pub async fn send(
    state: &AppState,
    game_id: &str,
    file_name: &str,
    recipient_id: i64,
    note: &str,
) -> CommandResult<SharedSaveState> {
    let context = context(state, game_id)
        .await?
        .ok_or_else(|| CommandError::new(ErrorCode::InvalidInput, "no save states here"))?;
    let local = local_states(&context)
        .into_iter()
        .find(|local| local.file_name == file_name)
        .ok_or_else(|| CommandError::not_found("save state"))?;
    let details = SaveStateUpload {
        recipient_id,
        game_key: context.game_key.clone(),
        title: context.title.clone(),
        rom_crc32: rom_crc32(context.rom.clone()).await?,
        emulator_id: context.emulator_id.to_owned(),
        emulator_version: context.version.clone(),
        note: note.trim().to_owned(),
    };
    if let Some(problem) = details.problem() {
        return Err(CommandError::new(ErrorCode::InvalidInput, problem));
    }
    let path = local.path.clone();
    let checksum =
        tokio::task::spawn_blocking(move || crate::downloads::blake3_file(&path)).await??;
    crate::depot::client(state)
        .await?
        .send_save_state(&local.path, &details, &checksum)
        .await
}

/// Downloads a received state into a free slot of the game's emulator.
pub async fn install(state: &AppState, game_id: &str, state_id: i64) -> CommandResult<String> {
    let context = context(state, game_id)
        .await?
        .ok_or_else(|| CommandError::new(ErrorCode::InvalidInput, "no save states here"))?;
    let client = crate::depot::client(state).await?;
    let shared = client
        .save_states()
        .await?
        .into_iter()
        .find(|shared| shared.id == state_id && !shared.is_sent_by_me)
        .ok_or_else(|| CommandError::not_found("save state"))?;
    if shared.emulator_id != context.emulator_id {
        return Err(CommandError::new(
            ErrorCode::InvalidInput,
            "the state was made in another emulator",
        ));
    }
    let slot = {
        let (data_dir, rom, serial) = (
            context.data_dir.clone(),
            context.rom.clone(),
            context.serial.clone(),
        );
        let emulator_id = context.emulator_id;
        tokio::task::spawn_blocking(move || match (emulator_id, serial) {
            ("pcsx2", Some(serial)) => save_states::pcsx2_free_slot(&data_dir, &serial),
            ("pcsx2", None) => Err(patina_emulators::EmulatorError::WrongFile(
                "disc serial for this game",
            )),
            _ => save_states::retroarch_free_slot(&data_dir, &rom),
        })
        .await??
    };
    let folder = slot
        .parent()
        .ok_or_else(|| CommandError::new(ErrorCode::Internal, "the slot has no folder"))?;
    tokio::fs::create_dir_all(folder).await?;
    let partial = slot.with_extension("partial-file");
    let downloaded = client
        .download_save_state(state_id, &partial, MAX_STATE_BYTES)
        .await;
    if let Err(error) = downloaded {
        let _ = tokio::fs::remove_file(&partial).await;
        return Err(error);
    }
    let check = partial.clone();
    let checksum =
        tokio::task::spawn_blocking(move || crate::downloads::blake3_file(&check)).await??;
    if checksum != shared.blake3 {
        let _ = tokio::fs::remove_file(&partial).await;
        return Err(CommandError::new(
            ErrorCode::ChecksumMismatch,
            "the save state is damaged",
        ));
    }
    tokio::fs::rename(&partial, &slot).await?;
    Ok(slot
        .file_name()
        .and_then(|name| name.to_str())
        .unwrap_or_default()
        .to_owned())
}

pub async fn delete(state: &AppState, state_id: i64) -> CommandResult<()> {
    crate::depot::client(state)
        .await?
        .delete_save_state(state_id)
        .await
}

/// A friend sent a state, or one was removed: refresh, and notify a new one.
pub async fn handle_event(app: &AppHandle, profile_id: &str, is_new: bool) {
    if let Err(error) = app.emit(CHANGED_EVENT, ()) {
        tracing::warn!(%error, "could not tell the window save states changed");
    }
    if !is_new {
        return;
    }
    let state = app.state::<AppState>();
    let newest = match crate::depot::client(&state).await {
        Ok(client) => match client.save_states().await {
            Ok(states) => states.into_iter().find(|shared| !shared.is_sent_by_me),
            Err(error) => {
                tracing::debug!(?error, "could not read received save states");
                None
            }
        },
        Err(error) => {
            tracing::debug!(?error, "no Depot for a save state event");
            None
        }
    };
    let Some(newest) = newest else {
        return;
    };
    let game_id = sqlx::query_scalar!("SELECT id FROM games WHERE merge_key = ?", newest.game_key)
        .fetch_optional(&state.pool)
        .await
        .ok()
        .flatten();
    let body = NotificationBody::SaveStateReceived {
        state_id: newest.id,
        display_name: newest.sender.display_name,
        title: newest.title,
        game_id,
    };
    if let Err(error) =
        notifications::add(&state.pool, &state.notifications, profile_id, body).await
    {
        tracing::warn!(?error, "could not record a save state notification");
    }
}
