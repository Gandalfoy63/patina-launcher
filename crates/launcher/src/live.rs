//! The live connection to the linked Depot: one WebSocket that brings
//! request changes, new builds and health alerts as they happen. The
//! 15-minute sync stays as the fallback when the connection is down.

use std::sync::Arc;
use std::sync::atomic::Ordering;
use std::time::Duration;

use futures_util::StreamExt;
use patina_core::events::{LiveEvent, PING_INTERVAL_SECONDS};
use patina_core::requests::RequestStatus;
use tauri::{AppHandle, Emitter, Manager};
use tokio_tungstenite::tungstenite::client::IntoClientRequest;
use tokio_tungstenite::tungstenite::http::{HeaderValue, StatusCode, header};
use tokio_tungstenite::tungstenite::protocol::WebSocketConfig;
use tokio_tungstenite::tungstenite::{self, Message};
use tokio_tungstenite::{Connector, connect_async_tls_with_config};

use crate::error::{CommandError, CommandResult, ErrorCode};
use crate::notifications::{self, NotificationBody};
use crate::state::AppState;

/// Tells the Requests screen to refetch.
pub const REQUESTS_CHANGED_EVENT: &str = "depot-requests-changed";
const EVENTS_PATH: &str = "/api/v1/events";
const CONNECT_TIMEOUT: Duration = Duration::from_secs(10);
/// Three missed pings: the Depot or the network is gone.
const IDLE_TIMEOUT: Duration = Duration::from_secs(3 * PING_INTERVAL_SECONDS);
const RETRY_FIRST: Duration = Duration::from_secs(5);
const RETRY_MAX: Duration = Duration::from_secs(5 * 60);
/// A refused key waits for a new link, or tries again after this.
const RETRY_REFUSED: Duration = Duration::from_secs(30 * 60);
const NOT_LINKED_RECHECK: Duration = Duration::from_secs(10 * 60);
/// Events are a few hundred bytes.
const MAX_MESSAGE_BYTES: usize = 64 * 1024;

enum Ended {
    NotLinked,
    /// The Depot closed the connection, or it went quiet.
    Closed,
    /// The link or the profile changed.
    Restart,
}

/// Runs for the life of the app.
pub async fn run(app: AppHandle) {
    let mut retry = RETRY_FIRST;
    loop {
        let state = app.state::<AppState>();
        let wait = match listen(&app).await {
            Ok(Ended::Restart) => {
                retry = RETRY_FIRST;
                continue;
            }
            Ok(Ended::NotLinked) => NOT_LINKED_RECHECK,
            Ok(Ended::Closed) => {
                retry = RETRY_FIRST;
                RETRY_FIRST
            }
            Err(error) if error.code == ErrorCode::DepotKeyRefused => {
                tracing::warn!("the Depot refused the key: live events are off");
                RETRY_REFUSED
            }
            Err(error) => {
                tracing::debug!(?error, "no live connection to the Depot");
                let wait = retry;
                retry = (retry * 2).min(RETRY_MAX);
                wait
            }
        };
        tokio::select! {
            () = tokio::time::sleep(wait) => {}
            () = state.live_restart.notified() => retry = RETRY_FIRST,
        }
    }
}

/// Connects to the Depot, then handles its events until the connection ends.
async fn listen(app: &AppHandle) -> CommandResult<Ended> {
    let state = app.state::<AppState>();
    let profile_id = state.profile_id();
    if !crate::depot::status(&state.pool, &profile_id)
        .await?
        .is_linked
    {
        return Ok(Ended::NotLinked);
    }
    let link = crate::depot::link_details(&state.pool, &profile_id).await?;
    let Some(host) = link.url.strip_prefix("https://") else {
        return Err(CommandError::new(
            ErrorCode::InvalidInput,
            "the Depot link is not HTTPS",
        ));
    };
    let mut request = format!("wss://{}{EVENTS_PATH}", host.trim_end_matches('/'))
        .into_client_request()
        .map_err(network)?;
    let bearer = HeaderValue::from_str(&format!("Bearer {}", link.key))
        .map_err(|_| CommandError::new(ErrorCode::InvalidInput, "the Depot key is malformed"))?;
    request.headers_mut().insert(header::AUTHORIZATION, bearer);
    request.headers_mut().insert(
        header::USER_AGENT,
        HeaderValue::from_static(concat!("Patina/", env!("CARGO_PKG_VERSION"))),
    );
    let tls = crate::depot::tls_config(link.fingerprint.as_deref())?;
    let config = WebSocketConfig::default()
        .max_message_size(Some(MAX_MESSAGE_BYTES))
        .max_frame_size(Some(MAX_MESSAGE_BYTES));
    let connecting = connect_async_tls_with_config(
        request,
        Some(config),
        true,
        Some(Connector::Rustls(Arc::new(tls))),
    );
    let (mut socket, _) = tokio::time::timeout(CONNECT_TIMEOUT, connecting)
        .await
        .map_err(|_| CommandError::new(ErrorCode::Network, "the Depot did not answer in time"))?
        .map_err(|error| match &error {
            tungstenite::Error::Http(response) if response.status() == StatusCode::UNAUTHORIZED => {
                CommandError::new(ErrorCode::DepotKeyRefused, "the Depot refused the key")
            }
            _ => network(error),
        })?;
    tracing::info!("live connection to the Depot open");
    // Whatever changed while the connection was down.
    request_sync(app);
    let _ = app.emit(REQUESTS_CHANGED_EVENT, ());

    loop {
        let message = tokio::select! {
            message = tokio::time::timeout(IDLE_TIMEOUT, socket.next()) => message,
            () = state.live_restart.notified() => {
                let _ = socket.close(None).await;
                return Ok(Ended::Restart);
            }
        };
        let text = match message {
            Err(_) => {
                tracing::info!("the Depot went quiet: reconnecting");
                return Ok(Ended::Closed);
            }
            Ok(None | Some(Ok(Message::Close(_)))) => return Ok(Ended::Closed),
            Ok(Some(Err(error))) => return Err(network(error)),
            Ok(Some(Ok(Message::Text(text)))) => text,
            // Pings are answered by the socket itself.
            Ok(Some(Ok(_))) => continue,
        };
        match serde_json::from_str::<LiveEvent>(&text) {
            Ok(event) => handle(app, &profile_id, event).await,
            // A newer Depot may send events this launcher does not know.
            Err(error) => tracing::debug!(%error, "skipped an unknown Depot event"),
        }
    }
}

