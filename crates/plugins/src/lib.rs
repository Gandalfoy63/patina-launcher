//! Runs Patina plugins: WebAssembly components built for the `patina:plugin`
//! WIT package (`wit/plugin.wit`), one of two kinds, a library source or a
//! metadata provider.
//!
//! The sandbox: WASI with no folders, no environment and no sockets, so a
//! plugin reads no file and opens no connection; the network only through
//! `host.fetch`, HTTPS to the hosts the person approved; fuel caps CPU time
//! and a limiter caps memory, per call. Compiling and running are CPU work:
//! callers run them on a blocking thread.

pub mod manifest;

use url::Url;
use wasmtime::component::{Component, HasSelf, Linker, ResourceTable};
use wasmtime::{Config, Engine, Store, StoreLimits, StoreLimitsBuilder, Trap};
use wasmtime_wasi::{WasiCtx, WasiCtxView, WasiView};

pub use manifest::{API_VERSION, Manifest, Permissions, PluginKind};

pub const MANIFEST_FILE: &str = "plugin.json";
pub const COMPONENT_FILE: &str = "plugin.wasm";
const MAX_LOG_CHARACTERS: usize = 1000;

mod library_bindings {
    wasmtime::component::bindgen!({
        path: "wit",
        world: "library-source-plugin",
    });
}

mod metadata_bindings {
    wasmtime::component::bindgen!({
        path: "wit",
        world: "metadata-provider-plugin",
    });
}

#[derive(Debug, thiserror::Error)]
pub enum PluginError {
    #[error("plugin.json: {0}")]
    InvalidManifest(String),
    #[error("the plugin is not a Patina plugin of its kind: {0}")]
    NotAPlugin(String),
    #[error("the plugin used more time than it may")]
    TooSlow,
    #[error("the plugin stopped: {0}")]
    Crashed(String),
    /// The plugin ran and reported an error of its own.
    #[error("the plugin failed: {0}")]
    Failed(String),
}

/// What one call may use.
#[derive(Debug, Clone, Copy)]
pub struct Limits {
    /// Roughly one unit per WebAssembly instruction.
    pub fuel: u64,
    pub memory_bytes: usize,
    pub max_fetches: u32,
    pub max_response_bytes: usize,
}

impl Default for Limits {
    fn default() -> Self {
        Self {
            fuel: 20_000_000_000,
            memory_bytes: 128 * 1024 * 1024,
            max_fetches: 64,
            max_response_bytes: 8 * 1024 * 1024,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Method {
    Get,
    Post,
}

/// A request the plugin made that passed the permission check.
#[derive(Debug, Clone)]
pub struct HttpRequest {
    pub method: Method,
    pub url: Url,
    pub headers: Vec<(String, String)>,
    pub body: Option<Vec<u8>>,
}

#[derive(Debug, Clone)]
pub struct HttpResponse {
    pub status: u16,
    pub body: Vec<u8>,
}

/// Makes the requests plugins ask for: the launcher's HTTP client, with its
/// timeout, in Patina; a stand-in in tests.
pub trait Fetcher: Send {
    /// At most `max_bytes` of body; more is an error.
    fn fetch(&mut self, request: HttpRequest, max_bytes: usize) -> Result<HttpResponse, String>;
}

/// A game from a library source plugin.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PluginGame {
    pub id: String,
    pub title: String,
    pub platform: String,
    pub launch_uri: Option<String>,
    pub is_installed: bool,
    pub playtime_minutes: u64,
    pub cover_url: Option<String>,
}

/// Details from a metadata provider plugin.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct PluginMetadata {
    pub description: Option<String>,
    pub developer: Option<String>,
    pub publisher: Option<String>,
    pub release_year: Option<i32>,
    pub genres: Vec<String>,
    pub cover_url: Option<String>,
    pub hero_url: Option<String>,
}

struct State {
    plugin_id: String,
    wasi: WasiCtx,
    table: ResourceTable,
    limits: StoreLimits,
    permissions: Permissions,
    fetcher: Box<dyn Fetcher>,
    fetches: u32,
    call_limits: Limits,
}

impl WasiView for State {
    fn ctx(&mut self) -> WasiCtxView<'_> {
        WasiCtxView {
            ctx: &mut self.wasi,
            table: &mut self.table,
        }
    }
}

