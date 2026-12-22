//! Display and system per game (section 8.16): the display mode, HDR,
//! performance power profile and power limit a game asks for, applied
//! before it starts and put back when it ends. The quick menu's frame rate
//! cap, MangoHud look and emulator resolution scale are kept here too, for
//! the game's next launch (`performance.rs` and `emulator_data.rs` apply
//! them). The restore record is kept on disk, so a crash
//! or a forced quit is undone at the next start.
//!
//! One game at a time: while a record exists, other games launch with the
//! display as it is.

use std::path::PathBuf;

use patina_system::{DisplayMode, Request, Restore};
use serde::{Deserialize, Serialize};
use ts_rs::TS;

use crate::error::{CommandError, CommandResult, ErrorCode};
use crate::state::AppState;

const RESTORE_FILE: &str = "system-restore.json";
const MAX_DIMENSION: u32 = 16_384;
const MAX_REFRESH_HZ: u32 = 1_000;
const MAX_POWER_LIMIT_WATTS: u32 = 1_000;
pub const MIN_FPS_LIMIT: u32 = 10;
pub const MAX_FPS_LIMIT: u32 = 1_000;
pub const MAX_RESOLUTION_SCALE: u32 = 8;

/// MangoHud's look during play: its own presets, or hidden.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "snake_case")]
#[ts(export)]
pub enum HudPreset {
    Hidden,
    FpsOnly,
    Compact,
    Detailed,
    Full,
}

impl HudPreset {
    const ALL: [Self; 5] = [
        Self::Hidden,
        Self::FpsOnly,
        Self::Compact,
        Self::Detailed,
        Self::Full,
    ];

    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Hidden => "hidden",
            Self::FpsOnly => "fps_only",
            Self::Compact => "compact",
            Self::Detailed => "detailed",
            Self::Full => "full",
        }
    }

    fn parse(text: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|preset| preset.as_str() == text)
    }

    /// MangoHud's `preset=` number (src/overlay_params.cpp, v0.8.4), or
    /// `None` for hidden, which is `no_display` instead.
    pub const fn mangohud_preset(self) -> Option<u8> {
        match self {
            Self::Hidden => None,
            Self::FpsOnly => Some(1),
            Self::Compact => Some(2),
            Self::Detailed => Some(3),
            Self::Full => Some(4),
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, TS)]
#[ts(export)]
pub struct GameDisplayMode {
    pub width: u32,
    pub height: u32,
    pub refresh_hz: u32,
}

impl From<DisplayMode> for GameDisplayMode {
    fn from(mode: DisplayMode) -> Self {
        Self {
            width: mode.width,
            height: mode.height,
            refresh_hz: mode.refresh_hz,
        }
    }
}

impl From<GameDisplayMode> for DisplayMode {
    fn from(mode: GameDisplayMode) -> Self {
        Self {
            width: mode.width,
            height: mode.height,
            refresh_hz: mode.refresh_hz,
        }
    }
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize, TS)]
#[ts(export)]
pub struct GameSystemSettings {
    pub mode: Option<GameDisplayMode>,
    pub hdr: Option<bool>,
    pub performance_power: bool,
    pub power_limit_watts: Option<u32>,
    pub fps_limit: Option<u32>,
    pub hud_preset: Option<HudPreset>,
    pub resolution_scale: Option<u32>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, TS)]
#[ts(export)]
pub struct PowerLimitRange {
    pub min_watts: u32,
    pub max_watts: u32,
    pub current_watts: u32,
}

#[derive(Debug, Clone, Default, Serialize, TS)]
#[ts(export)]
pub struct SystemCapabilities {
    pub modes: Vec<GameDisplayMode>,
    pub current_mode: Option<GameDisplayMode>,
    pub can_set_hdr: bool,
    pub can_set_power: bool,
    /// amdgpu's power cap, when this user may set it.
    pub power_limit: Option<PowerLimitRange>,
}

/// What was changed for which game, on disk until it is put back.
#[derive(Debug, Serialize, Deserialize)]
struct RestoreRecord {
    game_id: String,
    restore: Restore,
}

fn restore_path(state: &AppState) -> PathBuf {
    state.paths.data_dir.join(RESTORE_FILE)
}

pub async fn capabilities() -> CommandResult<SystemCapabilities> {
    let found = tokio::task::spawn_blocking(patina_system::capabilities).await?;
    Ok(SystemCapabilities {
        modes: found.modes.into_iter().map(GameDisplayMode::from).collect(),
        current_mode: found.current_mode.map(GameDisplayMode::from),
        can_set_hdr: found.can_set_hdr,
        can_set_power: found.can_set_power,
        power_limit: found.power_limit.map(|limit| PowerLimitRange {
            min_watts: limit.min_watts,
            max_watts: limit.max_watts,
            current_watts: limit.current_watts,
        }),
    })
}

