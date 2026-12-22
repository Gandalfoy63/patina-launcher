//! The notification center: what the Depot told this profile, newest first.
//! Each entry is stored as data; the UI words it in the chosen language.

use patina_core::api::AlertKind;
use patina_core::requests::RequestStatus;
use serde::{Deserialize, Serialize};
use sqlx::SqlitePool;
use tokio::sync::broadcast;
use ts_rs::TS;

use crate::db::now_seconds;
use crate::error::{CommandError, CommandResult, ErrorCode};
use crate::i18n::translate_with;
use crate::settings::Settings;

/// Older entries go once a profile holds this many.
const MAX_KEPT: i64 = 200;
const CHANNEL_CAPACITY: usize = 32;
/// The Tauri event that carries each new notification to the UI.
pub const NOTIFICATION_EVENT: &str = "notification-added";

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(tag = "kind", rename_all = "snake_case")]
#[ts(export)]
pub enum NotificationBody {
    RequestChanged {
        #[ts(type = "number")]
        request_id: i64,
        title: String,
        status: RequestStatus,
    },
    /// A newer Patina on the chosen channel.
    AppUpdate {
        version: String,
    },
    UpdateAvailable {
        /// The library game, for its page.
        game_id: String,
        title: String,
        to_version: Option<String>,
    },
    DepotAlert {
        alert: AlertKind,
    },
    FriendRequest {
        #[ts(type = "number")]
        user_id: i64,
        display_name: String,
    },
    /// A friend invited this person to play.
    GameInvite {
        #[ts(type = "number")]
        invite_id: i64,
        display_name: String,
        title: String,
        /// The game is in this person's library.
        game_id: Option<String>,
    },
    /// Unread messages from a friend; one entry until the conversation is read.
    ChatMessage {
        #[ts(type = "number")]
        user_id: i64,
        display_name: String,
    },
    /// Unread messages in a group; one entry until the group is read.
    GroupMessage {
        #[ts(type = "number")]
        group_id: i64,
        name: String,
    },
    /// A group event this person answered is close (`is_starting` false) or starting.
    EventReminder {
        #[ts(type = "number")]
        event_id: i64,
        #[ts(type = "number")]
        group_id: i64,
        title: String,
        /// The event's game, when it is in this person's library.
        game_id: Option<String>,
        is_starting: bool,
        /// This person created the event: the start offers to host.
        is_host: bool,
    },
    /// Someone invited this person to a group.
    GroupInvite {
        #[ts(type = "number")]
        group_id: i64,
        name: String,
    },
    /// A friend sent this person a save state.
    SaveStateReceived {
        #[ts(type = "number")]
        state_id: i64,
        display_name: String,
        title: String,
        /// The game, when it is in this person's library.
        game_id: Option<String>,
    },
    /// Last year's review is ready, on 1 January.
    YearInReview {
        year: i32,
    },
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, TS)]
#[ts(export)]
pub struct Notification {
    #[ts(type = "number")]
    pub id: i64,
    pub body: NotificationBody,
    #[ts(type = "number")]
    pub created_at: i64,
    pub is_read: bool,
}

/// New notifications, for the task that hands them to the UI.
pub struct Feed(broadcast::Sender<Notification>);

impl Default for Feed {
    fn default() -> Self {
        Self(broadcast::channel(CHANNEL_CAPACITY).0)
    }
}

impl Feed {
    pub fn subscribe(&self) -> broadcast::Receiver<Notification> {
        self.0.subscribe()
    }
}