impl State {
    fn fetch(
        &mut self,
        method: &str,
        url: &str,
        headers: Vec<(String, String)>,
        body: Option<Vec<u8>>,
    ) -> Result<HttpResponse, String> {
        if self.fetches >= self.call_limits.max_fetches {
            return Err("too many requests in one call".to_owned());
        }
        self.fetches += 1;
        let method = match method {
            "GET" => Method::Get,
            "POST" => Method::Post,
            _ => return Err("only GET and POST are allowed".to_owned()),
        };
        let url = Url::parse(url).map_err(|error| error.to_string())?;
        if !self.permissions.allows_url(&url) {
            return Err(format!(
                "{} is not a host this plugin may reach",
                url.host_str().unwrap_or("this address")
            ));
        }
        let request = HttpRequest {
            method,
            url,
            headers,
            body,
        };
        self.fetcher
            .fetch(request, self.call_limits.max_response_bytes)
    }

    fn log(&self, message: &str) {
        let message: String = message.chars().take(MAX_LOG_CHARACTERS).collect();
        tracing::info!(plugin = %self.plugin_id, %message, "plugin log");
    }
}

impl library_bindings::patina::plugin::host::Host for State {
    fn fetch(
        &mut self,
        request: library_bindings::patina::plugin::host::Request,
    ) -> Result<library_bindings::patina::plugin::host::Response, String> {
        let headers = request
            .headers
            .into_iter()
            .map(|header| (header.name, header.value))
            .collect();
        let response = State::fetch(self, &request.method, &request.url, headers, request.body)?;
        Ok(library_bindings::patina::plugin::host::Response {
            status: response.status,
            body: response.body,
        })
    }

    fn log(&mut self, message: String) {
        State::log(self, &message);
    }
}

impl library_bindings::patina::plugin::types::Host for State {}

impl metadata_bindings::patina::plugin::host::Host for State {
    fn fetch(
        &mut self,
        request: metadata_bindings::patina::plugin::host::Request,
    ) -> Result<metadata_bindings::patina::plugin::host::Response, String> {
        let headers = request
            .headers
            .into_iter()
            .map(|header| (header.name, header.value))
            .collect();
        let response = State::fetch(self, &request.method, &request.url, headers, request.body)?;
        Ok(metadata_bindings::patina::plugin::host::Response {
            status: response.status,
            body: response.body,
        })
    }

    fn log(&mut self, message: String) {
        State::log(self, &message);
    }
}

impl metadata_bindings::patina::plugin::types::Host for State {}

fn crashed(error: wasmtime::Error) -> PluginError {
    if error.downcast_ref::<Trap>() == Some(&Trap::OutOfFuel) {
        return PluginError::TooSlow;
    }
    PluginError::Crashed(error.to_string())
}

/// Compiles plugins; one per launcher.
pub struct Runtime {
    engine: Engine,
}

/// A compiled plugin with what it may do.
#[derive(Clone)]
pub struct Plugin {
    manifest: Manifest,
    component: Component,
}

impl Plugin {
    pub fn manifest(&self) -> &Manifest {
        &self.manifest
    }
}

impl Runtime {
    pub fn new() -> Result<Self, PluginError> {
        let mut config = Config::new();
        config.consume_fuel(true);
        let engine =
            Engine::new(&config).map_err(|error| PluginError::Crashed(error.to_string()))?;
        Ok(Self { engine })
    }

    /// Compiles `bytes` and checks it is a component of the manifest's kind.
    pub fn compile(&self, manifest: Manifest, bytes: &[u8]) -> Result<Plugin, PluginError> {
        let component = Component::new(&self.engine, bytes)
            .map_err(|error| PluginError::NotAPlugin(error.to_string()))?;
        let plugin = Plugin {
            manifest,
            component,
        };
        // Linking checks the imports and the exports of the plugin's world.
        match plugin.manifest.kind {
            PluginKind::LibrarySource => {
                let linker = self.library_linker()?;
                linker
                    .instantiate_pre(&plugin.component)
                    .and_then(library_bindings::LibrarySourcePluginPre::new)
                    .map_err(|error| PluginError::NotAPlugin(error.to_string()))?;
            }
            PluginKind::MetadataProvider => {
                let linker = self.metadata_linker()?;
                linker
                    .instantiate_pre(&plugin.component)
                    .and_then(metadata_bindings::MetadataProviderPluginPre::new)
                    .map_err(|error| PluginError::NotAPlugin(error.to_string()))?;
            }
        }
        Ok(plugin)
    }

