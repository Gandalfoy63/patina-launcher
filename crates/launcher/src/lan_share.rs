//! LAN downloads. When sharing is on, this launcher serves its installed
//! Depot builds to other launchers on the network, over HTTPS with a
//! certificate made in memory at start, and only to downloaders the Depot
//! vouches for with a ticket. Downloads ask the Depot for such peers and
//! check every file against the Depot's checksums.
//! See `docs/decisions.md`, "LAN downloads between launchers".

use std::collections::{HashMap, HashSet};
use std::net::{IpAddr, SocketAddr};
use std::path::PathBuf;
use std::time::Duration;

use axum::Router;
use axum::extract::{Path, Query, Request, State};
use axum::http::{StatusCode, header};
use axum::response::{IntoResponse, Response};
use axum::routing::get;
use patina_core::game::Store;
use patina_core::lan::{
    LAN_FILE_PATH, LAN_REGISTER_SECONDS, LanPeer, LanRegistration, LanScope, MAX_LAN_SHARED_BUILDS,
    is_lan_address,
};
use patina_core::manifest::{GameManifest, MANIFEST_DIR, MANIFEST_FILE};
use serde::Deserialize;
use sha2::{Digest, Sha256};
use tauri::{AppHandle, Manager};
use tower::ServiceExt;
use tower_http::services::ServeFile;

use crate::depot::{self, DepotClient};
use crate::downloads::is_safe_file_path;
use crate::error::{CommandError, CommandResult, ErrorCode};
use crate::state::AppState;

/// How long a download waits for the Depot's list of peers.
const PEERS_TIMEOUT: Duration = Duration::from_secs(5);
const CERTIFICATE_NAME: &str = "patina-lan";
/// Downloaders that ask at once, across every build.
const MAX_CACHED_TICKETS: usize = 256;

/// One installed build this launcher shares.
#[derive(Debug, Clone)]
struct SharedBuild {
    folder: PathBuf,
    files: HashSet<String>,
}

struct Server {
    handle: axum_server::Handle<SocketAddr>,
    port: u16,
    fingerprint: String,
}

/// Sharing state, kept in `AppState`.
#[derive(Default)]
pub struct LanControl {
    /// Wakes the sharing loop when settings or the Depot link change.
    pub wake: tokio::sync::Notify,
    server: tokio::sync::Mutex<Option<Server>>,
    shared: std::sync::Mutex<HashMap<String, SharedBuild>>,
    /// Checked tickets, by their SHA-256: the build and expiry.
    tickets: std::sync::Mutex<HashMap<String, (String, i64)>>,
}

fn ticket_hash(ticket: &str) -> String {
    sha256_hex(ticket.as_bytes())
}

fn sha256_hex(bytes: &[u8]) -> String {
    Sha256::digest(bytes)
        .iter()
        .map(|byte| format!("{byte:02x}"))
        .collect()
}

/// Installed Depot builds, from each game folder's manifest.
async fn installed_builds(state: &AppState) -> CommandResult<HashMap<String, SharedBuild>> {
    let store = Store::Depot.id();
    let folders = sqlx::query_scalar!(
        r#"SELECT install_path AS "install_path!" FROM game_sources
           WHERE store = ? AND is_installed = 1 AND install_path IS NOT NULL"#,
        store
    )
    .fetch_all(&state.pool)
    .await?;
    let builds = tokio::task::spawn_blocking(move || {
        let mut builds = HashMap::new();
        for folder in folders.into_iter().map(PathBuf::from) {
            let path = folder.join(MANIFEST_DIR).join(MANIFEST_FILE);
            let Ok(text) = std::fs::read_to_string(&path) else {
                continue;
            };
            let Ok(manifest) = GameManifest::parse(&text) else {
                continue;
            };
            let Some(build) = manifest.build.clone() else {
                continue;
            };
            let files = manifest
                .checksums
                .keys()
                .filter(|path| is_safe_file_path(path))
                .cloned()
                .collect();
            builds.insert(build, SharedBuild { folder, files });
            if builds.len() >= MAX_LAN_SHARED_BUILDS {
                break;
            }
        }
        builds
    })
    .await?;
    Ok(builds)
}