fn network(error: tungstenite::Error) -> CommandError {
    CommandError::new(ErrorCode::Network, error.to_string())
}

async fn handle(app: &AppHandle, profile_id: &str, event: LiveEvent) {
    let state = app.state::<AppState>();
    let body = match event {
        LiveEvent::LibraryChanged => {
            request_sync(app);
            return;
        }
        LiveEvent::ChatChanged {
            user_id,
            is_new_message,
        } => {
            crate::social::handle_chat_event(app, profile_id, user_id, is_new_message).await;
            return;
        }
        LiveEvent::InviteReceived { invite_id } => {
            crate::netplay::handle_event(app, profile_id, invite_id).await;
            return;
        }
        LiveEvent::FeedChanged => {
            crate::social::feed_changed(app);
            return;
        }
        LiveEvent::SocialChanged => {
            crate::social::handle_event(app, profile_id, None).await;
            return;
        }
        LiveEvent::FriendRequestReceived { user_id } => {
            crate::social::handle_event(app, profile_id, Some(user_id)).await;
            return;
        }
        LiveEvent::RequestChanged {
            request_id,
            title,
            status,
        } => {
            let _ = app.emit(REQUESTS_CHANGED_EVENT, ());
            if status == RequestStatus::Ready {
                // The game is now in the catalog.
                request_sync(app);
            }
            NotificationBody::RequestChanged {
                request_id,
                title,
                status,
            }
        }
        LiveEvent::GroupChanged {
            group_id,
            is_new_message,
        } => {
            crate::groups::handle_event(app, profile_id, group_id, is_new_message).await;
            return;
        }
        LiveEvent::EventReminder {
            event_id,
            is_starting,
        } => {
            crate::groups::handle_reminder(app, profile_id, event_id, is_starting).await;
            return;
        }
        LiveEvent::ChallengesChanged => {
            crate::groups::challenges_changed(app);
            return;
        }
        LiveEvent::GroupInviteReceived { group_id } => {
            crate::groups::handle_invite(app, profile_id, group_id).await;
            return;
        }
        LiveEvent::SaveStatesChanged { is_new } => {
            crate::shared_states::handle_event(app, profile_id, is_new).await;
            return;
        }
        LiveEvent::RemoteInstallsChanged => {
            if let Err(error) = crate::remote::take_queue(&state).await {
                tracing::warn!(?error, "could not take this PC's remote installs");
            }
            return;
        }
        LiveEvent::Alert { kind } => NotificationBody::DepotAlert { alert: kind },
    };
    if let Err(error) =
        notifications::add(&state.pool, &state.notifications, profile_id, body).await
    {
        tracing::warn!(?error, "could not record a Depot notification");
    }
}

/// Syncs the Depot catalog soon. Calls that arrive while one waits join it.
pub fn request_sync(app: &AppHandle) {
    let state = app.state::<AppState>();
    if state.depot_sync_queued.swap(true, Ordering::SeqCst) {
        return;
    }
    let app = app.clone();
    tauri::async_runtime::spawn(async move {
        let state = app.state::<AppState>();
        let _sync = state.depot_sync_lock.lock().await;
        state.depot_sync_queued.store(false, Ordering::SeqCst);
        if let Err(error) = crate::sync_depot_now(&app).await {
            tracing::warn!(?error, "the Depot sync failed");
        }
    });
}