pub async fn for_game(state: &AppState, game_id: &str) -> CommandResult<GameSystemSettings> {
    let row = sqlx::query!(
        r#"SELECT width AS "width: u32", height AS "height: u32", refresh_hz AS "refresh_hz: u32",
                  hdr AS "hdr: bool", performance_power AS "performance_power: bool",
                  power_limit_watts AS "power_limit_watts: u32", fps_limit AS "fps_limit: u32",
                  hud_preset, resolution_scale AS "resolution_scale: u32"
           FROM game_system_settings WHERE game_id = ?"#,
        game_id
    )
    .fetch_optional(&state.pool)
    .await?;
    Ok(row
        .map(|row| GameSystemSettings {
            mode: match (row.width, row.height, row.refresh_hz) {
                (Some(width), Some(height), Some(refresh_hz)) => Some(GameDisplayMode {
                    width,
                    height,
                    refresh_hz,
                }),
                _ => None,
            },
            hdr: row.hdr,
            performance_power: row.performance_power,
            power_limit_watts: row.power_limit_watts,
            fps_limit: row.fps_limit,
            hud_preset: row.hud_preset.as_deref().and_then(HudPreset::parse),
            resolution_scale: row.resolution_scale,
        })
        .unwrap_or_default())
}

pub async fn set_for_game(
    state: &AppState,
    game_id: &str,
    settings: &GameSystemSettings,
) -> CommandResult<()> {
    if let Some(mode) = settings.mode {
        let is_valid = (1..=MAX_DIMENSION).contains(&mode.width)
            && (1..=MAX_DIMENSION).contains(&mode.height)
            && (1..=MAX_REFRESH_HZ).contains(&mode.refresh_hz);
        if !is_valid {
            return Err(CommandError::new(
                ErrorCode::InvalidInput,
                "that display mode is out of range",
            ));
        }
    }
    let is_valid = settings
        .power_limit_watts
        .is_none_or(|watts| (1..=MAX_POWER_LIMIT_WATTS).contains(&watts))
        && settings
            .fps_limit
            .is_none_or(|fps| (MIN_FPS_LIMIT..=MAX_FPS_LIMIT).contains(&fps))
        && settings
            .resolution_scale
            .is_none_or(|scale| (1..=MAX_RESOLUTION_SCALE).contains(&scale));
    if !is_valid {
        return Err(CommandError::new(
            ErrorCode::InvalidInput,
            "a power limit, frame rate cap or resolution scale is out of range",
        ));
    }
    let hud_preset = settings.hud_preset.map(HudPreset::as_str);
    let (width, height, refresh_hz) = match settings.mode {
        Some(mode) => (Some(mode.width), Some(mode.height), Some(mode.refresh_hz)),
        None => (None, None, None),
    };
    sqlx::query!(
        "INSERT INTO game_system_settings (game_id, width, height, refresh_hz, hdr, performance_power,
             power_limit_watts, fps_limit, hud_preset, resolution_scale)
         VALUES (?, ?, ?, ?, ?, ?, ?, ?, ?, ?)
         ON CONFLICT (game_id) DO UPDATE SET width = excluded.width, height = excluded.height,
             refresh_hz = excluded.refresh_hz, hdr = excluded.hdr,
             performance_power = excluded.performance_power,
             power_limit_watts = excluded.power_limit_watts, fps_limit = excluded.fps_limit,
             hud_preset = excluded.hud_preset, resolution_scale = excluded.resolution_scale",
        game_id,
        width,
        height,
        refresh_hz,
        settings.hdr,
        settings.performance_power,
        settings.power_limit_watts,
        settings.fps_limit,
        hud_preset,
        settings.resolution_scale
    )
    .execute(&state.pool)
    .await?;
    Ok(())
}

/// Applies the game's settings. Failures are logged: the game still starts.
pub async fn before_launch(state: &AppState, game_id: &str) {
    if let Err(error) = try_before_launch(state, game_id).await {
        tracing::warn!(
            ?error,
            "could not apply the game's display and power settings"
        );
    }
}

async fn try_before_launch(state: &AppState, game_id: &str) -> CommandResult<()> {
    let settings = for_game(state, game_id).await?;
    let request = Request {
        mode: settings.mode.map(DisplayMode::from),
        hdr: settings.hdr,
        performance_power: settings.performance_power,
        power_limit_watts: settings.power_limit_watts,
    };
    let path = restore_path(state);
    if request.is_empty() || tokio::fs::try_exists(&path).await? {
        return Ok(());
    }
    let (restore, failures) =
        tokio::task::spawn_blocking(move || patina_system::apply(&request)).await?;
    for failure in failures {
        tracing::warn!(%failure, "a display or power setting did not apply");
    }
    if restore.is_empty() {
        return Ok(());
    }
    let record = RestoreRecord {
        game_id: game_id.to_owned(),
        restore,
    };
    let text = serde_json::to_string(&record).expect("records serialize");
    tokio::fs::write(&path, text).await?;
    Ok(())
}

async fn read_record(state: &AppState) -> CommandResult<Option<RestoreRecord>> {
    match tokio::fs::read_to_string(restore_path(state)).await {
        Ok(text) => Ok(serde_json::from_str(&text).ok()),
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => Ok(None),
        Err(error) => Err(error.into()),
    }
}

