//! Hosting and joining netplay, and game invites. Patina starts the emulator
//! with the session's details; the game itself goes straight between the
//! two computers.

use std::net::{IpAddr, SocketAddr};

use patina_core::netplay::{
    DEFAULT_NETPLAY_PORT, GameInvite, NetplayHost, NetplayRole, NetplaySession, NewInvite,
    is_reachable_address,
};
use patina_core::social::PresenceGame;
use serde::Serialize;
use tauri::{AppHandle, Manager};
use ts_rs::TS;

use crate::error::{CommandError, CommandResult, ErrorCode};
use crate::notifications::{self, NotificationBody};
use crate::state::AppState;

const FALLBACK_NICKNAME: &str = "Player";
const MAX_NICKNAME_CHARACTERS: usize = 32;

/// What the game page needs to offer Host and Join.
#[derive(Debug, Clone, Serialize, TS)]
#[ts(export)]
pub struct NetplayInfo {
    pub has_netplay: bool,
    /// This computer's address on the way to the Depot: friends on the same
    /// network or VPN reach it there. The person can change it.
    pub suggested_address: Option<String>,
    pub port: u16,
}

/// The address this computer reaches the Depot from. Nothing is sent: a UDP
/// socket only picks the route.
async fn address_towards(url: &str) -> Option<String> {
    let url = reqwest::Url::parse(url).ok()?;
    let host = url.host_str()?.trim_matches(['[', ']']).to_owned();
    let port = url.port_or_known_default()?;
    let target = tokio::net::lookup_host((host.as_str(), port))
        .await
        .ok()?
        .find(SocketAddr::is_ipv4)?;
    let socket = tokio::net::UdpSocket::bind("0.0.0.0:0").await.ok()?;
    socket.connect(target).await.ok()?;
    let ip: IpAddr = socket.local_addr().ok()?.ip();
    let text = ip.to_string();
    is_reachable_address(&text).then_some(text)
}

pub async fn info(state: &AppState, game_id: &str) -> CommandResult<NetplayInfo> {
    let options = crate::library::load_launch_options(&state.pool, game_id).await?;
    let has_netplay = match crate::launch::game_emulator(state, game_id, &options).await {
        Ok((emulator, _)) => {
            let platform = crate::launch::game_platform(state, game_id).await?;
            emulator.has_netplay(platform)
        }
        // No emulator yet: the game page offers plain invites instead.
        Err(error) => {
            tracing::debug!(?error, "no emulator, so no netplay");
            false
        }
    };
    let profile_id = state.profile_id();
    let url = sqlx::query_scalar!(
        "SELECT url FROM depot_links WHERE profile_id = ?",
        profile_id
    )
    .fetch_optional(&state.pool)
    .await?;
    let suggested_address = match url {
        Some(url) if has_netplay => address_towards(&url).await,
        _ => None,
    };
    Ok(NetplayInfo {
        has_netplay,
        suggested_address,
        port: DEFAULT_NETPLAY_PORT,
    })
}

/// The Depot display name, cut to what netplay nicknames allow.
pub fn nickname(display_name: &str) -> String {
    let cleaned: String = display_name
        .chars()
        .filter(|character| character.is_alphanumeric() || " _-.".contains(*character))
        .take(MAX_NICKNAME_CHARACTERS)
        .collect();
    let cleaned = cleaned.trim().trim_start_matches('-').trim().to_owned();
    if cleaned.is_empty() {
        FALLBACK_NICKNAME.to_owned()
    } else {
        cleaned
    }
}

async fn my_nickname(state: &AppState) -> CommandResult<String> {
    let profile = crate::depot::client(state).await?.my_profile().await?;
    Ok(nickname(&profile.profile.person.display_name))
}

async fn game_key(state: &AppState, game_id: &str) -> CommandResult<PresenceGame> {
    let row = sqlx::query!(
        "SELECT merge_key, title, platform FROM games WHERE id = ?",
        game_id
    )
    .fetch_optional(&state.pool)
    .await?
    .ok_or_else(|| CommandError::not_found("game"))?;
    Ok(PresenceGame {
        game_key: row.merge_key,
        title: row.title,
        platform: row.platform,
    })
}