/// The desktop notification's title and text, or `None` when its kind is
/// turned off or the change is not worth interrupting for.
pub fn desktop_text(settings: &Settings, body: &NotificationBody) -> Option<(String, String)> {
    let language = settings.resolved_language();
    let text = |id: &str, arguments: &[(&str, &str)]| translate_with(language, id, arguments);
    match body {
        NotificationBody::RequestChanged { title, status, .. } => {
            let id = match status {
                RequestStatus::Approved => "notify-request-approved",
                RequestStatus::Ready => "notify-request-ready",
                RequestStatus::Declined => "notify-request-declined",
                // Searching, downloading and the like show in the center.
                _ => return None,
            };
            settings.notify_requests.then(|| {
                (
                    text("notify-request-title", &[]),
                    text(id, &[("title", title)]),
                )
            })
        }
        NotificationBody::UpdateAvailable {
            title, to_version, ..
        } => {
            let message = match to_version {
                Some(version) => text(
                    "notify-update-version",
                    &[("title", title), ("version", version)],
                ),
                None => text("notify-update-plain", &[("title", title)]),
            };
            settings
                .notify_updates
                .then(|| (text("notify-update-title", &[]), message))
        }
        NotificationBody::AppUpdate { version } => settings.notify_updates.then(|| {
            (
                text("notify-app-update-title", &[]),
                text("notify-app-update", &[("version", version)]),
            )
        }),
        NotificationBody::DepotAlert { alert } => {
            let id = match alert {
                AlertKind::DiskLow => "notify-alert-disk-low",
                AlertKind::StorageUnavailable => "notify-alert-storage-unavailable",
                AlertKind::ScanFailed => "notify-alert-scan-failed",
                AlertKind::BackupFailed => "notify-alert-backup-failed",
                AlertKind::ImportFailed => "notify-alert-import-failed",
                AlertKind::SearchUnavailable => "notify-alert-search-unavailable",
                AlertKind::DownloaderUnavailable => "notify-alert-downloader-unavailable",
            };
            settings
                .notify_alerts
                .then(|| (text("notify-alert-title", &[]), text(id, &[])))
        }
        NotificationBody::GameInvite {
            display_name,
            title,
            ..
        } => settings.notify_friends.then(|| {
            (
                text("notify-invite-title", &[]),
                text("notify-invite", &[("name", display_name), ("title", title)]),
            )
        }),
        NotificationBody::ChatMessage { display_name, .. } => settings.notify_chat.then(|| {
            (
                text("notify-chat-title", &[]),
                text("notify-chat-message", &[("name", display_name)]),
            )
        }),
        NotificationBody::GroupMessage { name, .. } => settings.notify_chat.then(|| {
            (
                text("notify-group-title", &[]),
                text("notify-group-message", &[("name", name)]),
            )
        }),
        NotificationBody::EventReminder {
            title, is_starting, ..
        } => settings.notify_friends.then(|| {
            let id = if *is_starting {
                "notify-event-starting"
            } else {
                "notify-event-soon"
            };
            (
                text("notify-event-title", &[]),
                text(id, &[("title", title)]),
            )
        }),
        NotificationBody::GroupInvite { name, .. } => settings.notify_friends.then(|| {
            (
                text("notify-group-title", &[]),
                text("notify-group-invite", &[("name", name)]),
            )
        }),
        NotificationBody::SaveStateReceived {
            display_name,
            title,
            ..
        } => settings.notify_friends.then(|| {
            (
                text("notify-save-state-title", &[]),
                text(
                    "notify-save-state",
                    &[("name", display_name), ("title", title)],
                ),
            )
        }),
        NotificationBody::YearInReview { year } => Some((
            text("notify-recap-title", &[]),
            text("notify-recap", &[("year", &year.to_string())]),
        )),
        NotificationBody::FriendRequest { display_name, .. } => {
            settings.notify_friends.then(|| {
                (
                    text("notify-friend-title", &[]),
                    text("notify-friend-request", &[("name", display_name)]),
                )
            })
        }
    }
}

