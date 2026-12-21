//! Discord Rich Presence: "Playing <game>" on Discord while a game runs.
//!
//! Off until the person turns it on. It follows Pause tracking, invisible
//! mode and games hidden on the Depot. It needs Patina's public Discord
//! application id at build time; a build without one offers no switch.
//!
//! The client talks to the Discord app over a local socket or named pipe,
//! with blocking calls and no timeouts of its own, so it lives on its own
//! thread: a stuck Discord can only stop presence updates.

use std::sync::mpsc::{self, Receiver, RecvTimeoutError, Sender};
use std::time::Duration;

use discord_rich_presence::activity::{Activity, ActivityType, Timestamps};
use discord_rich_presence::{DiscordIpc, DiscordIpcClient};

use crate::error::CommandResult;
use crate::state::AppState;

/// Patina's Discord application id: public, not a secret.
pub const APPLICATION_ID: Option<&str> = option_env!("PATINA_DISCORD_APPLICATION_ID");
/// How often a closed or restarted Discord is tried again.
const RETRY_INTERVAL: Duration = Duration::from_secs(60);

pub fn is_available() -> bool {
    APPLICATION_ID.is_some_and(|id| !id.is_empty() && id.bytes().all(|byte| byte.is_ascii_digit()))
}

/// What Discord should show; `None` clears it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Playing {
    pub title: String,
    pub platform: String,
    pub started_at: i64,
}

pub struct DiscordControl {
    sender: Option<Sender<Option<Playing>>>,
    /// The game id and whether it may show, so the Depot is asked once a game.
    checked: std::sync::Mutex<Option<(String, bool)>>,
}

impl DiscordControl {
    /// Starts the Discord thread when this build has an application id.
    pub fn start() -> Self {
        let sender = match APPLICATION_ID {
            Some(id) if is_available() => {
                let (sender, receiver) = mpsc::channel();
                let id = id.to_owned();
                let spawned = std::thread::Builder::new()
                    .name("discord-presence".into())
                    .spawn(move || run(&id, &receiver));
                match spawned {
                    Ok(_) => Some(sender),
                    Err(error) => {
                        tracing::warn!(%error, "could not start Discord presence");
                        None
                    }
                }
            }
            _ => None,
        };
        Self {
            sender,
            checked: std::sync::Mutex::new(None),
        }
    }

    fn show(&self, playing: Option<Playing>) {
        if let Some(sender) = &self.sender {
            // The thread only stops with the app.
            let _ = sender.send(playing);
        }
    }
}

struct Connection {
    client: DiscordIpcClient,
    shown: Option<Playing>,
}

fn activity(playing: &Playing) -> Activity<'_> {
    Activity::new()
        .name(playing.title.as_str())
        .details(playing.title.as_str())
        .state(playing.platform.as_str())
        .activity_type(ActivityType::Playing)
        .timestamps(Timestamps::new().start(playing.started_at))
}

fn apply(application_id: &str, connection: &mut Option<Connection>, wanted: Option<&Playing>) {
    if connection
        .as_ref()
        .is_some_and(|open| open.shown.as_ref() == wanted)
    {
        return;
    }
    if connection.is_none() {
        // Nothing to clear on a Discord that is not open.
        let Some(_) = wanted else { return };
        let mut client = DiscordIpcClient::new(application_id);
        if let Err(error) = client.connect() {
            tracing::debug!(%error, "Discord is not running");
            return;
        }
        *connection = Some(Connection {
            client,
            shown: None,
        });
    }
    let Some(open) = connection.as_mut() else {
        return;
    };
    let result = match wanted {
        Some(playing) => open.client.set_activity(activity(playing)),
        None => open.client.clear_activity(),
    };
    match result {
        Ok(()) => open.shown = wanted.cloned(),
        Err(error) => {
            tracing::debug!(%error, "lost Discord; trying again later");
            if let Some(mut closed) = connection.take() {
                let _ = closed.client.close();
            }
        }
    }
}

