//! Linking a Depot by signing in with Discord. The launcher keeps a random
//! verifier and sends only its SHA-256; the browser comes back through a
//! `patina://depot/login` link with a one-time code, which the launcher
//! trades, with the verifier, for a client key. A login link this launcher
//! did not ask for is ignored, so a web page cannot link a Depot.

use std::sync::Mutex;
use std::time::{Duration, Instant};

use patina_core::discord::{
    DiscordExchange, DiscordKey, DiscordLoginInfo, DiscordLoginStatus, LOGIN_LIFETIME_SECONDS,
    LOGIN_LINK_PREFIX, is_valid_token,
};
use sha2::{Digest, Sha256};
use tauri::{AppHandle, Emitter, Manager};
use tauri_plugin_opener::OpenerExt;

use crate::depot::{DepotLink, is_depot_origin, percent_decode};
use crate::error::{CommandError, CommandResult, ErrorCode};
use crate::state::AppState;

/// Sent to the UI with the `DiscordLoginStatus` once the browser is back.
pub const DISCORD_LOGIN_EVENT: &str = "discord-login";
const LOGIN_LIFETIME: Duration = Duration::from_secs(LOGIN_LIFETIME_SECONDS.unsigned_abs());

struct Pending {
    url: String,
    verifier: String,
    started: Instant,
}

#[derive(Default)]
pub struct PendingLogin(Mutex<Option<Pending>>);

impl PendingLogin {
    /// The verifier for `url`, once: a second link with the same code fails.
    fn take(&self, url: &str) -> Option<String> {
        let mut pending = self.0.lock().expect("login lock is never poisoned");
        let is_ours = pending
            .as_ref()
            .is_some_and(|login| login.url == url && login.started.elapsed() < LOGIN_LIFETIME);
        if !is_ours {
            return None;
        }
        pending.take().map(|login| login.verifier)
    }
}

fn sha256_hex(text: &str) -> String {
    Sha256::digest(text.as_bytes())
        .iter()
        .map(|byte| format!("{byte:02x}"))
        .collect()
}

/// 244 random bits as 64 hex digits.
fn new_verifier() -> String {
    format!(
        "{}{}",
        uuid::Uuid::new_v4().simple(),
        uuid::Uuid::new_v4().simple()
    )
}

fn depot_url(url: &str) -> CommandResult<String> {
    let url = url.trim().trim_end_matches('/').to_owned();
    if !is_depot_origin(&url) {
        return Err(CommandError::new(
            ErrorCode::InvalidInput,
            "the address must be https://host:port",
        ));
    }
    Ok(url)
}

/// Whether the Depot at `url` offers Discord sign-in.
pub async fn is_available(state: &AppState, url: &str) -> CommandResult<bool> {
    let url = depot_url(url)?;
    let info: DiscordLoginInfo = state
        .http
        .get(format!("{url}/api/v1/auth/discord"))
        .send()
        .await?
        .error_for_status()?
        .json()
        .await?;
    Ok(info.is_available)
}

/// Opens the Depot's Discord sign-in in the browser.
pub async fn start(app: &AppHandle, url: &str) -> CommandResult<()> {
    let state = app.state::<AppState>();
    let url = depot_url(url)?;
    if !is_available(&state, &url).await? {
        return Err(CommandError::new(
            ErrorCode::InvalidInput,
            "this Depot does not offer Discord sign-in",
        ));
    }
    let verifier = new_verifier();
    let start_url = format!(
        "{url}/api/v1/auth/discord/start?challenge={}&label={}",
        sha256_hex(&verifier),
        crate::depot::percent_encode(&crate::saves::device_name())
    );
    *state
        .discord_login
        .0
        .lock()
        .expect("login lock is never poisoned") = Some(Pending {
        url,
        verifier,
        started: Instant::now(),
    });
    app.opener()
        .open_url(&start_url, None::<&str>)
        .map_err(|error| CommandError::new(ErrorCode::LaunchFailed, error.to_string()))
}

#[derive(Debug, PartialEq, Eq)]
struct LoginLink {
    url: String,
    status: DiscordLoginStatus,
    code: Option<String>,
}

