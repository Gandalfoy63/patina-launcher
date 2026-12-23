//! The person's Steam and RetroAchievements accounts. Steam's sign-in
//! (OpenID 2.0, partner.steamgames.com/doc/features/auth) happens on
//! Steam's own page in the browser and tells Patina only which account it
//! is: no password, token or key. RetroAchievements has no sign-in for
//! apps, so a username is enough. Reading either account's public progress
//! then takes a key, the Depot's or the person's own.

use std::time::Duration;

use patina_core::sources::{Service, SourceRequest, is_retro_user, is_steam_id};
use patina_metadata::MetadataError;
use patina_metadata::source::Source;
use serde::{Deserialize, Serialize};
use tauri::{AppHandle, Manager};
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use ts_rs::TS;

use crate::error::{CommandError, CommandResult, ErrorCode};
use crate::i18n::translate;
use crate::secrets::{self, Secret};
use crate::sources::Sources;
use crate::state::AppState;

const OPENID_URL: &str = "https://steamcommunity.com/openid/login";
const OPENID_NS: &str = "http://specs.openid.net/auth/2.0";
const IDENTIFIER_SELECT: &str = "http://specs.openid.net/auth/2.0/identifier_select";
const CLAIMED_ID_PREFIX: &str = "https://steamcommunity.com/openid/id/";
/// How long the browser has to finish signing in.
const SIGN_IN_TIMEOUT: Duration = Duration::from_secs(5 * 60);
/// One slow or silent connection must not block the real answer.
const CALLBACK_READ_TIMEOUT: Duration = Duration::from_secs(5);
const CALLBACK_READ_LIMIT: usize = 16 * 1024;

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[ts(export)]
pub struct SteamAccount {
    pub steam_id: String,
    /// The public name, when a key could look it up.
    pub name: Option<String>,
}

/// What the account setup shows.
#[derive(Debug, Clone, Serialize, TS)]
#[ts(export)]
pub struct Accounts {
    pub is_depot_linked: bool,
    /// The services the linked Depot looks things up at.
    pub depot: patina_core::sources::DepotSources,
    /// The account signed in to here.
    pub steam: Option<SteamAccount>,
    /// The Steam app on this computer has an account, used without sign-in.
    pub is_steam_app_signed_in: bool,
    /// A key can read Steam: the Depot's or the person's own.
    pub can_read_steam: bool,
    pub retroachievements_user: Option<String>,
    pub can_read_retroachievements: bool,
}

fn steam_key(profile_id: &str) -> String {
    format!("steam_account:{profile_id}")
}

async fn signed_in_steam(state: &AppState) -> CommandResult<Option<SteamAccount>> {
    let key = steam_key(&state.profile_id());
    let saved = sqlx::query_scalar!("SELECT value FROM settings WHERE key = ?", key)
        .fetch_optional(&state.pool)
        .await?;
    // An emptied or unreadable entry counts as signed out.
    Ok(saved
        .and_then(|text| serde_json::from_str::<SteamAccount>(&text).ok())
        .filter(|account| is_steam_id(&account.steam_id)))
}

async fn save_steam(state: &AppState, account: Option<&SteamAccount>) -> CommandResult<()> {
    let key = steam_key(&state.profile_id());
    let value = serde_json::to_string(&account)
        .map_err(|error| CommandError::new(ErrorCode::Internal, error.to_string()))?;
    sqlx::query!(
        "INSERT INTO settings (key, value) VALUES (?, ?) ON CONFLICT (key) DO UPDATE SET value = excluded.value",
        key,
        value
    )
    .execute(&state.pool)
    .await?;
    Ok(())
}

async fn steam_app_account() -> CommandResult<Option<String>> {
    Ok(tokio::task::spawn_blocking(|| {
        patina_importers::steam::SteamSource::detect().and_then(|steam| steam.most_recent_account())
    })
    .await?)
}

/// The Steam id whose games and achievements to read: the account signed
/// in to here, else the Steam app's.
pub async fn steam_id(state: &AppState) -> CommandResult<Option<String>> {
    match signed_in_steam(state).await? {
        Some(account) => Ok(Some(account.steam_id)),
        None => steam_app_account().await,
    }
}

