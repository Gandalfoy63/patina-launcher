//! Nexus Mods: sign-in, linking a library game to its Nexus game, and the
//! "Mod manager download" links (`nxm://`) that install a mod into Patina.
//!
//! Nexus allows its API only to applications it registered
//! (`docs/decisions.md`): sign-in is OAuth 2 with PKCE and a loopback
//! redirect, with the client id Nexus issued to Patina, set at build time in
//! `PATINA_NEXUS_CLIENT_ID`. Builds without it show Nexus as links only.
//! The refresh token lives in the system keyring, access tokens in memory.

use std::sync::Mutex;
use std::time::Duration;

use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use tauri::{AppHandle, Emitter, Manager};
use tauri_plugin_notification::NotificationExt;
use tauri_plugin_opener::OpenerExt;
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use ts_rs::TS;

use crate::db::now_seconds;
use crate::error::{CommandError, CommandResult, ErrorCode};
use crate::i18n::translate;
use crate::mods::{ExpectedFile, ModOrigin, archive_extension};
use crate::secrets::{self, Secret};
use crate::state::AppState;

const CLIENT_ID: Option<&str> = option_env!("PATINA_NEXUS_CLIENT_ID");
const OAUTH_URL: &str = "https://users.nexusmods.com/oauth";
const API: &str = "https://api.nexusmods.com/v1";
const SCOPE: &str = "openid profile";
const SOURCE: &str = "nexus";
pub const LINK_SCHEME: &str = "nxm";
const LINK_PREFIX: &str = "nxm://";
/// How long the browser has to finish signing in.
const SIGN_IN_TIMEOUT: Duration = Duration::from_secs(5 * 60);
const CALLBACK_READ_LIMIT: usize = 8 * 1024;
/// Refresh this long before the access token expires.
const TOKEN_MARGIN_SECONDS: i64 = 60;
const MAX_DOMAIN_LENGTH: usize = 64;
pub const MODS_CHANGED_EVENT: &str = "mods-changed";

/// The access token of this run, and when it expires.
static ACCESS: Mutex<Option<(String, i64)>> = Mutex::new(None);

#[derive(Debug, Clone, Serialize, TS)]
#[ts(export)]
pub struct NexusGame {
    pub domain: String,
    pub name: String,
}

#[derive(Debug, Clone, Serialize, TS)]
#[ts(export)]
pub struct NexusStatus {
    /// This build has a Nexus client id.
    pub is_available: bool,
    pub account: Option<NexusAccount>,
    /// The Nexus game this game's mods come from.
    pub game: Option<NexusGame>,
    /// Games whose name matches, when none is linked yet.
    pub candidates: Vec<NexusGame>,
}

#[derive(Debug, Clone, Serialize, Deserialize, TS)]
#[ts(export)]
pub struct NexusAccount {
    pub name: String,
    pub is_premium: bool,
}

#[derive(Debug, Deserialize)]
struct TokenReply {
    access_token: String,
    refresh_token: Option<String>,
    expires_in: i64,
}

#[derive(Debug, Clone, Deserialize)]
struct GameEntry {
    domain_name: String,
    name: String,
}

#[derive(Debug, Deserialize)]
struct ModInfo {
    name: Option<String>,
}

#[derive(Debug, Deserialize)]
struct FileInfo {
    file_name: String,
    version: Option<String>,
}

#[derive(Debug, Deserialize)]
struct DownloadLink {
    #[serde(rename = "URI")]
    uri: String,
}

/// A parsed `nxm://<game>/mods/<mod>/files/<file>?key=..&expires=..` link.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ModLink {
    pub domain: String,
    pub mod_id: u64,
    pub file_id: u64,
    /// Present for accounts without Premium, which download from the website.
    pub key: Option<String>,
    pub expires: Option<i64>,
}

fn client_id() -> CommandResult<&'static str> {
    CLIENT_ID.filter(|id| !id.is_empty()).ok_or_else(|| {
        CommandError::new(
            ErrorCode::InvalidInput,
            "this build of Patina has no Nexus Mods sign-in",
        )
    })
}

pub fn is_available() -> bool {
    client_id().is_ok()
}