/// The library game an invite names, by its game key.
async fn local_game(state: &AppState, game_key: &str) -> CommandResult<Option<String>> {
    Ok(
        sqlx::query_scalar!("SELECT id FROM games WHERE merge_key = ? LIMIT 1", game_key)
            .fetch_optional(&state.pool)
            .await?,
    )
}

/// Starts the game as a netplay host, then invites the chosen friends.
pub async fn host(
    app: &AppHandle,
    game_id: &str,
    host: NetplayHost,
    friend_ids: Vec<i64>,
) -> CommandResult<()> {
    let state = app.state::<AppState>();
    let session = NetplaySession {
        role: NetplayRole::Host,
        port: host.port,
        nickname: my_nickname(&state).await?,
    };
    let game = game_key(&state, game_id).await?;
    crate::launch::launch_with(app, game_id, Some(session), false).await?;
    if friend_ids.is_empty() {
        return Ok(());
    }
    crate::depot::client(&state)
        .await?
        .send_invite(&NewInvite {
            to_user_ids: friend_ids,
            game,
            netplay: Some(host),
        })
        .await
}

/// Invites friends to a game without netplay: they start it on their side.
pub async fn invite(state: &AppState, game_id: &str, friend_ids: Vec<i64>) -> CommandResult<()> {
    let game = game_key(state, game_id).await?;
    crate::depot::client(state)
        .await?
        .send_invite(&NewInvite {
            to_user_ids: friend_ids,
            game,
            netplay: None,
        })
        .await
}

/// Starts the invite's game here, joining the host when it is netplay.
pub async fn accept(app: &AppHandle, invite_id: i64) -> CommandResult<()> {
    let state = app.state::<AppState>();
    let client = crate::depot::client(&state).await?;
    let invite = client
        .invites()
        .await?
        .into_iter()
        .find(|invite| invite.id == invite_id)
        .ok_or_else(|| CommandError::not_found("invite"))?;
    let game_id = local_game(&state, &invite.game.game_key)
        .await?
        .ok_or_else(|| {
            CommandError::new(ErrorCode::NotInstalled, "the game is not in the library")
        })?;
    let session = match &invite.netplay {
        Some(host) => Some(NetplaySession {
            role: NetplayRole::Join {
                address: host.address.clone(),
            },
            port: host.port,
            nickname: my_nickname(&state).await?,
        }),
        None => None,
    };
    crate::launch::launch_with(app, &game_id, session, false).await?;
    client.close_invite(invite_id).await
}

/// A Depot event: a friend invited this person. The event names only the
/// invite; the rest comes from what this person may see.
pub async fn handle_event(app: &AppHandle, profile_id: &str, invite_id: i64) {
    let state = app.state::<AppState>();
    let invite: Option<GameInvite> = match crate::depot::client(&state).await {
        Ok(client) => match client.invites().await {
            Ok(invites) => invites.into_iter().find(|invite| invite.id == invite_id),
            Err(error) => {
                tracing::debug!(?error, "could not read an invite");
                None
            }
        },
        Err(error) => {
            tracing::debug!(?error, "no Depot for an invite");
            None
        }
    };
    let Some(invite) = invite else {
        return;
    };
    let game_id = match local_game(&state, &invite.game.game_key).await {
        Ok(game_id) => game_id,
        Err(error) => {
            tracing::warn!(?error, "could not look up an invite's game");
            None
        }
    };
    let body = NotificationBody::GameInvite {
        invite_id,
        display_name: invite.from.display_name,
        title: invite.game.title,
        game_id,
    };
    if let Err(error) =
        notifications::add(&state.pool, &state.notifications, profile_id, body).await
    {
        tracing::warn!(?error, "could not record an invite notification");
    }
    crate::social::feed_changed(app);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn nicknames_come_from_display_names() {
        assert_eq!(nickname("Sam K."), "Sam K.");
        assert_eq!(nickname("--host"), "host");
        assert_eq!(nickname("<script>"), "script");
        assert_eq!(nickname("!!!"), FALLBACK_NICKNAME);
        assert_eq!(
            nickname(&"a".repeat(50)).chars().count(),
            MAX_NICKNAME_CHARACTERS
        );
    }
}