/// The address this computer reaches the Depot from: on a home network,
/// its LAN address. Nothing is sent: a UDP socket only picks the route.
async fn local_address(depot_url: &str) -> Option<String> {
    let url = reqwest::Url::parse(depot_url).ok()?;
    let host = url.host_str()?.trim_matches(['[', ']']).to_owned();
    let port = url.port_or_known_default()?;
    let target = tokio::net::lookup_host((host.as_str(), port))
        .await
        .ok()?
        .find(SocketAddr::is_ipv4)?;
    let socket = tokio::net::UdpSocket::bind("0.0.0.0:0").await.ok()?;
    socket.connect(target).await.ok()?;
    let ip = socket.local_addr().ok()?.ip();
    let text = ip.to_string();
    (matches!(ip, IpAddr::V4(_)) && is_lan_address(&text)).then_some(text)
}

#[derive(Clone)]
struct ServeState {
    app: AppHandle,
}

#[derive(Deserialize)]
struct FileQuery {
    path: String,
}

async fn start_server(app: &AppHandle) -> CommandResult<Server> {
    let generated = rcgen::generate_simple_self_signed(vec![CERTIFICATE_NAME.to_owned()])
        .map_err(|error| CommandError::new(ErrorCode::Internal, error.to_string()))?;
    let fingerprint = sha256_hex(generated.cert.der());
    let config = axum_server::tls_rustls::RustlsConfig::from_pem(
        generated.cert.pem().into_bytes(),
        generated.signing_key.serialize_pem().into_bytes(),
    )
    .await
    .map_err(|error| CommandError::new(ErrorCode::Internal, error.to_string()))?;
    let listener = std::net::TcpListener::bind("0.0.0.0:0")?;
    listener.set_nonblocking(true)?;
    let port = listener.local_addr()?.port();
    let router = Router::new()
        .route(
            &format!("{LAN_FILE_PATH}/{{build_id}}/file"),
            get(serve_file),
        )
        .with_state(ServeState { app: app.clone() });
    let handle = axum_server::Handle::new();
    let served = axum_server::from_tcp_rustls(listener, config)
        .map_err(|error| CommandError::new(ErrorCode::Internal, error.to_string()))?
        .handle(handle.clone());
    tauri::async_runtime::spawn(async move {
        if let Err(error) = served.serve(router.into_make_service()).await {
            tracing::warn!(%error, "the LAN sharing server stopped");
        }
    });
    tracing::info!(port, "sharing installed Depot games on the local network");
    Ok(Server {
        handle,
        port,
        fingerprint,
    })
}

/// Whether the Depot vouches for this ticket and build, asking it once per
/// ticket until it expires.
async fn is_ticket_good(state: &AppState, ticket: &str, build_id: &str) -> bool {
    let hash = ticket_hash(ticket);
    let now = crate::db::now_seconds();
    let known = state
        .lan
        .tickets
        .lock()
        .expect("ticket lock is never poisoned")
        .get(&hash)
        .cloned();
    if let Some((build, expires_at)) = known
        && expires_at > now
    {
        return build == build_id;
    }
    let Ok(client) = depot::client(state).await else {
        return false;
    };
    let Ok(grant) = client.check_lan_ticket(ticket).await else {
        return false;
    };
    let mut tickets = state
        .lan
        .tickets
        .lock()
        .expect("ticket lock is never poisoned");
    tickets.retain(|_, (_, expires_at)| *expires_at > now);
    if tickets.len() < MAX_CACHED_TICKETS {
        tickets.insert(hash, (grant.build_id.clone(), grant.expires_at));
    }
    grant.build_id == build_id
}