fn is_valid_domain(domain: &str) -> bool {
    !domain.is_empty()
        && domain.len() <= MAX_DOMAIN_LENGTH
        && domain.chars().all(|character| {
            character.is_ascii_alphanumeric() || character == '-' || character == '_'
        })
}

pub fn parse_link(text: &str) -> Option<ModLink> {
    let url = url::Url::parse(text).ok()?;
    if url.scheme() != LINK_SCHEME {
        return None;
    }
    let domain = url.host_str()?.to_ascii_lowercase();
    if !is_valid_domain(&domain) {
        return None;
    }
    let segments: Vec<&str> = url
        .path_segments()?
        .filter(|segment| !segment.is_empty())
        .collect();
    let ["mods", mod_id, "files", file_id] = segments.as_slice() else {
        return None;
    };
    let query = |name: &str| {
        url.query_pairs()
            .find(|(key, _)| key == name)
            .map(|(_, value)| value.into_owned())
    };
    Some(ModLink {
        domain,
        mod_id: mod_id.parse().ok()?,
        file_id: file_id.parse().ok()?,
        key: query("key").filter(|key| {
            key.chars()
                .all(|character| character.is_ascii_alphanumeric() || "-_".contains(character))
        }),
        expires: query("expires").and_then(|expires| expires.parse().ok()),
    })
}

/// Base64 for URLs without padding (RFC 4648, section 5), for PKCE.
fn base64_url(bytes: &[u8]) -> String {
    const ALPHABET: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789-_";
    let mut encoded = String::with_capacity(bytes.len().div_ceil(3) * 4);
    for chunk in bytes.chunks(3) {
        let triple = chunk.iter().enumerate().fold(0u32, |value, (index, byte)| {
            value | (u32::from(*byte) << (16 - 8 * index))
        });
        let characters = chunk.len() + 1;
        for index in 0..characters {
            let sextet = (triple >> (18 - 6 * index)) & 0x3f;
            encoded.push(char::from(ALPHABET[sextet as usize]));
        }
    }
    encoded
}

fn pkce_challenge(verifier: &str) -> String {
    base64_url(&Sha256::digest(verifier.as_bytes()))
}

/// 244 random bits as 64 hex digits: a valid PKCE verifier.
fn new_verifier() -> String {
    format!(
        "{}{}",
        uuid::Uuid::new_v4().simple(),
        uuid::Uuid::new_v4().simple()
    )
}

/// The `code` of the redirect the browser sent, when its `state` matches.
fn callback_code(request: &str, state: &str) -> Option<String> {
    let target = request
        .lines()
        .next()?
        .strip_prefix("GET ")?
        .split(' ')
        .next()?;
    let url = url::Url::parse(&format!("http://127.0.0.1{target}")).ok()?;
    let value = |name: &str| {
        url.query_pairs()
            .find(|(key, _)| key == name)
            .map(|(_, value)| value.into_owned())
    };
    (value("state")? == state).then_some(())?;
    value("code")
}

async fn remember(reply: TokenReply) -> CommandResult<()> {
    if let Some(refresh) = reply.refresh_token {
        tokio::task::spawn_blocking(move || secrets::set(Secret::NexusRefreshToken, &refresh))
            .await??;
    }
    *ACCESS.lock().expect("token lock is never poisoned") =
        Some((reply.access_token, now_seconds() + reply.expires_in));
    Ok(())
}

async fn token_request(state: &AppState, form: &[(&str, &str)]) -> CommandResult<TokenReply> {
    let response = state
        .http
        .post(format!("{OAUTH_URL}/token"))
        .form(form)
        .send()
        .await
        .map_err(|error| error.without_url())?;
    if !response.status().is_success() {
        return Err(CommandError::new(
            ErrorCode::Unauthorized,
            "Nexus Mods refused the sign-in",
        ));
    }
    response
        .json()
        .await
        .map_err(|error| CommandError::new(ErrorCode::Network, error.without_url().to_string()))
}

