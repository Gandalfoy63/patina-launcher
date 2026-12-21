//! Installed plugins (`crates/plugins`): installing from a folder, the
//! person's approval of what a plugin may reach, and running library
//! sources and metadata providers. A plugin runs only when it is enabled,
//! the permissions it declares are the ones approved, and its component is
//! the one installed.

use std::path::{Path, PathBuf};
use std::sync::{Arc, OnceLock};
use std::time::Duration;

use patina_core::game::Store;
use patina_core::manifest::COVER_FILE;
use patina_core::platform::Platform;
use patina_importers::{ImportedGame, LaunchTarget};
use patina_plugins::{
    COMPONENT_FILE, Fetcher, HttpRequest, HttpResponse, Limits, MANIFEST_FILE, Manifest, Method,
    Permissions, Plugin, PluginGame, PluginKind, PluginMetadata, Runtime,
};
use serde::Serialize;
use ts_rs::TS;

use crate::db::now_seconds;
use crate::error::{CommandError, CommandResult, ErrorCode};
use crate::state::AppState;

const PLUGINS_DIR: &str = "plugins";
const MAX_MANIFEST_BYTES: u64 = 64 * 1024;
const MAX_COMPONENT_BYTES: u64 = 50 * 1024 * 1024;
const FETCH_TIMEOUT: Duration = Duration::from_secs(15);
const MAX_GAMES_PER_PLUGIN: usize = 50_000;
const MAX_GAME_ID_LENGTH: usize = 128;
const MAX_TITLE_LENGTH: usize = 300;
const MAX_ERROR_LENGTH: usize = 500;
const MAX_COVER_BYTES: u64 = 20 * 1024 * 1024;

/// A plugin as the settings page shows it.
#[derive(Debug, Clone, Serialize, TS)]
#[ts(export)]
pub struct PluginInfo {
    pub id: String,
    pub name: String,
    pub version: String,
    #[ts(type = "\"library-source\" | \"metadata-provider\"")]
    pub kind: String,
    pub description: String,
    pub hosts: Vec<String>,
    pub launch_schemes: Vec<String>,
    pub is_enabled: bool,
    /// Never approved, or an update asks for more than was approved.
    pub needs_approval: bool,
    pub last_error: Option<String>,
}

struct PluginRow {
    id: String,
    name: String,
    version: String,
    kind: String,
    description: String,
    permissions: String,
    approved_permissions: Option<String>,
    is_enabled: i64,
    component_sha256: String,
    last_error: Option<String>,
}

impl PluginRow {
    fn permissions(&self) -> Permissions {
        serde_json::from_str(&self.permissions).unwrap_or_default()
    }

    fn is_approved(&self) -> bool {
        self.approved_permissions.as_deref() == Some(self.permissions.as_str())
    }

    fn info(&self) -> PluginInfo {
        let permissions = self.permissions();
        PluginInfo {
            id: self.id.clone(),
            name: self.name.clone(),
            version: self.version.clone(),
            kind: self.kind.clone(),
            description: self.description.clone(),
            hosts: permissions.hosts,
            launch_schemes: permissions.launch_schemes,
            is_enabled: self.is_enabled != 0,
            needs_approval: !self.is_approved(),
            last_error: self.last_error.clone(),
        }
    }
}

fn runtime() -> CommandResult<Arc<Runtime>> {
    static RUNTIME: OnceLock<Arc<Runtime>> = OnceLock::new();
    if let Some(runtime) = RUNTIME.get() {
        return Ok(Arc::clone(runtime));
    }
    let created = Arc::new(Runtime::new().map_err(plugin_error)?);
    Ok(Arc::clone(RUNTIME.get_or_init(|| created)))
}

fn plugin_error(error: patina_plugins::PluginError) -> CommandError {
    CommandError::new(ErrorCode::InvalidInput, error.to_string())
}

fn plugin_folder(state: &AppState, plugin_id: &str) -> PathBuf {
    state.paths.data_dir.join(PLUGINS_DIR).join(plugin_id)
}

async fn rows(state: &AppState) -> CommandResult<Vec<PluginRow>> {
    Ok(sqlx::query_as!(
        PluginRow,
        "SELECT id, name, version, kind, description, permissions, approved_permissions, is_enabled,
                component_sha256, last_error
         FROM plugins ORDER BY name"
    )
    .fetch_all(&state.pool)
    .await?)
}

