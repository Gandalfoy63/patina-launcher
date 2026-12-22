//! Stream helpers (section 8.16): OBS WebSocket (protocol 5) switches to a
//! chosen scene when a game starts and back when it ends, and the current
//! game's name goes to a text file an OBS text source can read. The OBS
//! password lives in the system keyring.

use std::path::PathBuf;
use std::time::Duration;

use futures_util::{SinkExt, StreamExt};
use serde_json::{Value, json};
use sha2::{Digest, Sha256};
use tauri::{AppHandle, Manager};
use tokio_tungstenite::tungstenite::Message;

use crate::error::{CommandError, CommandResult, ErrorCode};
use crate::secrets::Secret;
use crate::state::AppState;

const TIMEOUT: Duration = Duration::from_secs(5);
const RPC_VERSION: u64 = 1;
const OP_HELLO: u64 = 0;
const OP_IDENTIFY: u64 = 1;
const OP_IDENTIFIED: u64 = 2;
const OP_REQUEST: u64 = 6;
const OP_REQUEST_RESPONSE: u64 = 7;
const NOW_PLAYING_FILE: &str = "now-playing.txt";
const MAX_MESSAGE_BYTES: usize = 1024 * 1024;

type Socket =
    tokio_tungstenite::WebSocketStream<tokio_tungstenite::MaybeTlsStream<tokio::net::TcpStream>>;

fn obs_error(detail: impl Into<String>) -> CommandError {
    CommandError::new(ErrorCode::Network, detail)
}

/// OBS's answer to its Hello challenge.
pub fn authentication(password: &str, salt: &str, challenge: &str) -> String {
    let secret = crate::encoding::base64_standard(&Sha256::digest(format!("{password}{salt}")));
    crate::encoding::base64_standard(&Sha256::digest(format!("{secret}{challenge}")))
}

/// Only `ws://` with a host: OBS WebSocket serves no TLS of its own.
fn checked_url(url: &str) -> CommandResult<String> {
    let parsed = reqwest::Url::parse(url.trim())
        .map_err(|_| CommandError::new(ErrorCode::InvalidInput, "the OBS address is not valid"))?;
    if parsed.scheme() != "ws" || parsed.host_str().is_none() {
        return Err(CommandError::new(
            ErrorCode::InvalidInput,
            "the OBS address must start with ws://",
        ));
    }
    Ok(parsed.into())
}

/// The OBS address, when OBS is on, and scene names that fit on one line.
pub fn check_settings(settings: &crate::settings::Settings) -> CommandResult<()> {
    if settings.obs_enabled {
        checked_url(&settings.obs_url)?;
    }
    let is_scene_ok = |scene: &str| {
        scene.chars().count() <= crate::settings::MAX_SCENE_NAME_CHARS
            && !scene.chars().any(char::is_control)
    };
    if !is_scene_ok(&settings.obs_game_scene) || !is_scene_ok(&settings.obs_idle_scene) {
        return Err(CommandError::new(
            ErrorCode::InvalidInput,
            "a scene name is too long",
        ));
    }
    Ok(())
}

async fn next_json(socket: &mut Socket) -> CommandResult<Value> {
    loop {
        let message = tokio::time::timeout(TIMEOUT, socket.next())
            .await
            .map_err(|_| obs_error("OBS did not answer in time"))?
            .ok_or_else(|| obs_error("OBS closed the connection"))?
            .map_err(|error| obs_error(error.to_string()))?;
        match message {
            Message::Text(text) if text.len() <= MAX_MESSAGE_BYTES => {
                return serde_json::from_str(&text)
                    .map_err(|_| obs_error("OBS sent something unexpected"));
            }
            Message::Close(_) => return Err(obs_error("OBS refused the connection or password")),
            _ => {}
        }
    }
}

async fn send_json(socket: &mut Socket, value: &Value) -> CommandResult<()> {
    tokio::time::timeout(TIMEOUT, socket.send(Message::text(value.to_string())))
        .await
        .map_err(|_| obs_error("OBS did not answer in time"))?
        .map_err(|error| obs_error(error.to_string()))
}