/// Records a notification and announces it.
pub async fn add(
    pool: &SqlitePool,
    feed: &Feed,
    profile_id: &str,
    body: NotificationBody,
) -> CommandResult<Notification> {
    let payload = serde_json::to_string(&body)
        .map_err(|error| CommandError::new(ErrorCode::Internal, error.to_string()))?;
    let now = now_seconds();
    let id = sqlx::query_scalar!(
        r#"INSERT INTO notifications (profile_id, payload, created_at) VALUES (?, ?, ?)
           RETURNING id AS "id!""#,
        profile_id,
        payload,
        now
    )
    .fetch_one(pool)
    .await?;
    sqlx::query!(
        "DELETE FROM notifications WHERE profile_id = ? AND id NOT IN
           (SELECT id FROM notifications WHERE profile_id = ? ORDER BY id DESC LIMIT ?)",
        profile_id,
        profile_id,
        MAX_KEPT
    )
    .execute(pool)
    .await?;
    let notification = Notification {
        id,
        body,
        created_at: now,
        is_read: false,
    };
    // Nobody listening yet is fine: the center reads the table.
    let _ = feed.0.send(notification.clone());
    Ok(notification)
}

/// Whether an unread chat notification for this person is already in the center.
/// Each Patina version is announced once.
pub async fn has_app_update_notice(
    pool: &SqlitePool,
    profile_id: &str,
    version: &str,
) -> CommandResult<bool> {
    Ok(sqlx::query_scalar!(
        r#"SELECT EXISTS (SELECT 1 FROM notifications
             WHERE profile_id = ? AND json_extract(payload, '$.kind') = 'app_update'
               AND json_extract(payload, '$.version') = ?) AS "exists!: bool""#,
        profile_id,
        version
    )
    .fetch_one(pool)
    .await?)
}

pub async fn has_unread_chat_from(
    pool: &SqlitePool,
    profile_id: &str,
    user_id: i64,
) -> CommandResult<bool> {
    Ok(sqlx::query_scalar!(
        r#"SELECT EXISTS (SELECT 1 FROM notifications
             WHERE profile_id = ? AND read_at IS NULL
               AND json_extract(payload, '$.kind') = 'chat_message'
               AND json_extract(payload, '$.user_id') = ?) AS "exists!: bool""#,
        profile_id,
        user_id
    )
    .fetch_one(pool)
    .await?)
}

/// Marks the chat notification for this person read, once their messages are.
pub async fn mark_chat_read(
    pool: &SqlitePool,
    profile_id: &str,
    user_id: i64,
) -> CommandResult<()> {
    let now = now_seconds();
    sqlx::query!(
        "UPDATE notifications SET read_at = ? WHERE profile_id = ? AND read_at IS NULL
           AND json_extract(payload, '$.kind') = 'chat_message'
           AND json_extract(payload, '$.user_id') = ?",
        now,
        profile_id,
        user_id
    )
    .execute(pool)
    .await?;
    Ok(())
}

/// Whether an unread notification of this kind names this group.
pub async fn has_unread_group(
    pool: &SqlitePool,
    profile_id: &str,
    kind: &str,
    group_id: i64,
) -> CommandResult<bool> {
    Ok(sqlx::query_scalar!(
        r#"SELECT EXISTS (SELECT 1 FROM notifications
             WHERE profile_id = ? AND read_at IS NULL
               AND json_extract(payload, '$.kind') = ?
               AND json_extract(payload, '$.group_id') = ?) AS "exists!: bool""#,
        profile_id,
        kind,
        group_id
    )
    .fetch_one(pool)
    .await?)
}

/// Marks a group's notifications read, once its messages are.
pub async fn mark_group_read(
    pool: &SqlitePool,
    profile_id: &str,
    group_id: i64,
) -> CommandResult<()> {
    let now = now_seconds();
    sqlx::query!(
        "UPDATE notifications SET read_at = ? WHERE profile_id = ? AND read_at IS NULL
           AND json_extract(payload, '$.kind') IN ('group_message', 'group_invite')
           AND json_extract(payload, '$.group_id') = ?",
        now,
        profile_id,
        group_id
    )
    .execute(pool)
    .await?;
    Ok(())
}