fn run(application_id: &str, receiver: &Receiver<Option<Playing>>) {
    let mut connection: Option<Connection> = None;
    let mut wanted: Option<Playing> = None;
    loop {
        match receiver.recv_timeout(RETRY_INTERVAL) {
            Ok(next) => wanted = next,
            Err(RecvTimeoutError::Timeout) => {}
            Err(RecvTimeoutError::Disconnected) => break,
        }
        apply(application_id, &mut connection, wanted.as_ref());
    }
    if let Some(mut open) = connection {
        let _ = open.client.clear_activity();
        let _ = open.client.close();
    }
}

/// The newest tracked game, with when it started.
fn newest_game(state: &AppState) -> Option<(String, i64)> {
    state
        .running
        .lock()
        .expect("running lock is never poisoned")
        .iter()
        .filter(|(_, running)| running.is_tracked)
        .max_by_key(|(_, running)| running.started_at)
        .map(|(game_id, running)| (game_id.clone(), running.started_at))
}

/// Invisible mode, or a game hidden on the Depot, keeps it off Discord. When
/// the Depot cannot say, the game stays off: sharing is the exception.
async fn may_show(state: &AppState, merge_key: &str) -> bool {
    let is_linked = match crate::depot::status(&state.pool, &state.profile_id()).await {
        Ok(status) => status.is_linked,
        Err(error) => {
            tracing::debug!(?error, "could not read the Depot link");
            return false;
        }
    };
    if !is_linked {
        return true;
    }
    let profile = match crate::depot::client(state).await {
        Ok(client) => client.my_profile().await,
        Err(error) => Err(error),
    };
    match profile {
        Ok(profile) => {
            !profile.privacy.is_invisible
                && !profile
                    .hidden_games
                    .iter()
                    .any(|hidden| hidden == merge_key)
        }
        Err(error) => {
            tracing::debug!(?error, "could not read privacy for Discord");
            false
        }
    }
}

/// Brings Discord in line with what is running. Called with each presence report.
pub async fn update(state: &AppState) -> CommandResult<()> {
    let settings = crate::db::load_settings(&state.pool).await?;
    let newest = newest_game(state).filter(|_| settings.discord_presence);
    let Some((game_id, started_at)) = newest else {
        *state
            .discord
            .checked
            .lock()
            .expect("discord lock is never poisoned") = None;
        state.discord.show(None);
        return Ok(());
    };
    let row = sqlx::query!(
        "SELECT merge_key, title, platform FROM games WHERE id = ?",
        game_id
    )
    .fetch_optional(&state.pool)
    .await?;
    let Some(row) = row else {
        state.discord.show(None);
        return Ok(());
    };
    let known = state
        .discord
        .checked
        .lock()
        .expect("discord lock is never poisoned")
        .clone()
        .filter(|(checked_id, _)| *checked_id == game_id)
        .map(|(_, is_shown)| is_shown);
    let is_shown = match known {
        Some(is_shown) => is_shown,
        None => {
            let is_shown = may_show(state, &row.merge_key).await;
            *state
                .discord
                .checked
                .lock()
                .expect("discord lock is never poisoned") = Some((game_id, is_shown));
            is_shown
        }
    };
    if !is_shown {
        state.discord.show(None);
        return Ok(());
    }
    let platform = patina_core::platform::Platform::from_folder(&row.platform).map_or_else(
        || row.platform.clone(),
        |platform| platform.info().name.to_owned(),
    );
    state.discord.show(Some(Playing {
        title: row.title,
        platform,
        started_at,
    }));
    Ok(())
}

/// Privacy changed on the Depot: ask again for the running game.
pub fn forget_checks(state: &AppState) {
    *state
        .discord
        .checked
        .lock()
        .expect("discord lock is never poisoned") = None;
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn activity_names_the_game_and_platform() {
        let playing = Playing {
            title: "Celeste".to_owned(),
            platform: "PC".to_owned(),
            started_at: 1_700_000_000,
        };
        let json = serde_json::to_value(activity(&playing)).unwrap();
        assert_eq!(json["name"], "Celeste");
        assert_eq!(json["state"], "PC");
        assert_eq!(json["timestamps"]["start"], 1_700_000_000);
        assert_eq!(json["type"], 0);
    }
}