pub async fn retro_user() -> CommandResult<Option<String>> {
    tokio::task::spawn_blocking(|| secrets::get(Secret::RetroAchievementsUser)).await?
}

pub async fn overview(state: &AppState) -> CommandResult<Accounts> {
    let sources = Sources::load(state).await?;
    let retroachievements_user = retro_user().await.unwrap_or_else(|error| {
        tracing::warn!(?error, "could not read the RetroAchievements username");
        None
    });
    Ok(Accounts {
        is_depot_linked: sources.depot_sources().is_some(),
        depot: sources.depot_sources().unwrap_or_default(),
        steam: signed_in_steam(state).await?,
        is_steam_app_signed_in: steam_app_account().await?.is_some(),
        can_read_steam: sources.has(Service::Steam),
        retroachievements_user,
        can_read_retroachievements: sources.has(Service::RetroAchievements),
    })
}

/// The `openid.*` fields of Steam's redirect, when it answers this sign-in.
fn callback_fields(request: &str, path: &str) -> Option<Vec<(String, String)>> {
    let target = request
        .lines()
        .next()?
        .strip_prefix("GET ")?
        .split(' ')
        .next()?;
    let url = url::Url::parse(&format!("http://127.0.0.1{target}")).ok()?;
    if url.path() != path {
        return None;
    }
    let fields: Vec<(String, String)> = url
        .query_pairs()
        .filter(|(name, _)| name.starts_with("openid."))
        .map(|(name, value)| (name.into_owned(), value.into_owned()))
        .collect();
    (!fields.is_empty()).then_some(fields)
}

/// The Steam id the fields claim, checked for everything but Steam's
/// signature: from Steam, for this sign-in, with the claim itself signed.
fn claimed_steam_id(fields: &[(String, String)], return_to: &str) -> Option<String> {
    let value = |wanted: &str| {
        let mut found = fields.iter().filter(|(name, _)| name == wanted);
        let first = found.next()?;
        // A repeated field could be signed as one value and read as another.
        found.next().is_none().then_some(first.1.as_str())
    };
    let signed: Vec<&str> = value("openid.signed")?.split(',').collect();
    let is_covered = ["claimed_id", "identity", "return_to", "op_endpoint"]
        .iter()
        .all(|name| signed.contains(name));
    let is_ours = value("openid.mode")? == "id_res"
        && value("openid.op_endpoint")? == OPENID_URL
        && value("openid.return_to")? == return_to
        && value("openid.claimed_id")? == value("openid.identity")?;
    let id = value("openid.claimed_id")?.strip_prefix(CLAIMED_ID_PREFIX)?;
    (is_covered && is_ours && is_steam_id(id)).then(|| id.to_owned())
}

/// Asks Steam whether it signed these fields.
async fn is_signed_by_steam(state: &AppState, fields: &[(String, String)]) -> CommandResult<bool> {
    let form: Vec<(&str, &str)> = fields
        .iter()
        .map(|(name, value)| match name.as_str() {
            "openid.mode" => ("openid.mode", "check_authentication"),
            name => (name, value.as_str()),
        })
        .collect();
    let response = state.http.post(OPENID_URL).form(&form).send().await?;
    let body = response.error_for_status()?.text().await?;
    Ok(body.lines().any(|line| line.trim() == "is_valid:true"))
}

fn refused() -> CommandError {
    CommandError::new(ErrorCode::Unauthorized, "Steam did not confirm the sign-in")
}