pub async fn list(pool: &SqlitePool, profile_id: &str) -> CommandResult<Vec<Notification>> {
    let rows = sqlx::query!(
        r#"SELECT id AS "id!", payload, created_at, read_at FROM notifications
           WHERE profile_id = ? ORDER BY id DESC"#,
        profile_id
    )
    .fetch_all(pool)
    .await?;
    let mut notifications = Vec::with_capacity(rows.len());
    for row in rows {
        // An entry an older or newer launcher wrote that this one cannot read.
        let Ok(body) = serde_json::from_str(&row.payload) else {
            tracing::warn!(
                id = row.id,
                "skipped a notification this version cannot read"
            );
            continue;
        };
        notifications.push(Notification {
            id: row.id,
            body,
            created_at: row.created_at,
            is_read: row.read_at.is_some(),
        });
    }
    Ok(notifications)
}

pub async fn mark_all_read(pool: &SqlitePool, profile_id: &str) -> CommandResult<()> {
    let now = now_seconds();
    sqlx::query!(
        "UPDATE notifications SET read_at = ? WHERE profile_id = ? AND read_at IS NULL",
        now,
        profile_id
    )
    .execute(pool)
    .await?;
    Ok(())
}

pub async fn clear(pool: &SqlitePool, profile_id: &str) -> CommandResult<()> {
    sqlx::query!("DELETE FROM notifications WHERE profile_id = ?", profile_id)
        .execute(pool)
        .await?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::settings::Language;

    async fn pool_with_profile() -> SqlitePool {
        let pool = crate::db::test_pool().await;
        sqlx::query("INSERT INTO profiles (id, name, created_at) VALUES ('p', 'Max', 1)")
            .execute(&pool)
            .await
            .unwrap();
        pool
    }

    fn ready(request_id: i64) -> NotificationBody {
        NotificationBody::RequestChanged {
            request_id,
            title: "Celeste".to_owned(),
            status: RequestStatus::Ready,
        }
    }

    #[tokio::test]
    async fn notifications_are_kept_newest_first_and_capped() {
        let pool = pool_with_profile().await;
        let feed = Feed::default();
        let mut heard = feed.subscribe();
        add(&pool, &feed, "p", ready(0)).await.unwrap();
        assert_eq!(heard.recv().await.unwrap().body, ready(0), "announced");
        for request_id in 1..MAX_KEPT + 5 {
            add(&pool, &feed, "p", ready(request_id)).await.unwrap();
        }
        let kept = list(&pool, "p").await.unwrap();
        assert_eq!(kept.len(), usize::try_from(MAX_KEPT).unwrap());
        assert_eq!(kept[0].body, ready(MAX_KEPT + 4), "newest first");
        assert!(kept.iter().all(|notification| !notification.is_read));

        mark_all_read(&pool, "p").await.unwrap();
        assert!(list(&pool, "p").await.unwrap().iter().all(|n| n.is_read));
        clear(&pool, "p").await.unwrap();
        assert!(list(&pool, "p").await.unwrap().is_empty());
    }

    #[test]
    fn desktop_text_follows_the_settings_and_the_language() {
        let mut settings = Settings {
            language: Language::Fr,
            ..Settings::default()
        };
        assert_eq!(
            desktop_text(&settings, &ready(1)),
            Some((
                "Suivi de demande".to_owned(),
                "Celeste est prêt à installer.".to_owned()
            ))
        );
        let searching = NotificationBody::RequestChanged {
            request_id: 1,
            title: "Celeste".to_owned(),
            status: RequestStatus::Searching,
        };
        assert_eq!(desktop_text(&settings, &searching), None, "only milestones");
        settings.notify_requests = false;
        assert_eq!(desktop_text(&settings, &ready(1)), None);

        settings.language = Language::En;
        let update = NotificationBody::UpdateAvailable {
            game_id: "g".to_owned(),
            title: "Patina Quest".to_owned(),
            to_version: Some("1.3".to_owned()),
        };
        assert_eq!(
            desktop_text(&settings, &update).map(|(_, body)| body),
            Some("Patina Quest 1.3 is ready to download.".to_owned())
        );
        let alert = NotificationBody::DepotAlert {
            alert: AlertKind::DiskLow,
        };
        assert!(desktop_text(&settings, &alert).is_some());
        settings.notify_alerts = false;
        assert_eq!(desktop_text(&settings, &alert), None);
    }
}