/// Peers get bare status codes: nothing about this computer's folders.
async fn serve_file(
    State(serve): State<ServeState>,
    Path(build_id): Path<String>,
    Query(query): Query<FileQuery>,
    request: Request,
) -> Response {
    let state = serve.app.state::<AppState>();
    // A running game comes first; the downloader falls back to the Depot.
    if !state
        .running
        .lock()
        .expect("running lock is never poisoned")
        .is_empty()
    {
        return StatusCode::SERVICE_UNAVAILABLE.into_response();
    }
    let ticket = request
        .headers()
        .get(header::AUTHORIZATION)
        .and_then(|value| value.to_str().ok())
        .and_then(|value| value.strip_prefix("Bearer "))
        .map(str::trim)
        .map(str::to_owned);
    let Some(ticket) = ticket else {
        return StatusCode::UNAUTHORIZED.into_response();
    };
    if !is_ticket_good(&state, &ticket, &build_id).await {
        return StatusCode::UNAUTHORIZED.into_response();
    }
    let path = {
        let shared = state
            .lan
            .shared
            .lock()
            .expect("shared lock is never poisoned");
        let Some(build) = shared.get(&build_id) else {
            return StatusCode::NOT_FOUND.into_response();
        };
        // Only files the build's manifest lists, so `.patina` and the
        // player's own files never leave this computer.
        if !is_safe_file_path(&query.path) || !build.files.contains(&query.path) {
            return StatusCode::NOT_FOUND.into_response();
        }
        build.folder.join(&query.path)
    };
    match ServeFile::new(path).oneshot(request).await {
        Ok(response) => response.into_response(),
        Err(_) => StatusCode::INTERNAL_SERVER_ERROR.into_response(),
    }
}

/// Shares while the setting is on and a Depot is linked: registers every
/// minute, and stops the server and tells the Depot when it turns off.
pub async fn run(app: AppHandle) {
    let state = app.state::<AppState>();
    loop {
        if let Err(error) = share_once(&app).await {
            tracing::warn!(%error, "LAN sharing could not update");
        }
        tokio::select! {
            () = tokio::time::sleep(Duration::from_secs(LAN_REGISTER_SECONDS)) => {}
            () = state.lan.wake.notified() => {}
        }
    }
}

async fn share_once(app: &AppHandle) -> CommandResult<()> {
    let state = app.state::<AppState>();
    let settings = crate::db::load_settings(&state.pool).await?;
    let client = match depot::client(&state).await {
        Ok(client) => Some(client),
        Err(error) if error.code == ErrorCode::NotLinked => None,
        Err(error) => return Err(error),
    };
    let mut server = state.lan.server.lock().await;
    let Some(client) = client.filter(|_| settings.lan_sharing) else {
        if let Some(running) = server.take() {
            running.handle.shutdown();
            state
                .lan
                .shared
                .lock()
                .expect("shared lock is never poisoned")
                .clear();
            state
                .lan
                .tickets
                .lock()
                .expect("ticket lock is never poisoned")
                .clear();
            if let Ok(client) = depot::client(&state).await
                && let Err(error) = client.unregister_lan().await
            {
                tracing::warn!(%error, "could not tell the Depot sharing stopped");
            }
        }
        return Ok(());
    };
    let link = depot::link_details(&state.pool, &state.profile_id()).await?;
    let Some(address) = local_address(&link.url).await else {
        tracing::debug!("no local network address to share from");
        return Ok(());
    };
    if server.is_none() {
        *server = Some(start_server(app).await?);
    }
    let running = server.as_ref().expect("the server was just started");
    let builds = installed_builds(&state).await?;
    let build_ids: Vec<String> = builds.keys().cloned().collect();
    *state
        .lan
        .shared
        .lock()
        .expect("shared lock is never poisoned") = builds;
    register(&client, address, running, settings.lan_scope, build_ids).await
}