async fn row(state: &AppState, plugin_id: &str) -> CommandResult<PluginRow> {
    sqlx::query_as!(
        PluginRow,
        "SELECT id, name, version, kind, description, permissions, approved_permissions, is_enabled,
                component_sha256, last_error
         FROM plugins WHERE id = ?",
        plugin_id
    )
    .fetch_optional(&state.pool)
    .await?
    .ok_or_else(|| CommandError::not_found("plugin"))
}

pub async fn list(state: &AppState) -> CommandResult<Vec<PluginInfo>> {
    Ok(rows(state).await?.iter().map(PluginRow::info).collect())
}

fn read_capped(path: &Path, max_bytes: u64) -> CommandResult<Vec<u8>> {
    let size = std::fs::metadata(path)?.len();
    if size > max_bytes {
        return Err(CommandError::new(
            ErrorCode::InvalidInput,
            "the plugin file is too big",
        ));
    }
    Ok(std::fs::read(path)?)
}

/// Installs or updates the plugin in `folder` (`plugin.json` and
/// `plugin.wasm`). It stays off until the person approves its permissions;
/// an update keeps the approval only when it asks for nothing new.
pub async fn install(state: &AppState, folder: &Path) -> CommandResult<PluginInfo> {
    let source = folder.to_path_buf();
    let (manifest, component) = tokio::task::spawn_blocking(move || -> CommandResult<_> {
        let manifest_text = read_capped(&source.join(MANIFEST_FILE), MAX_MANIFEST_BYTES)?;
        let manifest_text = String::from_utf8(manifest_text)
            .map_err(|_| CommandError::new(ErrorCode::InvalidInput, "plugin.json is not text"))?;
        let manifest = patina_plugins::manifest::parse(&manifest_text).map_err(plugin_error)?;
        let component = read_capped(&source.join(COMPONENT_FILE), MAX_COMPONENT_BYTES)?;
        // Compiling checks it is a component of the kind it claims.
        runtime()?
            .compile(manifest.clone(), &component)
            .map_err(plugin_error)?;
        Ok((manifest, component))
    })
    .await??;

    let target = plugin_folder(state, &manifest.id);
    tokio::fs::create_dir_all(&target).await?;
    tokio::fs::write(target.join(COMPONENT_FILE), &component).await?;
    let manifest_json = serde_json::to_string_pretty(&manifest)
        .map_err(|error| CommandError::new(ErrorCode::Internal, error.to_string()))?;
    tokio::fs::write(target.join(MANIFEST_FILE), manifest_json).await?;

    let permissions = serde_json::to_string(&manifest.permissions)
        .map_err(|error| CommandError::new(ErrorCode::Internal, error.to_string()))?;
    let sha256 = crate::depot::sha256_hex(&component);
    let kind = manifest.kind.id();
    let now = now_seconds();
    // An update that asks for other permissions loses the approval and is
    // turned off until the person looks again.
    sqlx::query!(
        "INSERT INTO plugins (id, name, version, kind, description, permissions, component_sha256, installed_at)
         VALUES (?, ?, ?, ?, ?, ?, ?, ?)
         ON CONFLICT (id) DO UPDATE SET
             name = excluded.name, version = excluded.version, kind = excluded.kind,
             description = excluded.description, permissions = excluded.permissions,
             component_sha256 = excluded.component_sha256, installed_at = excluded.installed_at,
             last_error = NULL,
             is_enabled = CASE WHEN plugins.approved_permissions = excluded.permissions
                               AND plugins.kind = excluded.kind THEN plugins.is_enabled ELSE 0 END,
             approved_permissions = CASE WHEN plugins.approved_permissions = excluded.permissions
                               AND plugins.kind = excluded.kind THEN plugins.approved_permissions ELSE NULL END",
        manifest.id,
        manifest.name,
        manifest.version,
        kind,
        manifest.description,
        permissions,
        sha256,
        now
    )
    .execute(&state.pool)
    .await?;
    tracing::info!(plugin = %manifest.id, "plugin installed");
    Ok(row(state, &manifest.id).await?.info())
}

