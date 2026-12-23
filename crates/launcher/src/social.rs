//! The launcher's side of the Depot's social features: it reports this
//! person's presence (online, away, or the game Patina is running), turns
//! friend requests into notifications, and serves the Friends screen.

use std::sync::atomic::{AtomicI64, Ordering};
use std::time::Duration;

use patina_core::social::{PRESENCE_REPORT_SECONDS, PresenceGame, PresenceReport, PresenceState};
use tauri::{AppHandle, Emitter, Manager};

use crate::db::now_seconds;
use crate::error::CommandResult;
use crate::notifications::{self, NotificationBody};
use crate::state::AppState;

/// Tells the Friends screen and profiles to refetch.
pub const SOCIAL_CHANGED_EVENT: &str = "social-changed";
pub const FEED_CHANGED_EVENT: &str = "feed-changed";
pub const CHALLENGES_CHANGED_EVENT: &str = "challenges-changed";
pub const CHAT_CHANGED_EVENT: &str = "chat-changed";
/// No input in Patina for this long, and no game: away.
const AWAY_AFTER_SECONDS: i64 = 10 * 60;
const REPORT_INTERVAL: Duration = Duration::from_secs(PRESENCE_REPORT_SECONDS);

#[derive(Default)]
pub struct SocialControl {
    /// A game started or stopped, or the person came back.
    pub wake: tokio::sync::Notify,
    /// The profile and RetroAchievements username the Depot was last given.
    pub shared_retro_user: std::sync::Mutex<Option<(String, Option<String>)>>,
    /// Unix seconds of the last input the UI reported.
    last_activity: AtomicI64,
}

impl SocialControl {
    /// Called by the UI on input, at most once a minute.
    pub fn record_activity(&self) {
        let now = now_seconds();
        let before = self.last_activity.swap(now, Ordering::Relaxed);
        if now - before >= AWAY_AFTER_SECONDS {
            // Coming back from away changes presence now, not at the next report.
            self.wake.notify_one();
        }
    }

    fn is_away(&self, now: i64) -> bool {
        now - self.last_activity.load(Ordering::Relaxed) >= AWAY_AFTER_SECONDS
    }
}

/// The game being played: the newest running game whose tracking is on.
async fn running_game(state: &AppState) -> CommandResult<Option<PresenceGame>> {
    let newest = state
        .running
        .lock()
        .expect("running lock is never poisoned")
        .iter()
        .filter(|(_, running)| running.is_tracked)
        .max_by_key(|(_, running)| running.started_at)
        .map(|(game_id, _)| game_id.clone());
    let Some(game_id) = newest else {
        return Ok(None);
    };
    let row = sqlx::query!(
        "SELECT merge_key, title, platform FROM games WHERE id = ?",
        game_id
    )
    .fetch_optional(&state.pool)
    .await?;
    Ok(row.map(|row| PresenceGame {
        game_key: row.merge_key,
        title: row.title,
        platform: row.platform,
    }))
}

async fn current_report(state: &AppState) -> CommandResult<PresenceReport> {
    if let Some(game) = running_game(state).await? {
        return Ok(PresenceReport {
            state: PresenceState::Playing,
            game: Some(game),
        });
    }
    let presence_state = if state.social.is_away(now_seconds()) {
        PresenceState::Away
    } else {
        PresenceState::Online
    };
    Ok(PresenceReport {
        state: presence_state,
        game: None,
    })
}

/// Reports presence every minute and on each change, while a Depot is linked.
pub async fn run(app: AppHandle) {
    app.state::<AppState>().social.record_activity();
    loop {
        let state = app.state::<AppState>();
        if let Err(error) = report_once(&state).await {
            tracing::debug!(?error, "could not report presence");
        }
        if let Err(error) = crate::accounts::share_retro_user(&state).await {
            tracing::debug!(?error, "could not share the RetroAchievements username");
        }
        if let Err(error) = crate::discord::update(&state).await {
            tracing::debug!(?error, "could not update Discord presence");
        }
        tokio::select! {
            () = tokio::time::sleep(REPORT_INTERVAL) => {}
            () = state.social.wake.notified() => {}
        }
    }
}

