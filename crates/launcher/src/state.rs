//! State shared by every Tauri command.

use std::collections::HashMap;
use std::path::PathBuf;
use std::sync::atomic::AtomicBool;
use std::sync::{Mutex, RwLock};
use std::time::Duration;

use patina_search::SearchIndex;
use sqlx::SqlitePool;

const HTTP_TIMEOUT: Duration = Duration::from_secs(20);
const HTTP_CONNECT_TIMEOUT: Duration = Duration::from_secs(8);

/// Folders the launcher owns, all under the OS data folder.
#[derive(Debug, Clone)]
pub struct AppPaths {
    pub data_dir: PathBuf,
    /// `.patina` data of games whose files a store client manages.
    pub games_dir: PathBuf,
    /// One Wine or Proton prefix per game.
    pub prefixes_dir: PathBuf,
    /// Proton and Wine builds Patina downloaded.
    pub runners_dir: PathBuf,
}

impl AppPaths {
    pub fn new(data_dir: PathBuf) -> Self {
        Self {
            games_dir: data_dir.join("games"),
            prefixes_dir: data_dir.join("prefixes"),
            runners_dir: data_dir.join("runners"),
            data_dir,
        }
    }

    pub fn create_all(&self) -> std::io::Result<()> {
        for dir in [
            &self.data_dir,
            &self.games_dir,
            &self.prefixes_dir,
            &self.runners_dir,
        ] {
            std::fs::create_dir_all(dir)?;
        }
        Ok(())
    }

    /// Where the `.patina` folder of a store-managed game lives.
    pub fn game_metadata_dir(&self, game_id: &str) -> PathBuf {
        self.games_dir
            .join(game_id)
            .join(patina_core::manifest::MANIFEST_DIR)
    }
}

#[derive(Debug, Clone)]
pub struct RunningGame {
    pub started_at: i64,
    pub process_id: Option<u32>,
    /// The folder Patina watches when the game was not its child process.
    pub folder: Option<std::path::PathBuf>,
    /// Started in an emulator, so the controller quit combo applies.
    pub is_emulated: bool,
    /// False while tracking is paused: no playtime, presence or activity.
    pub is_tracked: bool,
    /// Game night: the profiles seated on a controller when the game
    /// started, whose playtime is recorded although `is_tracked` is false.
    pub seated_profiles: Vec<String>,
    /// Patina placed cheats for this run, so it earns no XP.
    pub has_cheats: bool,
    /// The controller combos for this run.
    pub combos: patina_core::controller::HotkeyCombos,
    /// The emulator answers the quit combo itself (PCSX2's own hotkey), so
    /// Patina gives it time to save before ending it.
    pub quits_on_combo: bool,
}

pub struct AppState {
    pub pool: SqlitePool,
    pub search: std::sync::Arc<SearchIndex>,
    pub http: reqwest::Client,
    pub paths: AppPaths,
    pub profile_id: RwLock<String>,
    pub running: Mutex<HashMap<String, RunningGame>>,
    /// Mirrors the setting, read by the window close handler, which cannot wait on the database.
    pub close_to_tray: AtomicBool,
    /// Held while a library import runs, so two never overlap.
    pub import_lock: tokio::sync::Mutex<()>,
    /// Held by the background pass (artwork, identification, metadata).
    pub background_lock: tokio::sync::Mutex<()>,
    pub pin_attempts: Mutex<crate::profiles::PinAttempts>,
    /// Held while the store's lists are read for Discover.
    pub catalog_lock: tokio::sync::Mutex<()>,
    pub store: crate::store_reader::StoreControl,
    /// The library as the UI last heard of it.
    pub library_watch: crate::library_watch::LibraryWatch,
    pub downloads: crate::downloads::DownloadControl,
    pub app_update: crate::self_update::UpdateControl,
    pub restart_gate: crate::restart_gate::RestartGate,
    /// A Depot link opened before the UI was listening.
    pub pending_depot_link: Mutex<Option<String>>,
    /// A Discord sign-in this launcher started, waiting for the browser.
    pub discord_login: crate::discord_login::PendingLogin,
    pub notifications: crate::notifications::Feed,
    /// Wakes the live connection when the link or the profile changes.
    pub live_restart: tokio::sync::Notify,
    /// Held while the Depot catalog syncs, so two never overlap.
    pub depot_sync_lock: tokio::sync::Mutex<()>,
    /// A sync is waiting for the lock: later requests join it.
    pub depot_sync_queued: AtomicBool,
    pub saves: crate::saves::SaveControl,
    pub lan: crate::lan_share::LanControl,
    pub big_picture: crate::big_picture::BigPictureControl,
    pub social: crate::social::SocialControl,
    pub clips: crate::clips::ClipControl,
    pub discord: crate::discord::DiscordControl,
    pub combos: crate::combos::ComboControl,
    pub remap: crate::remap::RemapControl,
}

impl AppState {
    pub fn profile_id(&self) -> String {
        self.profile_id
            .read()
            .expect("profile lock is never poisoned")
            .clone()
    }

    /// Reads the store for the person looking at it.
    pub fn store_reader(&self) -> crate::store_reader::StoreReader<'_> {
        crate::store_reader::StoreReader {
            pool: &self.pool,
            http: &self.http,
            control: &self.store,
            asker: crate::store_gate::Asker::Person,
        }
    }

    pub fn is_running(&self, game_id: &str) -> bool {
        self.running
            .lock()
            .expect("running lock is never poisoned")
            .contains_key(game_id)
    }
}

pub fn http_client() -> reqwest::Client {
    reqwest::Client::builder()
        .user_agent(concat!("Patina/", env!("CARGO_PKG_VERSION")))
        .timeout(HTTP_TIMEOUT)
        .connect_timeout(HTTP_CONNECT_TIMEOUT)
        .build()
        .expect("the HTTP client configuration is valid")
}