/// Connects and identifies, answering the password challenge when OBS asks.
async fn connect(url: &str, password: Option<&str>) -> CommandResult<Socket> {
    let url = checked_url(url)?;
    let (mut socket, _) = tokio::time::timeout(TIMEOUT, tokio_tungstenite::connect_async(url))
        .await
        .map_err(|_| obs_error("OBS did not answer in time"))?
        .map_err(|_| obs_error("OBS is not reachable; check that its WebSocket server is on"))?;
    let hello = next_json(&mut socket).await?;
    if hello["op"].as_u64() != Some(OP_HELLO) {
        return Err(obs_error("OBS sent something unexpected"));
    }
    let mut identify = json!({ "rpcVersion": RPC_VERSION, "eventSubscriptions": 0 });
    if let Some(challenge) = hello["d"].get("authentication") {
        let password = password.ok_or_else(|| {
            CommandError::new(
                ErrorCode::InvalidInput,
                "OBS asks for its WebSocket password",
            )
        })?;
        let salt = challenge["salt"].as_str().unwrap_or_default();
        let challenge = challenge["challenge"].as_str().unwrap_or_default();
        identify["authentication"] = json!(authentication(password, salt, challenge));
    }
    send_json(&mut socket, &json!({ "op": OP_IDENTIFY, "d": identify })).await?;
    let identified = next_json(&mut socket).await?;
    if identified["op"].as_u64() != Some(OP_IDENTIFIED) {
        return Err(obs_error("OBS refused the password"));
    }
    Ok(socket)
}

async fn request(socket: &mut Socket, kind: &str, data: Value) -> CommandResult<Value> {
    let id = uuid::Uuid::new_v4().to_string();
    let message = json!({
        "op": OP_REQUEST,
        "d": { "requestType": kind, "requestId": id, "requestData": data },
    });
    send_json(socket, &message).await?;
    loop {
        let answer = next_json(socket).await?;
        if answer["op"].as_u64() != Some(OP_REQUEST_RESPONSE) || answer["d"]["requestId"] != id {
            continue;
        }
        let status = &answer["d"]["requestStatus"];
        if status["result"].as_bool() != Some(true) {
            let comment = status["comment"].as_str().unwrap_or("the request failed");
            return Err(obs_error(format!("OBS: {comment}")));
        }
        return Ok(answer["d"]["responseData"].clone());
    }
}

async fn password() -> CommandResult<Option<String>> {
    tokio::task::spawn_blocking(|| crate::secrets::get(Secret::ObsPassword)).await?
}

/// The scenes OBS has, which also tests the address and password.
pub async fn scenes(state: &AppState) -> CommandResult<Vec<String>> {
    let settings = crate::db::load_settings(&state.pool).await?;
    let password = password().await?;
    let mut socket = connect(&settings.obs_url, password.as_deref()).await?;
    let answer = request(&mut socket, "GetSceneList", json!({})).await?;
    let _ = socket.close(None).await;
    let mut names: Vec<String> = answer["scenes"]
        .as_array()
        .map(|scenes| {
            scenes
                .iter()
                .filter_map(|scene| scene["sceneName"].as_str().map(str::to_owned))
                .collect()
        })
        .unwrap_or_default();
    names.sort();
    Ok(names)
}

async fn switch_scene(state: &AppState, scene: &str) -> CommandResult<()> {
    let settings = crate::db::load_settings(&state.pool).await?;
    let password = password().await?;
    let mut socket = connect(&settings.obs_url, password.as_deref()).await?;
    request(
        &mut socket,
        "SetCurrentProgramScene",
        json!({ "sceneName": scene }),
    )
    .await?;
    let _ = socket.close(None).await;
    Ok(())
}

pub fn now_playing_path(state: &AppState) -> PathBuf {
    state.paths.data_dir.join(NOW_PLAYING_FILE)
}