/// The person approves what the plugin declares, and it is turned on.
pub async fn approve(state: &AppState, plugin_id: &str) -> CommandResult<()> {
    let plugin = row(state, plugin_id).await?;
    sqlx::query!(
        "UPDATE plugins SET approved_permissions = permissions, is_enabled = 1 WHERE id = ?",
        plugin.id
    )
    .execute(&state.pool)
    .await?;
    Ok(())
}

pub async fn set_enabled(state: &AppState, plugin_id: &str, is_enabled: bool) -> CommandResult<()> {
    let plugin = row(state, plugin_id).await?;
    if is_enabled && !plugin.is_approved() {
        return Err(CommandError::new(
            ErrorCode::InvalidInput,
            "approve the plugin's permissions first",
        ));
    }
    let value = i64::from(is_enabled);
    sqlx::query!(
        "UPDATE plugins SET is_enabled = ? WHERE id = ?",
        value,
        plugin.id
    )
    .execute(&state.pool)
    .await?;
    if !is_enabled {
        forget_games(state, &plugin).await?;
    }
    Ok(())
}

pub async fn remove(state: &AppState, plugin_id: &str) -> CommandResult<()> {
    let plugin = row(state, plugin_id).await?;
    forget_games(state, &plugin).await?;
    sqlx::query!("DELETE FROM plugins WHERE id = ?", plugin.id)
        .execute(&state.pool)
        .await?;
    let folder = plugin_folder(state, &plugin.id);
    if folder.exists() {
        tokio::fs::remove_dir_all(folder).await?;
    }
    Ok(())
}

/// A library source's games stop being playable when it stops running.
async fn forget_games(state: &AppState, plugin: &PluginRow) -> CommandResult<()> {
    if plugin.kind == PluginKind::LibrarySource.id() {
        crate::library::merge_scan(
            &state.pool,
            Store::Plugin,
            crate::library::Scope::Plugin(&plugin.id),
            &[],
        )
        .await?;
    }
    Ok(())
}

async fn record_error(state: &AppState, plugin_id: &str, error: Option<String>) {
    let error = error.map(|error| error.chars().take(MAX_ERROR_LENGTH).collect::<String>());
    if let Err(failure) = sqlx::query!(
        "UPDATE plugins SET last_error = ? WHERE id = ?",
        error,
        plugin_id
    )
    .execute(&state.pool)
    .await
    {
        tracing::warn!(error = %failure, "could not record a plugin error");
    }
}

/// An enabled, approved plugin, compiled and ready to call.
#[derive(Clone)]
pub struct Loaded {
    pub plugin: Plugin,
    pub permissions: Permissions,
}

impl Loaded {
    pub fn id(&self) -> &str {
        &self.plugin.manifest().id
    }

    pub fn name(&self) -> &str {
        &self.plugin.manifest().name
    }
}

/// Every enabled, approved plugin of `kind`, compiled. A plugin whose files
/// changed since it was installed is skipped with an error.
pub async fn load(state: &AppState, kind: PluginKind) -> CommandResult<Vec<Loaded>> {
    let mut loaded = Vec::new();
    for plugin in rows(state).await? {
        if plugin.kind != kind.id() || plugin.is_enabled == 0 || !plugin.is_approved() {
            continue;
        }
        let folder = plugin_folder(state, &plugin.id);
        let expected = plugin.component_sha256.clone();
        let compiled = tokio::task::spawn_blocking(move || -> CommandResult<Loaded> {
            let manifest_text = read_capped(&folder.join(MANIFEST_FILE), MAX_MANIFEST_BYTES)?;
            let manifest: Manifest =
                patina_plugins::manifest::parse(&String::from_utf8_lossy(&manifest_text))
                    .map_err(plugin_error)?;
            let component = read_capped(&folder.join(COMPONENT_FILE), MAX_COMPONENT_BYTES)?;
            if crate::depot::sha256_hex(&component) != expected {
                return Err(CommandError::new(
                    ErrorCode::InvalidInput,
                    "the plugin's files changed since it was installed",
                ));
            }
            let permissions = manifest.permissions.clone();
            let plugin = runtime()?
                .compile(manifest, &component)
                .map_err(plugin_error)?;
            Ok(Loaded {
                plugin,
                permissions,
            })
        })
        .await?;
        match compiled {
            // The approval covers what the database recorded at install.
            Ok(ready) if ready.permissions == plugin.permissions() => loaded.push(ready),
            Ok(_) => {
                record_error(
                    state,
                    &plugin.id,
                    Some("plugin.json changed since it was installed".to_owned()),
                )
                .await
            }
            Err(error) => record_error(state, &plugin.id, Some(error.to_string())).await,
        }
    }
    Ok(loaded)
}