/// Signs in through the browser and waits for its redirect.
pub async fn sign_in(app: &AppHandle) -> CommandResult<NexusAccount> {
    let state = app.state::<AppState>();
    let client_id = client_id()?;
    let listener = tokio::net::TcpListener::bind(("127.0.0.1", 0)).await?;
    let redirect_uri = format!("http://127.0.0.1:{}", listener.local_addr()?.port());
    let verifier = new_verifier();
    let login_state = uuid::Uuid::new_v4().simple().to_string();
    let mut authorize = url::Url::parse(&format!("{OAUTH_URL}/authorize"))
        .map_err(|error| CommandError::new(ErrorCode::Internal, error.to_string()))?;
    authorize
        .query_pairs_mut()
        .append_pair("response_type", "code")
        .append_pair("scope", SCOPE)
        .append_pair("code_challenge_method", "S256")
        .append_pair("client_id", client_id)
        .append_pair("redirect_uri", &redirect_uri)
        .append_pair("state", &login_state)
        .append_pair("code_challenge", &pkce_challenge(&verifier));
    app.opener()
        .open_url(authorize.as_str(), None::<&str>)
        .map_err(|error| CommandError::new(ErrorCode::Internal, error.to_string()))?;

    let settings = crate::db::load_settings(&state.pool).await?;
    let page = translate(settings.resolved_language(), "nexus-signed-in-page");
    let code = tokio::time::timeout(SIGN_IN_TIMEOUT, async {
        loop {
            let (mut stream, _) = listener.accept().await?;
            let mut buffer = vec![0; CALLBACK_READ_LIMIT];
            let read = stream.read(&mut buffer).await?;
            let request = String::from_utf8_lossy(&buffer[..read]);
            let Some(code) = callback_code(&request, &login_state) else {
                stream.write_all(b"HTTP/1.1 404 Not Found\r\nContent-Length: 0\r\nConnection: close\r\n\r\n").await?;
                continue;
            };
            let body = format!("<!DOCTYPE html><meta charset=\"utf-8\"><title>Patina</title><p>{page}</p>");
            let response = format!(
                "HTTP/1.1 200 OK\r\nContent-Type: text/html; charset=utf-8\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}",
                body.len()
            );
            stream.write_all(response.as_bytes()).await?;
            return Ok::<_, std::io::Error>(code);
        }
    })
    .await
    .map_err(|_| CommandError::new(ErrorCode::Network, "the Nexus Mods sign-in took too long"))??;

    let reply = token_request(
        &state,
        &[
            ("grant_type", "authorization_code"),
            ("client_id", client_id),
            ("redirect_uri", &redirect_uri),
            ("code", &code),
            ("code_verifier", &verifier),
        ],
    )
    .await?;
    remember(reply).await?;
    set_link_handler(app, true);
    account(&state).await
}

pub async fn sign_out(app: &AppHandle) -> CommandResult<()> {
    *ACCESS.lock().expect("token lock is never poisoned") = None;
    tokio::task::spawn_blocking(|| secrets::delete(Secret::NexusRefreshToken)).await??;
    set_link_handler(app, false);
    Ok(())
}

/// Opens `nxm://` links in Patina while signed in. Debug builds leave the
/// system's handlers alone.
fn set_link_handler(app: &AppHandle, is_on: bool) {
    #[cfg(all(not(debug_assertions), any(windows, target_os = "linux")))]
    {
        use tauri_plugin_deep_link::DeepLinkExt;
        let changed = if is_on {
            app.deep_link().register(LINK_SCHEME)
        } else {
            app.deep_link().unregister(LINK_SCHEME)
        };
        if let Err(error) = changed {
            tracing::warn!(%error, "could not change the nxm:// link handler");
        }
    }
    #[cfg(not(all(not(debug_assertions), any(windows, target_os = "linux"))))]
    let _ = (app, is_on);
}