async fn on_session(app: &AppHandle, game_id: Option<&str>) -> CommandResult<()> {
    let state = app.state::<AppState>();
    let settings = crate::db::load_settings(&state.pool).await?;
    if settings.now_playing_file {
        let title = match game_id {
            Some(game_id) => sqlx::query_scalar!("SELECT title FROM games WHERE id = ?", game_id)
                .fetch_optional(&state.pool)
                .await?
                .unwrap_or_default(),
            None => String::new(),
        };
        tokio::fs::write(now_playing_path(&state), title).await?;
    }
    if !settings.obs_enabled {
        return Ok(());
    }
    let scene = if game_id.is_some() {
        &settings.obs_game_scene
    } else {
        &settings.obs_idle_scene
    };
    if scene.trim().is_empty() {
        return Ok(());
    }
    switch_scene(&state, scene).await
}

/// A game started: its scene and its name for overlays. Never blocks it.
pub fn game_started(app: &AppHandle, game_id: &str) {
    let (app, game_id) = (app.clone(), game_id.to_owned());
    tauri::async_runtime::spawn(async move {
        if let Err(error) = on_session(&app, Some(&game_id)).await {
            tracing::warn!(?error, "the stream helpers did not follow a game start");
        }
    });
}

pub fn game_stopped(app: &AppHandle) {
    let app = app.clone();
    tauri::async_runtime::spawn(async move {
        if let Err(error) = on_session(&app, None).await {
            tracing::warn!(?error, "the stream helpers did not follow a game end");
        }
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    /// OBS's side of the handshake, checking the password, then one request.
    async fn fake_obs(password: &'static str) -> String {
        let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let address = listener.local_addr().unwrap();
        tokio::spawn(async move {
            let (stream, _) = listener.accept().await.unwrap();
            let mut socket = tokio_tungstenite::accept_async(stream).await.unwrap();
            let hello = json!({ "op": 0, "d": { "rpcVersion": 1,
                "authentication": { "challenge": "+IxH4CnCiqpX1rM9scsNynZzbOe4KhDeYcTNS3PDaeY=",
                                    "salt": "lM1GncleQOaCu9lT1yeUZhFYnqhsLLP1G5lAGo3ixaI=" } } });
            socket.send(Message::text(hello.to_string())).await.unwrap();
            let Some(Ok(Message::Text(text))) = socket.next().await else {
                return;
            };
            let identify: Value = serde_json::from_str(&text).unwrap();
            let expected = authentication(
                password,
                "lM1GncleQOaCu9lT1yeUZhFYnqhsLLP1G5lAGo3ixaI=",
                "+IxH4CnCiqpX1rM9scsNynZzbOe4KhDeYcTNS3PDaeY=",
            );
            if identify["d"]["authentication"] != expected {
                let _ = socket.close(None).await;
                return;
            }
            let identified = json!({ "op": 2, "d": { "negotiatedRpcVersion": 1 } });
            socket
                .send(Message::text(identified.to_string()))
                .await
                .unwrap();
            let Some(Ok(Message::Text(text))) = socket.next().await else {
                return;
            };
            let request: Value = serde_json::from_str(&text).unwrap();
            let response = json!({ "op": 7, "d": {
                "requestType": request["d"]["requestType"],
                "requestId": request["d"]["requestId"],
                "requestStatus": { "result": true, "code": 100 },
                "responseData": { "scenes": [{ "sceneName": "Gaming" }, { "sceneName": "Break" }] }
            } });
            socket
                .send(Message::text(response.to_string()))
                .await
                .unwrap();
        });
        format!("ws://{address}")
    }

    #[tokio::test]
    async fn identifies_with_the_password_and_reads_scenes() {
        let url = fake_obs("supersecretpassword").await;
        let mut socket = connect(&url, Some("supersecretpassword")).await.unwrap();
        let answer = request(&mut socket, "GetSceneList", json!({}))
            .await
            .unwrap();
        assert_eq!(answer["scenes"][0]["sceneName"], "Gaming");

        let url = fake_obs("supersecretpassword").await;
        assert!(connect(&url, Some("wrong")).await.is_err());
        let url = fake_obs("supersecretpassword").await;
        assert!(connect(&url, None).await.is_err());
    }

    #[test]
    fn only_plain_websocket_addresses() {
        assert!(checked_url("ws://127.0.0.1:4455").is_ok());
        assert!(checked_url("http://127.0.0.1:4455").is_err());
        assert!(checked_url("wss://obs.example.org").is_err());
    }
}
