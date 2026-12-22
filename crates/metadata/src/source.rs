//! Who answers a keyed lookup. Parsers here ask a [`Source`]; the launcher
//! gives them one that goes through the linked Depot, or [`ask_direct`]
//! with the person's own keys.

use std::future::Future;
use std::sync::Mutex;
use std::time::{Duration, Instant};

use patina_core::sources::{Service, SourceRequest};
use serde::Deserialize;

use crate::{MetadataError, Result, check_status};

const TWITCH_TOKEN_URL: &str = "https://id.twitch.tv/oauth2/token";
/// IGDB's token lasts about two months; it is renewed this long before.
const TOKEN_MARGIN: Duration = Duration::from_secs(60 * 60);

pub trait Source: Sync {
    /// The service's answer to `request`, as it came.
    fn ask(&self, request: &SourceRequest) -> impl Future<Output = Result<String>> + Send;
}

/// The person's own keys, for the services they gave one for.
#[derive(Clone, Default)]
pub struct Keys {
    /// Twitch client id and secret (IGDB's sign-up).
    pub igdb: Option<(String, String)>,
    pub steamgriddb: Option<String>,
    pub steam: Option<String>,
    pub retroachievements: Option<String>,
    pub modio: Option<String>,
}

impl Keys {
    pub fn has(&self, service: Service) -> bool {
        match service {
            Service::Igdb => self.igdb.is_some(),
            Service::SteamGridDb => self.steamgriddb.is_some(),
            Service::Steam => self.steam.is_some(),
            Service::RetroAchievements => self.retroachievements.is_some(),
            Service::Modio => self.modio.is_some(),
        }
    }
}

struct IgdbToken {
    client_id: String,
    token: String,
    valid_until: Instant,
}

static IGDB_TOKEN: Mutex<Option<IgdbToken>> = Mutex::new(None);

/// Some keys travel in the query, so no error names its URL.
fn strip_url(error: MetadataError) -> MetadataError {
    match error {
        MetadataError::Network(error) => MetadataError::Network(error.without_url()),
        other => other,
    }
}

async fn igdb_token(
    http: &reqwest::Client,
    client_id: &str,
    client_secret: &str,
) -> Result<String> {
    #[derive(Deserialize)]
    struct Reply {
        access_token: String,
        /// Seconds.
        expires_in: u64,
    }
    if let Some(kept) = IGDB_TOKEN
        .lock()
        .expect("token lock is never poisoned")
        .as_ref()
        .filter(|kept| kept.client_id == client_id && Instant::now() < kept.valid_until)
    {
        return Ok(kept.token.clone());
    }
    let response = http
        .post(TWITCH_TOKEN_URL)
        .form(&[
            ("client_id", client_id),
            ("client_secret", client_secret),
            ("grant_type", "client_credentials"),
        ])
        .send()
        .await?;
    // Twitch answers 400 for a wrong id and 403 for a wrong secret.
    if response.status() == reqwest::StatusCode::BAD_REQUEST {
        return Err(MetadataError::Unauthorized);
    }
    let reply: Reply = check_status(response)?.json().await?;
    let lasts = Duration::from_secs(reply.expires_in).saturating_sub(TOKEN_MARGIN);
    *IGDB_TOKEN.lock().expect("token lock is never poisoned") = Some(IgdbToken {
        client_id: client_id.to_owned(),
        token: reply.access_token.clone(),
        valid_until: Instant::now() + lasts,
    });
    Ok(reply.access_token)
}

async fn send(http: &reqwest::Client, keys: &Keys, request: &SourceRequest) -> Result<String> {
    let service = request.service();
    let upstream = request.upstream();
    let url = format!("{}{}", service.api_url(), upstream.path);
    let builder = match upstream.body {
        Some(body) => http.post(url).body(body),
        None => http.get(url).query(&upstream.query),
    };
    let no_key = || MetadataError::Unauthorized;
    let builder = match service {
        Service::Igdb => {
            let (client_id, client_secret) = keys.igdb.as_ref().ok_or_else(no_key)?;
            let token = igdb_token(http, client_id, client_secret).await?;
            builder.header("Client-ID", client_id).bearer_auth(token)
        }
        Service::SteamGridDb => builder.bearer_auth(keys.steamgriddb.as_ref().ok_or_else(no_key)?),
        Service::Steam => builder.query(&[("key", keys.steam.as_ref().ok_or_else(no_key)?)]),
        Service::RetroAchievements => {
            builder.query(&[("y", keys.retroachievements.as_ref().ok_or_else(no_key)?)])
        }
        Service::Modio => builder.query(&[("api_key", keys.modio.as_ref().ok_or_else(no_key)?)]),
    };
    let response = builder.send().await?;
    if response.status() == reqwest::StatusCode::FORBIDDEN
        && matches!(request, SourceRequest::SteamUnlocks { .. })
    {
        return Err(MetadataError::Private);
    }
    let answer = check_status(response);
    if service == Service::Igdb && matches!(answer, Err(MetadataError::Unauthorized)) {
        *IGDB_TOKEN.lock().expect("token lock is never poisoned") = None;
    }
    Ok(answer?.text().await?)
}

/// Asks the service itself, with the person's own key.
pub async fn ask_direct(
    http: &reqwest::Client,
    keys: &Keys,
    request: &SourceRequest,
) -> Result<String> {
    send(http, keys, request).await.map_err(strip_url)
}