/// A valid access token, refreshed when it is about to expire.
async fn access_token(state: &AppState) -> CommandResult<String> {
    let current = ACCESS.lock().expect("token lock is never poisoned").clone();
    if let Some((token, expires_at)) = current
        && expires_at - TOKEN_MARGIN_SECONDS > now_seconds()
    {
        return Ok(token);
    }
    let client_id = client_id()?;
    let refresh = tokio::task::spawn_blocking(|| secrets::get(Secret::NexusRefreshToken))
        .await??
        .ok_or_else(|| CommandError::new(ErrorCode::Unauthorized, "sign in to Nexus Mods"))?;
    let reply = token_request(
        state,
        &[
            ("grant_type", "refresh_token"),
            ("client_id", client_id),
            ("refresh_token", &refresh),
        ],
    )
    .await?;
    let token = reply.access_token.clone();
    remember(reply).await?;
    Ok(token)
}

async fn get<T: serde::de::DeserializeOwned>(
    state: &AppState,
    path: &str,
    query: &[(&str, String)],
) -> CommandResult<T> {
    let token = access_token(state).await?;
    let response = state
        .http
        .get(format!("{API}{path}"))
        .bearer_auth(token)
        .header("Application-Name", "Patina")
        .header("Application-Version", env!("CARGO_PKG_VERSION"))
        .query(query)
        .send()
        .await
        .map_err(|error| error.without_url())?;
    let status = response.status();
    if !status.is_success() {
        let code = match status.as_u16() {
            401 | 403 => ErrorCode::Unauthorized,
            404 => ErrorCode::NotFound,
            _ => ErrorCode::Network,
        };
        return Err(CommandError::new(
            code,
            format!("Nexus Mods answered {status}"),
        ));
    }
    response
        .json()
        .await
        .map_err(|error| CommandError::new(ErrorCode::Network, error.without_url().to_string()))
}

#[derive(Debug, Deserialize)]
struct ValidateReply {
    name: String,
    #[serde(default)]
    is_premium: bool,
}

/// Signed in with Premium, which may download without the website's link.
pub(crate) async fn is_premium(state: &AppState) -> bool {
    is_available()
        && matches!(is_signed_in().await, Ok(true))
        && account(state).await.is_ok_and(|account| account.is_premium)
}

async fn account(state: &AppState) -> CommandResult<NexusAccount> {
    let reply: ValidateReply = get(state, "/users/validate", &[]).await?;
    Ok(NexusAccount {
        name: reply.name,
        is_premium: reply.is_premium,
    })
}

async fn is_signed_in() -> CommandResult<bool> {
    Ok(
        tokio::task::spawn_blocking(|| secrets::get(Secret::NexusRefreshToken))
            .await??
            .is_some(),
    )
}

/// Folds case and punctuation, so "Skyrim: Special Edition" matches.
fn comparable(name: &str) -> String {
    name.chars()
        .filter(|character| character.is_alphanumeric())
        .flat_map(char::to_lowercase)
        .collect()
}

async fn all_games(state: &AppState) -> CommandResult<Vec<GameEntry>> {
    get(state, "/games", &[]).await
}

async fn linked_game(state: &AppState, game_id: &str) -> CommandResult<Option<NexusGame>> {
    let row = sqlx::query!(
        "SELECT domain, name FROM nexus_game_links WHERE game_id = ?",
        game_id
    )
    .fetch_optional(&state.pool)
    .await?;
    Ok(row.map(|row| NexusGame {
        domain: row.domain,
        name: row.name,
    }))
}

async fn save_link(state: &AppState, game_id: &str, game: &NexusGame) -> CommandResult<()> {
    sqlx::query!(
        "INSERT INTO nexus_game_links (game_id, domain, name) VALUES (?, ?, ?)
         ON CONFLICT (game_id) DO UPDATE SET domain = excluded.domain, name = excluded.name",
        game_id,
        game.domain,
        game.name
    )
    .execute(&state.pool)
    .await?;
    Ok(())
}