/// Signs in on Steam's page in the browser and waits for its answer.
pub async fn steam_sign_in(app: &AppHandle) -> CommandResult<SteamAccount> {
    let state = app.state::<AppState>();
    let listener = tokio::net::TcpListener::bind(("127.0.0.1", 0)).await?;
    let realm = format!("http://127.0.0.1:{}", listener.local_addr()?.port());
    // A path nobody else knows: another page cannot send its own answer.
    let path = format!("/{}", uuid::Uuid::new_v4().simple());
    let return_to = format!("{realm}{path}");
    let mut login = url::Url::parse(OPENID_URL)
        .map_err(|error| CommandError::new(ErrorCode::Internal, error.to_string()))?;
    login
        .query_pairs_mut()
        .append_pair("openid.ns", OPENID_NS)
        .append_pair("openid.mode", "checkid_setup")
        .append_pair("openid.return_to", &return_to)
        .append_pair("openid.realm", &realm)
        .append_pair("openid.identity", IDENTIFIER_SELECT)
        .append_pair("openid.claimed_id", IDENTIFIER_SELECT);
    crate::host::open_url(app, login.as_str())
        .map_err(|error| CommandError::new(ErrorCode::Internal, error.to_string()))?;

    let settings = crate::db::load_settings(&state.pool).await?;
    let page = translate(settings.resolved_language(), "steam-signed-in-page");
    let fields = tokio::time::timeout(SIGN_IN_TIMEOUT, async {
        loop {
            let (mut stream, _) = listener.accept().await?;
            let mut buffer = vec![0; CALLBACK_READ_LIMIT];
            let Ok(Ok(read)) =
                tokio::time::timeout(CALLBACK_READ_TIMEOUT, stream.read(&mut buffer)).await
            else {
                continue;
            };
            let request = String::from_utf8_lossy(&buffer[..read]);
            let Some(fields) = callback_fields(&request, &path) else {
                // The browser also asks for an icon.
                let _ = stream
                    .write_all(b"HTTP/1.1 404 Not Found\r\nContent-Length: 0\r\nConnection: close\r\n\r\n")
                    .await;
                continue;
            };
            let body = format!("<!DOCTYPE html><meta charset=\"utf-8\"><title>Patina</title><p>{page}</p>");
            let response = format!(
                "HTTP/1.1 200 OK\r\nContent-Type: text/html; charset=utf-8\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}",
                body.len()
            );
            let _ = stream.write_all(response.as_bytes()).await;
            return Ok::<_, std::io::Error>(fields);
        }
    })
    .await
    .map_err(|_| CommandError::new(ErrorCode::Network, "the Steam sign-in took too long"))??;

    let steam_id = claimed_steam_id(&fields, &return_to).ok_or_else(refused)?;
    if !is_signed_by_steam(&state, &fields).await? {
        return Err(refused());
    }
    let account = SteamAccount {
        name: steam_name(&state, &steam_id).await,
        steam_id,
    };
    save_steam(&state, Some(&account)).await?;
    Ok(account)
}

/// The account's public name; the sign-in works without it.
async fn steam_name(state: &AppState, steam_id: &str) -> Option<String> {
    let sources = Sources::load(state).await.ok()?;
    if !sources.has(Service::Steam) {
        return None;
    }
    patina_metadata::steam_owned::player_name(&sources, steam_id)
        .await
        .inspect_err(|error| tracing::info!(%error, "could not read the Steam name"))
        .ok()
        .flatten()
}

pub async fn steam_sign_out(state: &AppState) -> CommandResult<()> {
    save_steam(state, None).await
}

/// Saves the username once RetroAchievements knows it. Without any key to
/// ask with, it is saved as typed.
pub async fn set_retro_user(state: &AppState, user: &str) -> CommandResult<()> {
    let user = user.trim().to_owned();
    if !is_retro_user(&user) {
        return Err(CommandError::new(
            ErrorCode::InvalidInput,
            "that is not a RetroAchievements username",
        ));
    }
    let sources = Sources::load(state).await?;
    if sources.has(Service::RetroAchievements) {
        let request = SourceRequest::RetroUser { user: user.clone() };
        match sources.ask(&request).await {
            Ok(body) if patina_metadata::retroachievements::is_profile(&body) => {}
            Ok(_) | Err(MetadataError::NotFound) => {
                return Err(CommandError::new(
                    ErrorCode::NotFound,
                    "RetroAchievements does not know this username",
                ));
            }
            Err(error) => return Err(error.into()),
        }
    }
    tokio::task::spawn_blocking(move || secrets::set(Secret::RetroAchievementsUser, &user))
        .await??;
    state.social.wake.notify_one();
    Ok(())
}