/// Makes a plugin's requests with the launcher's HTTP client, from the
/// blocking thread the plugin runs on.
struct HostFetcher {
    http: reqwest::Client,
    runtime: tokio::runtime::Handle,
}

impl Fetcher for HostFetcher {
    fn fetch(&mut self, request: HttpRequest, max_bytes: usize) -> Result<HttpResponse, String> {
        let http = self.http.clone();
        self.runtime.block_on(async move {
            let method = match request.method {
                Method::Get => reqwest::Method::GET,
                Method::Post => reqwest::Method::POST,
            };
            let mut builder = http.request(method, request.url).timeout(FETCH_TIMEOUT);
            for (name, value) in request.headers {
                builder = builder.header(name, value);
            }
            if let Some(body) = request.body {
                builder = builder.body(body);
            }
            let mut response = builder
                .send()
                .await
                .map_err(|error| error.without_url().to_string())?;
            let status = response.status().as_u16();
            let mut body = Vec::new();
            while let Some(chunk) = response
                .chunk()
                .await
                .map_err(|error| error.without_url().to_string())?
            {
                if body.len() + chunk.len() > max_bytes {
                    return Err("the response is too big".to_owned());
                }
                body.extend_from_slice(&chunk);
            }
            Ok(HttpResponse { status, body })
        })
    }
}

fn fetcher(state: &AppState) -> Box<dyn Fetcher> {
    Box::new(HostFetcher {
        http: state.http.clone(),
        runtime: tokio::runtime::Handle::current(),
    })
}

fn is_clean_text(text: &str, max_length: usize) -> bool {
    !text.trim().is_empty()
        && text.chars().count() <= max_length
        && !text.chars().any(char::is_control)
}

/// A plugin's game as a library entry; `None` when it is malformed.
fn imported_game(plugin_id: &str, game: &PluginGame) -> Option<ImportedGame> {
    if !is_clean_text(&game.id, MAX_GAME_ID_LENGTH) || !is_clean_text(&game.title, MAX_TITLE_LENGTH)
    {
        return None;
    }
    let platform = Platform::from_folder(&game.platform)?;
    let mut imported = ImportedGame::pc(
        Store::Plugin,
        format!("{plugin_id}:{}", game.id),
        game.title.trim(),
    );
    imported.platform = platform;
    imported.is_installed = game.is_installed && game.launch_uri.is_some();
    imported.playtime_minutes = game.playtime_minutes;
    imported.launch = game.launch_uri.clone().map(LaunchTarget::Uri);
    Some(imported)
}

/// One library source's scan, ready for the import.
pub struct LibraryScan {
    pub plugin_id: String,
    pub name: String,
    pub games: Result<Vec<ImportedGame>, String>,
    /// Cover addresses by external id, already limited to approved hosts.
    pub covers: Vec<(String, String)>,
}

/// Runs every library source plugin.
pub async fn scan_libraries(state: &AppState) -> CommandResult<Vec<LibraryScan>> {
    let mut scans = Vec::new();
    for loaded in load(state, PluginKind::LibrarySource).await? {
        let runtime = runtime()?;
        let fetcher = fetcher(state);
        let call = loaded.clone();
        let listed = tokio::task::spawn_blocking(move || {
            runtime.list_games(&call.plugin, &call.permissions, fetcher, Limits::default())
        })
        .await?;
        let plugin_id = loaded.id().to_owned();
        let scan = match listed {
            Ok(games) => {
                record_error(state, &plugin_id, None).await;
                let covers = games
                    .iter()
                    .filter_map(|game| {
                        Some((format!("{plugin_id}:{}", game.id), game.cover_url.clone()?))
                    })
                    .collect();
                let games = games
                    .iter()
                    .take(MAX_GAMES_PER_PLUGIN)
                    .filter_map(|game| imported_game(&plugin_id, game))
                    .collect();
                LibraryScan {
                    plugin_id,
                    name: loaded.name().to_owned(),
                    games: Ok(games),
                    covers,
                }
            }
            Err(error) => {
                record_error(state, &plugin_id, Some(error.to_string())).await;
                LibraryScan {
                    plugin_id,
                    name: loaded.name().to_owned(),
                    games: Err(error.to_string()),
                    covers: Vec::new(),
                }
            }
        };
        scans.push(scan);
    }
    Ok(scans)
}