pub async fn status(state: &AppState, game_id: &str) -> CommandResult<NexusStatus> {
    let mut status = NexusStatus {
        is_available: is_available(),
        account: None,
        game: None,
        candidates: Vec::new(),
    };
    if !status.is_available || !is_signed_in().await? {
        return Ok(status);
    }
    status.account = Some(account(state).await?);
    status.game = linked_game(state, game_id).await?;
    if status.game.is_some() {
        return Ok(status);
    }
    let title = sqlx::query_scalar!("SELECT title FROM games WHERE id = ?", game_id)
        .fetch_optional(&state.pool)
        .await?
        .ok_or_else(|| CommandError::not_found("game"))?;
    let wanted = comparable(&title);
    let candidates: Vec<NexusGame> = all_games(state)
        .await?
        .into_iter()
        .filter(|game| {
            comparable(&game.name).contains(&wanted) || wanted.contains(&comparable(&game.name))
        })
        .map(|game| NexusGame {
            domain: game.domain_name,
            name: game.name,
        })
        .collect();
    let exact: Vec<&NexusGame> = candidates
        .iter()
        .filter(|game| comparable(&game.name) == wanted)
        .collect();
    if let [game] = exact.as_slice() {
        save_link(state, game_id, game).await?;
        status.game = Some((*game).clone());
        return Ok(status);
    }
    status.candidates = candidates;
    Ok(status)
}

/// The website page of a mod's file, where "Mod manager download" sends it to Patina.
pub(crate) fn file_page(domain: &str, mod_id: &str, file_id: Option<&str>) -> String {
    let mut page = format!("https://www.nexusmods.com/{domain}/mods/{mod_id}?tab=files");
    if let Some(file_id) = file_id {
        page.push_str("&file_id=");
        page.push_str(file_id);
    }
    page
}

pub async fn link(state: &AppState, game_id: &str, domain: &str) -> CommandResult<()> {
    let found = all_games(state)
        .await?
        .into_iter()
        .find(|game| game.domain_name == domain)
        .ok_or_else(|| CommandError::not_found("Nexus Mods game"))?;
    save_link(
        state,
        game_id,
        &NexusGame {
            domain: found.domain_name,
            name: found.name,
        },
    )
    .await
}

/// The library game a link installs into: the installed game linked to
/// the link's Nexus game.
async fn game_for_link(state: &AppState, domain: &str) -> CommandResult<String> {
    let games = sqlx::query_scalar!(
        r#"SELECT links.game_id AS "game_id!" FROM nexus_game_links links
           WHERE links.domain = ?
             AND EXISTS (SELECT 1 FROM game_sources WHERE game_id = links.game_id AND is_installed = 1)"#,
        domain
    )
    .fetch_all(&state.pool)
    .await?;
    match games.as_slice() {
        [game_id] => Ok(game_id.clone()),
        _ => Err(CommandError::new(
            ErrorCode::NotFound,
            "open the game's page in Patina and link it to Nexus Mods first",
        )),
    }
}

/// Installs the mod file of an `nxm://` link.
pub async fn install_link(state: &AppState, link: &ModLink) -> CommandResult<String> {
    let game_id = game_for_link(state, &link.domain).await?;
    install_file(state, &game_id, link).await
}

/// Installs a Nexus file into a known game. Without the link's key, only
/// Premium accounts may download.
pub(crate) async fn install_file(
    state: &AppState,
    game_id: &str,
    link: &ModLink,
) -> CommandResult<String> {
    let base = format!("/games/{}/mods/{}", link.domain, link.mod_id);
    let info: ModInfo = get(state, &base, &[]).await?;
    let file: FileInfo = get(state, &format!("{base}/files/{}", link.file_id), &[]).await?;
    let extension = archive_extension(&file.file_name).ok_or_else(|| {
        CommandError::new(
            ErrorCode::WrongFile,
            "this mod is not a .zip or .7z archive",
        )
    })?;
    let mut query = Vec::new();
    if let (Some(key), Some(expires)) = (&link.key, link.expires) {
        query.push(("key", key.clone()));
        query.push(("expires", expires.to_string()));
    }
    let links: Vec<DownloadLink> = get(
        state,
        &format!("{base}/files/{}/download_link", link.file_id),
        &query,
    )
    .await?;
    let url = links.first().map(|link| link.uri.clone()).ok_or_else(|| {
        CommandError::new(ErrorCode::NotFound, "Nexus Mods gave no download link")
    })?;
    if !url.starts_with("https://") {
        return Err(CommandError::new(
            ErrorCode::Network,
            "Nexus Mods gave an unsafe download link",
        ));
    }
    let name = info.name.unwrap_or_else(|| file.file_name.clone());
    let origin = ModOrigin {
        source: SOURCE,
        source_mod_id: Some(link.mod_id.to_string()),
        source_file_id: Some(link.file_id.to_string()),
        name: name.clone(),
        version: file.version,
    };
    // Nexus lists neither an exact size nor a checksum for a file.
    let expected = ExpectedFile {
        size: None,
        md5: None,
    };
    crate::mods::install_download(
        state,
        game_id,
        &url,
        &format!("nexus-{}.{extension}", link.file_id),
        &expected,
        origin,
    )
    .await?;
    Ok(name)
}