async fn register(
    client: &DepotClient,
    address: String,
    server: &Server,
    scope: LanScope,
    build_ids: Vec<String>,
) -> CommandResult<()> {
    client
        .register_lan(&LanRegistration {
            addresses: vec![address],
            port: server.port,
            fingerprint: server.fingerprint.clone(),
            scope,
            build_ids,
        })
        .await
}

/// Peers to download a build from, each reached with its pinned
/// certificate. Empty when the Depot has none or does not answer in time.
pub struct LanSource {
    peers: Vec<PeerClient>,
}

struct PeerClient {
    http: reqwest::Client,
    bases: Vec<String>,
    ticket: String,
}

impl LanSource {
    pub async fn find(client: &DepotClient, build_id: &str) -> Option<Self> {
        let peers = match tokio::time::timeout(PEERS_TIMEOUT, client.lan_peers(build_id)).await {
            Ok(Ok(peers)) => peers,
            Ok(Err(error)) => {
                tracing::debug!(%error, "no LAN peers from the Depot");
                return None;
            }
            Err(_) => return None,
        };
        let peers: Vec<PeerClient> = peers.into_iter().filter_map(peer_client).collect();
        (!peers.is_empty()).then_some(Self { peers })
    }

    /// The file from the first peer that answers, from `from_byte` on.
    pub async fn file(
        &self,
        build_id: &str,
        path: &str,
        from_byte: u64,
    ) -> CommandResult<reqwest::Response> {
        let encoded = crate::depot::percent_encode(path);
        for peer in &self.peers {
            for base in &peer.bases {
                let mut request = peer
                    .http
                    .get(format!(
                        "{base}{LAN_FILE_PATH}/{build_id}/file?path={encoded}"
                    ))
                    .bearer_auth(&peer.ticket);
                if from_byte > 0 {
                    request = request.header(reqwest::header::RANGE, format!("bytes={from_byte}-"));
                }
                match request.send().await {
                    Ok(response) if response.status().is_success() => return Ok(response),
                    Ok(response) => {
                        tracing::debug!(status = %response.status(), "a LAN peer refused a file")
                    }
                    Err(error) => {
                        tracing::debug!(error = %error.without_url(), "a LAN peer did not answer")
                    }
                }
            }
        }
        Err(CommandError::new(
            ErrorCode::Network,
            "no LAN peer sent the file",
        ))
    }
}

#[cfg(test)]
impl LanSource {
    /// One peer at `base`, for tests on the loopback address.
    pub fn for_tests(base: &str, fingerprint: &str, ticket: &str) -> Self {
        Self {
            peers: vec![PeerClient {
                http: depot::http_client(Some(fingerprint), true).expect("a client"),
                bases: vec![base.to_owned()],
                ticket: ticket.to_owned(),
            }],
        }
    }
}

fn peer_client(peer: LanPeer) -> Option<PeerClient> {
    let http = depot::http_client(Some(&peer.fingerprint), true).ok()?;
    let bases = peer
        .addresses
        .iter()
        .filter(|address| is_lan_address(address))
        .filter_map(|address| address.parse::<IpAddr>().ok())
        .map(|ip| crate::lan::depot_url(ip, peer.port))
        .collect::<Vec<_>>();
    (!bases.is_empty()).then_some(PeerClient {
        http,
        bases,
        ticket: peer.ticket,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn peers_outside_the_local_network_are_dropped() {
        let peer = |address: &str| LanPeer {
            addresses: vec![address.to_owned()],
            port: 47_630,
            fingerprint: "ab".repeat(32),
            ticket: "ticket".to_owned(),
            expires_at: 0,
        };
        assert!(peer_client(peer("8.8.8.8")).is_none());
        let found = peer_client(peer("192.168.1.20")).unwrap();
        assert_eq!(found.bases, ["https://192.168.1.20:47630"]);
    }

    #[test]
    fn tickets_are_kept_by_hash() {
        assert_eq!(ticket_hash("a").len(), 64);
        assert_ne!(ticket_hash("a"), ticket_hash("b"));
    }
}