fn parse_login_link(text: &str) -> Option<LoginLink> {
    let query = text.trim().strip_prefix(LOGIN_LINK_PREFIX)?;
    let (mut url, mut status, mut code) = (None, None, None);
    for pair in query.split('&') {
        let (name, value) = pair.split_once('=')?;
        let value = percent_decode(value)?;
        match name {
            "url" => url = Some(value.trim_end_matches('/').to_owned()),
            "status" => status = DiscordLoginStatus::parse(&value),
            "code" => code = Some(value),
            _ => {}
        }
    }
    let url = url.filter(|url| is_depot_origin(url))?;
    let status = status?;
    let code = code.filter(|code| is_valid_token(code));
    if (status == DiscordLoginStatus::SignedIn) != code.is_some() {
        return None;
    }
    Some(LoginLink { url, status, code })
}

async fn trade(state: &AppState, url: &str, code: String, verifier: String) -> CommandResult<()> {
    let key: DiscordKey = state
        .http
        .post(format!("{url}/api/v1/auth/discord/exchange"))
        .json(&DiscordExchange { code, verifier })
        .send()
        .await?
        .error_for_status()?
        .json()
        .await?;
    crate::depot::link_with(
        state,
        DepotLink {
            url: url.to_owned(),
            key: key.key,
            fingerprint: None,
        },
    )
    .await?;
    Ok(())
}

/// The browser came back from the Depot.
pub async fn finish(app: &AppHandle, text: &str) {
    let Some(link) = parse_login_link(text) else {
        tracing::warn!("ignored a malformed Discord login link");
        return;
    };
    let state = app.state::<AppState>();
    let Some(verifier) = state.discord_login.take(&link.url) else {
        tracing::warn!("ignored a Discord login link this launcher did not start");
        return;
    };
    let status = match link.code {
        Some(code) => match trade(&state, &link.url, code, verifier).await {
            Ok(()) => DiscordLoginStatus::SignedIn,
            Err(error) => {
                tracing::warn!(?error, "could not trade the Discord sign-in for a key");
                DiscordLoginStatus::Failed
            }
        },
        None => link.status,
    };
    if let Err(error) = app.emit(DISCORD_LOGIN_EVENT, status) {
        tracing::warn!(%error, "could not tell the window how Discord sign-in went");
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reads_login_links() {
        let code = "c3".repeat(32);
        let link = parse_login_link(&format!(
            "patina://depot/login?url=https%3A%2F%2Fdepot.example.org&status=signed_in&code={code}"
        ))
        .unwrap();
        assert_eq!(link.url, "https://depot.example.org");
        assert_eq!(link.code.as_deref(), Some(code.as_str()));
        let pending = parse_login_link(
            "patina://depot/login?url=https%3A%2F%2Fdepot.example.org&status=pending",
        )
        .unwrap();
        assert_eq!(pending.status, DiscordLoginStatus::Pending);
        for bad in [
            "patina://depot/login?url=https%3A%2F%2Fdepot.example.org&status=signed_in".to_owned(),
            format!(
                "patina://depot/login?url=http%3A%2F%2Fdepot.example.org&status=signed_in&code={code}"
            ),
            "patina://depot/login?url=https%3A%2F%2Fdepot.example.org&status=other".to_owned(),
            format!(
                "patina://depot/login?url=https%3A%2F%2Fdepot.example.org&status=pending&code={code}"
            ),
        ] {
            assert_eq!(parse_login_link(&bad), None, "{bad}");
        }
    }

    #[test]
    fn a_login_is_only_for_the_depot_it_started_with_and_only_once() {
        let pending = PendingLogin::default();
        *pending.0.lock().unwrap() = Some(Pending {
            url: "https://depot.example.org".to_owned(),
            verifier: new_verifier(),
            started: Instant::now(),
        });
        assert_eq!(pending.take("https://other.example.org"), None);
        let verifier = pending.take("https://depot.example.org").unwrap();
        assert!(is_valid_token(&verifier));
        assert_eq!(sha256_hex(&verifier).len(), 64);
        assert_eq!(pending.take("https://depot.example.org"), None);
    }
}