/// Whether a command line argument is a Nexus Mods download link.
pub fn is_link(argument: &str) -> bool {
    argument.starts_with(LINK_PREFIX)
}

/// Handles an `nxm://` link the system opened Patina with: installs the
/// file in the background and tells the person how it went.
pub fn open_link(app: &AppHandle, text: &str) {
    let Some(link) = parse_link(text) else {
        tracing::warn!("ignored an nxm:// link Patina could not read");
        return;
    };
    let app = app.clone();
    tauri::async_runtime::spawn(async move {
        let state = app.state::<AppState>();
        let language = match crate::db::load_settings(&state.pool).await {
            Ok(settings) => settings.resolved_language(),
            Err(error) => {
                tracing::warn!(?error, "could not read the settings");
                return;
            }
        };
        let body = match install_link(&state, &link).await {
            Ok(name) => {
                let _ = app.emit(MODS_CHANGED_EVENT, ());
                crate::i18n::translate_with(language, "nexus-installed", &[("name", &name)])
            }
            Err(error) => {
                tracing::warn!(?error, "could not install a mod from Nexus Mods");
                crate::i18n::translate_with(
                    language,
                    "nexus-install-failed",
                    &[("reason", &error.detail)],
                )
            }
        };
        if let Err(error) = app
            .notification()
            .builder()
            .title("Patina")
            .body(body)
            .show()
        {
            tracing::warn!(%error, "could not show a notification");
        }
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reads_mod_manager_links() {
        let link = parse_link("nxm://SkyrimSpecialEdition/mods/266/files/1000172397?key=abc-_1&expires=1700000000&user_id=42").unwrap();
        assert_eq!(
            link,
            ModLink {
                domain: "skyrimspecialedition".to_owned(),
                mod_id: 266,
                file_id: 1_000_172_397,
                key: Some("abc-_1".to_owned()),
                expires: Some(1_700_000_000),
            }
        );
        assert_eq!(
            parse_link("nxm://fallout4/mods/1/files/2").unwrap().key,
            None
        );
        assert!(parse_link("nxm://fallout4/collections/abc/revisions/3").is_none());
        assert!(parse_link("https://fallout4/mods/1/files/2").is_none());
        assert!(parse_link("nxm://fallout4/mods/x/files/2").is_none());
        assert_eq!(
            parse_link("nxm://fallout4/mods/1/files/2?key=a%20b")
                .unwrap()
                .key,
            None
        );
    }

    #[test]
    fn pkce_challenge_matches_the_rfc_example() {
        // RFC 7636, appendix B.
        assert_eq!(
            pkce_challenge("dBjftJeZ4CVP-mB92K27uhbUJU1p1r_wW1gFWFOEjXk"),
            "E9Melhoa2OwvFrEMTJguCHaoeK1t8URWbuGJSstw-cM"
        );
        assert_eq!(base64_url(b"f"), "Zg");
        assert_eq!(base64_url(b"fo"), "Zm8");
        assert_eq!(base64_url(b"foo"), "Zm9v");
    }

    #[test]
    fn the_redirect_must_carry_our_state() {
        let request = "GET /?code=abc&state=s1 HTTP/1.1\r\nHost: 127.0.0.1\r\n\r\n";
        assert_eq!(callback_code(request, "s1").as_deref(), Some("abc"));
        assert_eq!(callback_code(request, "other"), None);
        assert_eq!(callback_code("GET /favicon.ico HTTP/1.1\r\n", "s1"), None);
    }
}