    fn store(
        &self,
        plugin: &Plugin,
        permissions: Permissions,
        fetcher: Box<dyn Fetcher>,
        limits: Limits,
    ) -> Result<Store<State>, PluginError> {
        // No folders, environment, arguments or addresses: WASI's defaults,
        // with sockets turned off as well.
        let wasi = WasiCtx::builder()
            .allow_tcp(false)
            .allow_udp(false)
            .allow_ip_name_lookup(false)
            .build();
        let state = State {
            plugin_id: plugin.manifest.id.clone(),
            wasi,
            table: ResourceTable::new(),
            limits: StoreLimitsBuilder::new()
                .memory_size(limits.memory_bytes)
                .build(),
            permissions,
            fetcher,
            fetches: 0,
            call_limits: limits,
        };
        let mut store = Store::new(&self.engine, state);
        store.limiter(|state| &mut state.limits);
        store.set_fuel(limits.fuel).map_err(crashed)?;
        Ok(store)
    }

    fn library_linker(&self) -> Result<Linker<State>, PluginError> {
        let mut linker = Linker::new(&self.engine);
        wasmtime_wasi::p2::add_to_linker_sync(&mut linker).map_err(crashed)?;
        library_bindings::LibrarySourcePlugin::add_to_linker::<_, HasSelf<_>>(
            &mut linker,
            |state| state,
        )
        .map_err(crashed)?;
        Ok(linker)
    }

    fn metadata_linker(&self) -> Result<Linker<State>, PluginError> {
        let mut linker = Linker::new(&self.engine);
        wasmtime_wasi::p2::add_to_linker_sync(&mut linker).map_err(crashed)?;
        metadata_bindings::MetadataProviderPlugin::add_to_linker::<_, HasSelf<_>>(
            &mut linker,
            |state| state,
        )
        .map_err(crashed)?;
        Ok(linker)
    }

    /// The games a library source plugin lists. Launch addresses with a
    /// scheme the person did not approve are dropped.
    pub fn list_games(
        &self,
        plugin: &Plugin,
        permissions: &Permissions,
        fetcher: Box<dyn Fetcher>,
        limits: Limits,
    ) -> Result<Vec<PluginGame>, PluginError> {
        if plugin.manifest.kind != PluginKind::LibrarySource {
            return Err(PluginError::NotAPlugin("not a library source".to_owned()));
        }
        let mut store = self.store(plugin, permissions.clone(), fetcher, limits)?;
        let linker = self.library_linker()?;
        let bindings = library_bindings::LibrarySourcePlugin::instantiate(
            &mut store,
            &plugin.component,
            &linker,
        )
        .map_err(crashed)?;
        let games = bindings
            .patina_plugin_library_source()
            .call_list_games(&mut store)
            .map_err(crashed)?
            .map_err(PluginError::Failed)?;
        Ok(games
            .into_iter()
            .map(|game| PluginGame {
                launch_uri: game.launch_uri.filter(|uri| permissions.allows_launch(uri)),
                cover_url: game
                    .cover_url
                    .filter(|url| is_allowed_picture(permissions, url)),
                id: game.id,
                title: game.title,
                platform: game.platform,
                is_installed: game.is_installed,
                playtime_minutes: game.playtime_minutes,
            })
            .collect())
    }

    /// What a metadata provider plugin knows about a game.
    pub fn lookup(
        &self,
        plugin: &Plugin,
        permissions: &Permissions,
        fetcher: Box<dyn Fetcher>,
        limits: Limits,
        title: &str,
        platform: &str,
    ) -> Result<Option<PluginMetadata>, PluginError> {
        if plugin.manifest.kind != PluginKind::MetadataProvider {
            return Err(PluginError::NotAPlugin(
                "not a metadata provider".to_owned(),
            ));
        }
        let mut store = self.store(plugin, permissions.clone(), fetcher, limits)?;
        let linker = self.metadata_linker()?;
        let bindings = metadata_bindings::MetadataProviderPlugin::instantiate(
            &mut store,
            &plugin.component,
            &linker,
        )
        .map_err(crashed)?;
        let found = bindings
            .patina_plugin_metadata_provider()
            .call_lookup(&mut store, title, platform)
            .map_err(crashed)?
            .map_err(PluginError::Failed)?;
        Ok(found.map(|metadata| PluginMetadata {
            description: metadata.description,
            developer: metadata.developer,
            publisher: metadata.publisher,
            release_year: metadata.release_year,
            genres: metadata.genres,
            cover_url: metadata
                .cover_url
                .filter(|url| is_allowed_picture(permissions, url)),
            hero_url: metadata
                .hero_url
                .filter(|url| is_allowed_picture(permissions, url)),
        }))
    }
}

/// Pictures are downloaded by Patina, so they follow the plugin's hosts too.
fn is_allowed_picture(permissions: &Permissions, url: &str) -> bool {
    Url::parse(url).is_ok_and(|url| permissions.allows_url(&url))
}