async fn report_once(state: &AppState) -> CommandResult<()> {
    let is_linked = crate::depot::status(&state.pool, &state.profile_id())
        .await?
        .is_linked;
    if !is_linked {
        return Ok(());
    }
    let report = current_report(state).await?;
    crate::depot::client(state)
        .await?
        .report_presence(&report)
        .await
}

pub fn challenges_changed(app: &AppHandle) {
    if let Err(error) = app.emit(CHALLENGES_CHANGED_EVENT, ()) {
        tracing::warn!(%error, "could not tell the window challenges changed");
    }
}

/// The feed or reviews changed on the Depot.
pub fn feed_changed(app: &AppHandle) {
    if let Err(error) = app.emit(FEED_CHANGED_EVENT, ()) {
        tracing::warn!(%error, "could not tell the window the feed changed");
    }
}

/// A conversation changed on the Depot; a new message from someone gets one
/// notification until their conversation is read.
pub async fn handle_chat_event(
    app: &AppHandle,
    profile_id: &str,
    user_id: i64,
    is_new_message: bool,
) {
    if let Err(error) = app.emit(CHAT_CHANGED_EVENT, user_id) {
        tracing::warn!(%error, "could not tell the window a conversation changed");
    }
    if !is_new_message {
        return;
    }
    let state = app.state::<AppState>();
    match notifications::has_unread_chat_from(&state.pool, profile_id, user_id).await {
        Ok(false) => {}
        Ok(true) => return,
        Err(error) => {
            tracing::warn!(?error, "could not read chat notifications");
            return;
        }
    }
    let display_name = match crate::depot::client(&state).await {
        Ok(client) => match client.conversations().await {
            Ok(conversations) => conversations
                .into_iter()
                .find(|conversation| conversation.person.id == user_id)
                .map(|conversation| conversation.person.display_name),
            Err(error) => {
                tracing::debug!(?error, "could not read who sent a message");
                None
            }
        },
        Err(error) => {
            tracing::debug!(?error, "no Depot for a chat message");
            None
        }
    };
    let Some(display_name) = display_name else {
        return;
    };
    let body = NotificationBody::ChatMessage {
        user_id,
        display_name,
    };
    if let Err(error) =
        notifications::add(&state.pool, &state.notifications, profile_id, body).await
    {
        tracing::warn!(?error, "could not record a chat notification");
    }
}

/// A Depot event about friends or presence.
pub async fn handle_event(app: &AppHandle, profile_id: &str, from_user_id: Option<i64>) {
    if let Err(error) = app.emit(SOCIAL_CHANGED_EVENT, ()) {
        tracing::warn!(%error, "could not tell the window people changed");
    }
    let Some(user_id) = from_user_id else {
        return;
    };
    let state = app.state::<AppState>();
    // The event names nobody: the name comes from what this person may see.
    let display_name = match crate::depot::client(&state).await {
        Ok(client) => match client.people().await {
            Ok(people) => people
                .incoming
                .into_iter()
                .find(|person| person.id == user_id)
                .map(|person| person.display_name),
            Err(error) => {
                tracing::debug!(?error, "could not read who sent a friend request");
                None
            }
        },
        Err(error) => {
            tracing::debug!(?error, "no Depot for a friend request");
            None
        }
    };
    let Some(display_name) = display_name else {
        return;
    };
    let body = NotificationBody::FriendRequest {
        user_id,
        display_name,
    };
    if let Err(error) =
        notifications::add(&state.pool, &state.notifications, profile_id, body).await
    {
        tracing::warn!(?error, "could not record a friend request notification");
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn idle_launchers_are_away_and_input_brings_them_back() {
        let control = SocialControl::default();
        assert!(control.is_away(now_seconds()), "nothing reported yet");
        control.record_activity();
        assert!(!control.is_away(now_seconds()));
        assert!(control.is_away(now_seconds() + AWAY_AFTER_SECONDS));
    }
}