/// Downloads the covers a library source gave for games that have none.
/// The addresses are on the plugin's approved hosts.
pub async fn fetch_covers(state: &AppState, covers: &[(String, String)]) -> CommandResult<()> {
    for (external_id, url) in covers {
        let Some(game) = sqlx::query!(
            "SELECT g.id AS \"id!\", g.cover_path FROM games g
             JOIN game_sources s ON s.game_id = g.id
             WHERE s.store = 'plugin' AND s.external_id = ?",
            external_id
        )
        .fetch_optional(&state.pool)
        .await?
        else {
            continue;
        };
        if game.cover_path.is_some() {
            continue;
        }
        let target = state.paths.game_metadata_dir(&game.id).join(COVER_FILE);
        if let Some(folder) = target.parent() {
            tokio::fs::create_dir_all(folder).await?;
        }
        match crate::http::download_to(&state.http, url, &target, MAX_COVER_BYTES, |_, _| {}).await
        {
            Ok(true) => {
                let path = target.display().to_string();
                crate::library::fill_artwork(&state.pool, &game.id, Some(path), None, None, None)
                    .await?;
            }
            Ok(false) => {}
            Err(error) => tracing::debug!(?error, "a plugin cover could not be downloaded"),
        }
    }
    Ok(())
}

/// Asks each metadata provider in turn; the first answer wins.
pub async fn lookup(
    state: &AppState,
    providers: &[Loaded],
    title: &str,
    platform: &str,
) -> CommandResult<Option<PluginMetadata>> {
    for provider in providers {
        let runtime = runtime()?;
        let fetcher = fetcher(state);
        let call = provider.clone();
        let (title, platform) = (title.to_owned(), platform.to_owned());
        let found = tokio::task::spawn_blocking(move || {
            runtime.lookup(
                &call.plugin,
                &call.permissions,
                fetcher,
                Limits::default(),
                &title,
                &platform,
            )
        })
        .await?;
        match found {
            Ok(Some(metadata)) => return Ok(Some(metadata)),
            Ok(None) => {}
            Err(error) => record_error(state, provider.id(), Some(error.to_string())).await,
        }
    }
    Ok(None)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn plugin_game(id: &str, title: &str, platform: &str) -> PluginGame {
        PluginGame {
            id: id.to_owned(),
            title: title.to_owned(),
            platform: platform.to_owned(),
            launch_uri: Some("steam://run/620".to_owned()),
            is_installed: true,
            playtime_minutes: 5,
            cover_url: None,
        }
    }

    #[test]
    fn plugin_games_get_namespaced_ids() {
        let game = imported_game("demo", &plugin_game("620", "Portal 2", "pc")).unwrap();
        assert_eq!(game.store, Store::Plugin);
        assert_eq!(game.external_id, "demo:620");
        assert!(game.is_installed);
        assert_eq!(
            game.launch,
            Some(LaunchTarget::Uri("steam://run/620".to_owned()))
        );
    }

    #[test]
    fn malformed_plugin_games_are_dropped() {
        assert!(imported_game("demo", &plugin_game("", "Portal 2", "pc")).is_none());
        assert!(imported_game("demo", &plugin_game("1", "Bad\u{7}title", "pc")).is_none());
        assert!(imported_game("demo", &plugin_game("1", "Portal 2", "toaster")).is_none());
    }

    #[test]
    fn games_without_a_launch_address_are_not_installed() {
        let mut game = plugin_game("1", "Portal 2", "pc");
        game.launch_uri = None;
        assert!(!imported_game("demo", &game).unwrap().is_installed);
    }
}