pub async fn remove_retro_user(state: &AppState) -> CommandResult<()> {
    tokio::task::spawn_blocking(|| secrets::delete(Secret::RetroAchievementsUser)).await??;
    state.social.wake.notify_one();
    Ok(())
}

/// Gives the linked Depot this person's username, once per change: it reads
/// their public unlocks for the people allowed to see them.
pub async fn share_retro_user(state: &AppState) -> CommandResult<()> {
    let profile_id = state.profile_id();
    if !crate::depot::status(&state.pool, &profile_id)
        .await?
        .is_linked
    {
        return Ok(());
    }
    let current = Some((profile_id, retro_user().await?));
    let shared = &state.social.shared_retro_user;
    if *shared.lock().expect("never poisoned") == current {
        return Ok(());
    }
    let client = crate::depot::client(state).await?;
    let user = current.as_ref().and_then(|(_, user)| user.clone());
    // A new link, or the first look since the start: only send a difference.
    if client.my_profile().await?.retro_user != user {
        client.set_retro_user(user).await?;
    }
    *shared.lock().expect("never poisoned") = current;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    const RETURN_TO: &str = "http://127.0.0.1:4000/abc";
    const ID: &str = "https://steamcommunity.com/openid/id/76561197960287930";

    fn fields(changes: &[(&str, &str)]) -> Vec<(String, String)> {
        let mut fields: Vec<(String, String)> = [
            ("openid.mode", "id_res"),
            ("openid.op_endpoint", OPENID_URL),
            ("openid.claimed_id", ID),
            ("openid.identity", ID),
            ("openid.return_to", RETURN_TO),
            (
                "openid.signed",
                "signed,op_endpoint,claimed_id,identity,return_to,response_nonce,assoc_handle",
            ),
        ]
        .map(|(name, value)| (name.to_owned(), value.to_owned()))
        .to_vec();
        for (name, value) in changes {
            for field in fields.iter_mut().filter(|field| field.0 == *name) {
                field.1 = (*value).to_owned();
            }
        }
        fields
    }

    #[test]
    fn reads_the_account_steam_vouches_for() {
        assert_eq!(
            claimed_steam_id(&fields(&[]), RETURN_TO).as_deref(),
            Some("76561197960287930")
        );
    }

    #[test]
    fn refuses_answers_for_another_site_server_or_account() {
        for change in [
            ("openid.mode", "cancel"),
            ("openid.op_endpoint", "https://evil.example/openid/login"),
            ("openid.return_to", "http://127.0.0.1:4000/other"),
            (
                "openid.identity",
                "https://steamcommunity.com/openid/id/76561197960287931",
            ),
            (
                "openid.claimed_id",
                "https://evil.example/openid/id/76561197960287930",
            ),
            // The claim is not covered by Steam's signature.
            ("openid.signed", "op_endpoint,identity,return_to"),
        ] {
            assert_eq!(claimed_steam_id(&fields(&[change]), RETURN_TO), None);
        }
        let mut repeated = fields(&[]);
        repeated.push(("openid.claimed_id".to_owned(), ID.to_owned()));
        assert_eq!(claimed_steam_id(&repeated, RETURN_TO), None);
    }

    #[test]
    fn only_the_secret_path_is_an_answer() {
        let request = "GET /abc?openid.mode=id_res&other=1 HTTP/1.1\r\nHost: x\r\n\r\n";
        assert_eq!(
            callback_fields(request, "/abc").unwrap(),
            [("openid.mode".to_owned(), "id_res".to_owned())]
        );
        assert!(callback_fields(request, "/xyz").is_none());
        assert!(callback_fields("GET /abc HTTP/1.1", "/abc").is_none());
        assert!(callback_fields("POST /abc?openid.mode=id_res HTTP/1.1", "/abc").is_none());
    }
}