async fn write_record(state: &AppState, record: &RestoreRecord) -> CommandResult<()> {
    let path = restore_path(state);
    if record.restore.is_empty() {
        match tokio::fs::remove_file(&path).await {
            Ok(()) => return Ok(()),
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => return Ok(()),
            Err(error) => return Err(error.into()),
        }
    }
    let text = serde_json::to_string(record).expect("records serialize");
    tokio::fs::write(path, text).await?;
    Ok(())
}

/// Patina switched to the performance profile for this game, and will switch back.
pub async fn is_power_boosted(state: &AppState, game_id: &str) -> CommandResult<bool> {
    Ok(read_record(state)
        .await?
        .is_some_and(|record| record.game_id == game_id && record.restore.power.is_some()))
}

/// The quick menu's power switch: performance on for the rest of the
/// session, or back to the profile from before.
pub async fn set_power_boost(state: &AppState, game_id: &str, is_on: bool) -> CommandResult<()> {
    let mut record = match read_record(state).await? {
        Some(record) if record.game_id != game_id => {
            return Err(CommandError::new(
                ErrorCode::InvalidInput,
                "another game holds the display and power settings",
            ));
        }
        Some(record) => record,
        None => RestoreRecord {
            game_id: game_id.to_owned(),
            restore: Restore::default(),
        },
    };
    if is_on == record.restore.power.is_some() {
        return Ok(());
    }
    if is_on {
        let request = Request {
            performance_power: true,
            ..Request::default()
        };
        let (applied, mut failures) =
            tokio::task::spawn_blocking(move || patina_system::apply(&request)).await?;
        if let Some(failure) = failures.pop() {
            return Err(CommandError::new(ErrorCode::Internal, failure.to_string()));
        }
        record.restore.power = applied.power;
    } else {
        let only_power = Restore {
            power: record.restore.power.take(),
            ..Restore::default()
        };
        let mut failures =
            tokio::task::spawn_blocking(move || patina_system::restore(&only_power)).await?;
        if let Some(failure) = failures.pop() {
            return Err(CommandError::new(ErrorCode::Internal, failure.to_string()));
        }
    }
    write_record(state, &record).await
}

/// The quick menu's power limit: this many watts for the rest of the
/// session, or back to the limit from before. Kept for the next launch.
pub async fn set_power_limit(
    state: &AppState,
    game_id: &str,
    watts: Option<u32>,
) -> CommandResult<()> {
    let mut record = match read_record(state).await? {
        Some(record) if record.game_id != game_id => {
            return Err(CommandError::new(
                ErrorCode::InvalidInput,
                "another game holds the display and power settings",
            ));
        }
        Some(record) => record,
        None => RestoreRecord {
            game_id: game_id.to_owned(),
            restore: Restore::default(),
        },
    };
    let mut settings = for_game(state, game_id).await?;
    settings.power_limit_watts = watts;
    set_for_game(state, game_id, &settings).await?;
    match watts {
        Some(watts) => {
            let request = Request {
                power_limit_watts: Some(watts),
                ..Request::default()
            };
            let (applied, mut failures) =
                tokio::task::spawn_blocking(move || patina_system::apply(&request)).await?;
            if let Some(failure) = failures.pop() {
                return Err(CommandError::new(ErrorCode::Internal, failure.to_string()));
            }
            // The first change of the session holds the limit to go back to.
            if record.restore.power_limit.is_none() {
                record.restore.power_limit = applied.power_limit;
            }
        }
        None => {
            let only_limit = Restore {
                power_limit: record.restore.power_limit.take(),
                ..Restore::default()
            };
            let mut failures =
                tokio::task::spawn_blocking(move || patina_system::restore(&only_limit)).await?;
            if let Some(failure) = failures.pop() {
                return Err(CommandError::new(ErrorCode::Internal, failure.to_string()));
            }
        }
    }
    write_record(state, &record).await
}

/// Puts back what this game's launch changed.
pub async fn after_session(state: &AppState, game_id: &str) {
    if let Err(error) = put_back(state, Some(game_id)).await {
        tracing::warn!(?error, "could not restore the display and power settings");
    }
}

/// At startup no game runs: undo whatever a crash left behind.
pub async fn recover(state: &AppState) {
    if let Err(error) = put_back(state, None).await {
        tracing::warn!(?error, "could not restore the display and power settings");
    }
}

async fn put_back(state: &AppState, game_id: Option<&str>) -> CommandResult<()> {
    let path = restore_path(state);
    let text = match tokio::fs::read_to_string(&path).await {
        Ok(text) => text,
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => return Ok(()),
        Err(error) => return Err(error.into()),
    };
    let Ok(record) = serde_json::from_str::<RestoreRecord>(&text) else {
        tracing::warn!("removing an unreadable display restore record");
        tokio::fs::remove_file(&path).await?;
        return Ok(());
    };
    if game_id.is_some_and(|game_id| game_id != record.game_id) {
        return Ok(());
    }
    let failures =
        tokio::task::spawn_blocking(move || patina_system::restore(&record.restore)).await?;
    for failure in failures {
        tracing::warn!(%failure, "a display or power setting was not restored");
    }
    tokio::fs::remove_file(&path).await?;
    Ok(())
}
