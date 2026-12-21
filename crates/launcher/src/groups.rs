//! Groups on the linked Depot: live events and their notifications. The
//! group calls themselves are in `depot.rs` and `commands.rs`.

use tauri::{AppHandle, Emitter, Manager};

use crate::notifications::{self, NotificationBody};
use crate::state::AppState;

pub const GROUPS_CHANGED_EVENT: &str = "groups-changed";

/// A group changed on the Depot; a new message gets one notification until
/// the group is read.
pub async fn handle_event(app: &AppHandle, profile_id: &str, group_id: i64, is_new_message: bool) {
    if let Err(error) = app.emit(GROUPS_CHANGED_EVENT, group_id) {
        tracing::warn!(%error, "could not tell the window a group changed");
    }
    if is_new_message {
        notify(app, profile_id, group_id, "group_message").await;
    }
}

pub async fn handle_invite(app: &AppHandle, profile_id: &str, group_id: i64) {
    if let Err(error) = app.emit(GROUPS_CHANGED_EVENT, group_id) {
        tracing::warn!(%error, "could not tell the window a group changed");
    }
    notify(app, profile_id, group_id, "group_invite").await;
}

async fn notify(app: &AppHandle, profile_id: &str, group_id: i64, kind: &str) {
    let state = app.state::<AppState>();
    match notifications::has_unread_group(&state.pool, profile_id, kind, group_id).await {
        Ok(false) => {}
        Ok(true) => return,
        Err(error) => {
            tracing::warn!(?error, "could not read group notifications");
            return;
        }
    }
    // The event carries only the id: the name comes from what this person may see.
    let name = match crate::depot::client(&state).await {
        Ok(client) => match client.groups().await {
            Ok(groups) => groups
                .into_iter()
                .find(|group| group.id == group_id)
                .map(|group| group.name),
            Err(error) => {
                tracing::debug!(?error, "could not read the group's name");
                None
            }
        },
        Err(error) => {
            tracing::debug!(?error, "no Depot for a group event");
            None
        }
    };
    let Some(name) = name else {
        return;
    };
    let body = if kind == "group_invite" {
        NotificationBody::GroupInvite { group_id, name }
    } else {
        NotificationBody::GroupMessage { group_id, name }
    };
    if let Err(error) =
        notifications::add(&state.pool, &state.notifications, profile_id, body).await
    {
        tracing::warn!(?error, "could not record a group notification");
    }
}
