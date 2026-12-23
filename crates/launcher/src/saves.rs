//! PC save backup and sync. After a session, the game's save files (found
//! through Ludusavi's manifest) are snapshotted here and, with a Depot,
//! uploaded. Before a launch, a Depot snapshot newer than the files here is
//! restored, after the files it replaces are snapshotted: the newest save
//! wins and nothing is lost.

use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::Duration;

use patina_core::game::Store;
use patina_core::platform::Platform;
use patina_core::saves::{SaveSnapshot, UploadSaveQuery};
use patina_emulators::launch::Installation;
use patina_saves::{Manifest, ManifestGame, Os, SaveContext, WindowsFolders};
use serde::Serialize;
use tauri::{AppHandle, Manager};
use ts_rs::TS;

use crate::db::now_seconds;
use crate::error::{CommandError, CommandResult, ErrorCode};
use crate::state::{AppPaths, AppState};

const MANIFEST_URL: &str =
    "https://raw.githubusercontent.com/mtkennerly/ludusavi-manifest/master/data/manifest.yaml";
const MANIFEST_FILE: &str = "manifest.yaml";
const MANIFEST_MAX_BYTES: u64 = 64 * 1024 * 1024;
const MANIFEST_TIMEOUT: Duration = Duration::from_secs(300);
const MANIFEST_REFRESH_SECONDS: u64 = 7 * 24 * 60 * 60;
const SAVES_DIR: &str = "saves";
const LOCAL_SNAPSHOTS_KEPT: i64 = 10;
/// How long a launch waits for the Depot's list of snapshots.
const DEPOT_CHECK_TIMEOUT: Duration = Duration::from_secs(15);
/// How long a launch waits for the manifest and the save files here.
const PREPARE_TIMEOUT: Duration = Duration::from_secs(60);
/// File times round differently across file systems.
const NEWER_TOLERANCE_SECONDS: i64 = 2;
const FALLBACK_DEVICE_NAME: &str = "This computer";

/// Manifest loading and one save operation at a time.
#[derive(Default)]
pub struct SaveControl {
    manifest: tokio::sync::Mutex<Option<Arc<Manifest>>>,
    busy: tokio::sync::Mutex<()>,
}

impl SaveControl {
    /// Returns once no save files are being read or written.
    pub async fn wait_until_idle(&self) {
        drop(self.busy.lock().await);
    }
}

/// Why a snapshot was made.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Reason {
    Session,
    Manual,
    BeforeRestore,
    FromDepot,
}

impl Reason {
    const fn as_text(self) -> &'static str {
        match self {
            Self::Session => "session",
            Self::Manual => "manual",
            Self::BeforeRestore => "before_restore",
            Self::FromDepot => "from_depot",
        }
    }
}

/// One snapshot as the game page lists it.
#[derive(Debug, Clone, Serialize, TS)]
#[ts(export)]
pub struct SaveEntry {
    pub id: String,
    /// On this computer, or only on the Depot.
    pub is_local: bool,
    pub is_on_depot: bool,
    #[ts(type = "number")]
    pub created_at: i64,
    #[ts(type = "number")]
    pub saved_at: i64,
    pub device_name: String,
    #[ts(type = "number")]
    pub playtime_minutes: i64,
    #[ts(type = "number")]
    pub file_count: i64,
    #[ts(type = "number")]
    pub size_bytes: i64,
    /// `session`, `manual`, `before_restore`, `from_depot`; none for a
    /// snapshot made on another computer.
    pub reason: Option<String>,
}

#[derive(Debug, Clone, Serialize, TS)]
#[ts(export)]
pub struct SavesOverview {
    /// The manifest knows where this game keeps its saves.
    pub is_supported: bool,
    /// The save files found now.
    #[ts(type = "number")]
    pub file_count: i64,
    pub entries: Vec<SaveEntry>,
    /// The Depot is linked but did not answer.
    pub is_depot_unreachable: bool,
    /// A console game: its saves come from the emulator's folder.
    pub is_emulated: bool,
}

/// The installed copy a save context is built from.
struct GameCopy {
    game_key: String,
    title: String,
    platform: String,
    store: String,
    external_id: String,
    install_path: Option<String>,
    launch_kind: Option<String>,
    launch_target: Option<String>,
    serial: Option<String>,
}

/// Where a game's saves are described.
enum SaveRules {
    /// A PC game, looked up in Ludusavi's manifest.
    Manifest {
        manifest: Arc<Manifest>,
        title: String,
        steam_id: Option<u64>,
        gog_id: Option<u64>,
    },
    /// A console game in an emulator whose save folders Patina knows.
    Emulator(ManifestGame),
    /// Saves Patina cannot find, such as an emulator the user installed.
    Unknown,
}

struct Prepared {
    game_key: String,
    rules: SaveRules,
    context: SaveContext,
    is_emulated: bool,
}

fn saves_dir(paths: &AppPaths) -> PathBuf {
    paths.data_dir.join(SAVES_DIR)
}

fn archive_path(paths: &AppPaths, game_id: &str, snapshot_id: &str) -> PathBuf {
    saves_dir(paths)
        .join(game_id)
        .join(format!("{snapshot_id}.zip"))
}

pub fn device_name() -> String {
    sysinfo::System::host_name()
        .ok()
        .filter(|name| patina_core::saves::is_valid_device_name(name))
        .unwrap_or_else(|| FALLBACK_DEVICE_NAME.to_owned())
}

/// The manifest, downloaded at most once a week and kept on disk.
async fn manifest(state: &AppState) -> CommandResult<Arc<Manifest>> {
    let mut loaded = state.saves.manifest.lock().await;
    let path = saves_dir(&state.paths).join(MANIFEST_FILE);
    let is_stale = tokio::fs::metadata(&path)
        .await
        .ok()
        .and_then(|metadata| metadata.modified().ok())
        .and_then(|modified| modified.elapsed().ok())
        .is_none_or(|age| age.as_secs() > MANIFEST_REFRESH_SECONDS);
    if let Some(manifest) = loaded.as_ref()
        && !is_stale
    {
        return Ok(manifest.clone());
    }
    if is_stale && let Err(error) = download_manifest(&state.http, &path).await {
        // The copy already here still works offline.
        if let Some(manifest) = loaded.as_ref() {
            tracing::warn!(%error, "could not refresh the save manifest");
            return Ok(manifest.clone());
        }
        if !path.is_file() {
            return Err(error);
        }
        tracing::warn!(%error, "could not refresh the save manifest");
    }
    let read_path = path.clone();
    let manifest = tokio::task::spawn_blocking(move || -> CommandResult<Manifest> {
        let text = std::fs::read_to_string(read_path)?;
        Manifest::parse(&text)
            .map_err(|error| CommandError::new(ErrorCode::Internal, error.to_string()))
    })
    .await??;
    let manifest = Arc::new(manifest);
    *loaded = Some(manifest.clone());
    Ok(manifest)
}

async fn download_manifest(http: &reqwest::Client, destination: &Path) -> CommandResult<()> {
    let response = http
        .get(MANIFEST_URL)
        .timeout(MANIFEST_TIMEOUT)
        .send()
        .await?;
    let response = response.error_for_status()?;
    if response
        .content_length()
        .is_some_and(|length| length > MANIFEST_MAX_BYTES)
    {
        return Err(CommandError::new(
            ErrorCode::Network,
            "the save manifest is too large",
        ));
    }
    let bytes = response.bytes().await?;
    if bytes.len() as u64 > MANIFEST_MAX_BYTES {
        return Err(CommandError::new(
            ErrorCode::Network,
            "the save manifest is too large",
        ));
    }
    if let Some(folder) = destination.parent() {
        tokio::fs::create_dir_all(folder).await?;
    }
    let partial = destination.with_extension("partial");
    tokio::fs::write(&partial, &bytes).await?;
    tokio::fs::rename(&partial, destination).await?;
    Ok(())
}

async fn game_copy(state: &AppState, game_id: &str) -> CommandResult<GameCopy> {
    sqlx::query_as!(
        GameCopy,
        r#"SELECT g.merge_key AS game_key, g.title, g.platform, s.store, s.external_id,
                  s.install_path, s.launch_kind, s.launch_target, s.serial
           FROM games g JOIN game_sources s ON s.game_id = g.id
           WHERE g.id = ? AND s.is_installed = 1
           ORDER BY s.store = 'manual', s.id
           LIMIT 1"#,
        game_id
    )
    .fetch_optional(&state.pool)
    .await?
    .ok_or_else(|| CommandError::new(ErrorCode::NotInstalled, "the game is not installed"))
}

/// The manifest's name for a store.
fn manifest_store(store: Store) -> Option<&'static str> {
    match store {
        Store::Steam => Some("steam"),
        Store::Gog => Some("gog"),
        Store::Epic => Some("epic"),
        Store::Ubisoft => Some("uplay"),
        Store::Xbox => Some("microsoft"),
        Store::Ea => Some("origin"),
        _ => None,
    }
}

/// `drive_c` of a prefix, Proton (`pfx/drive_c`) or Wine.
fn drive_c(prefix: &Path) -> Option<PathBuf> {
    [prefix.join("pfx/drive_c"), prefix.join("drive_c")]
        .into_iter()
        .find(|path| path.is_dir())
}

/// The Windows user inside a prefix: Proton's `steamuser`, else the
/// first real account.
fn prefix_user(drive_c: &Path) -> String {
    let users = drive_c.join("users");
    if users.join("steamuser").is_dir() {
        return "steamuser".to_owned();
    }
    std::fs::read_dir(&users)
        .ok()
        .and_then(|entries| {
            entries
                .flatten()
                .map(|entry| entry.file_name().to_string_lossy().into_owned())
                .find(|name| name != "Public" && users.join(name).is_dir())
        })
        .unwrap_or_else(|| "steamuser".to_owned())
}

/// The Wine prefix Heroic keeps for a game, from its per-game settings.
fn heroic_prefix(app_name: &str) -> Option<PathBuf> {
    let heroic = patina_importers::heroic::Heroic::detect()?;
    let path = heroic
        .root()
        .join("GamesConfig")
        .join(format!("{app_name}.json"));
    let text = std::fs::read_to_string(path).ok()?;
    let config: serde_json::Value = serde_json::from_str(&text).ok()?;
    config
        .get(app_name)?
        .get("winePrefix")?
        .as_str()
        .map(PathBuf::from)
}

/// Where a Windows game on Linux keeps its prefix.
fn linux_prefix(paths: &AppPaths, game_id: &str, copy: &GameCopy, store: Store) -> Option<PathBuf> {
    let target = copy.launch_target.as_deref().unwrap_or_default();
    if store == Store::Steam {
        let steamapps = Path::new(copy.install_path.as_deref()?)
            .parent()?
            .parent()?;
        return Some(steamapps.join("compatdata").join(&copy.external_id));
    }
    if target.starts_with("heroic://") {
        return heroic_prefix(&copy.external_id);
    }
    let is_windows_executable = copy.launch_kind.as_deref() == Some("executable")
        && Path::new(target)
            .extension()
            .is_some_and(|extension| extension.eq_ignore_ascii_case("exe"));
    is_windows_executable.then(|| paths.prefixes_dir.join(game_id))
}

/// Blocking: the folders this copy's saves live in.
fn save_context(paths: &AppPaths, game_id: &str, copy: &GameCopy) -> SaveContext {
    let store = Store::from_id(&copy.store).unwrap_or(Store::Manual);
    let home = dirs::home_dir().unwrap_or_default();
    let user_name = std::env::var("USER")
        .or_else(|_| std::env::var("USERNAME"))
        .unwrap_or_default();
    let (os, windows) = if cfg!(windows) {
        (Os::Windows, system_windows_folders())
    } else {
        match linux_prefix(paths, game_id, copy, store)
            .as_deref()
            .and_then(drive_c)
        {
            Some(drive_c) => {
                let user = prefix_user(&drive_c);
                (
                    Os::Windows,
                    Some(WindowsFolders::in_prefix(&drive_c, &user)),
                )
            }
            None => (Os::Linux, None),
        }
    };
    SaveContext {
        os,
        store: manifest_store(store).map(str::to_owned),
        install_dir: copy.install_path.as_deref().map(PathBuf::from),
        xdg_data: dirs::data_dir(),
        xdg_config: dirs::config_dir(),
        home,
        windows,
        user_name,
        emulator_data: None,
    }
}

#[cfg(windows)]
fn system_windows_folders() -> Option<WindowsFolders> {
    WindowsFolders::this_system()
}

#[cfg(not(windows))]
fn system_windows_folders() -> Option<WindowsFolders> {
    None
}

async fn prepare(state: &AppState, game_id: &str) -> CommandResult<Prepared> {
    let copy = game_copy(state, game_id).await?;
    if copy.launch_kind.as_deref() == Some("rom") {
        return prepare_emulated(state, game_id, copy).await;
    }
    if copy.platform != Platform::Pc.info().folder {
        return Err(CommandError::new(
            ErrorCode::InvalidInput,
            "this game has no save backup",
        ));
    }
    let manifest = manifest(state).await?;
    let paths = state.paths.clone();
    let id = game_id.to_owned();
    let store = Store::from_id(&copy.store);
    let steam_id = (store == Some(Store::Steam))
        .then(|| copy.external_id.parse().ok())
        .flatten();
    let gog_id = (store == Some(Store::Gog))
        .then(|| copy.external_id.parse().ok())
        .flatten();
    let (copy, context) = tokio::task::spawn_blocking(move || {
        let context = save_context(&paths, &id, &copy);
        (copy, context)
    })
    .await?;
    Ok(Prepared {
        game_key: copy.game_key,
        rules: SaveRules::Manifest {
            manifest,
            title: copy.title,
            steam_id,
            gog_id,
        },
        context,
        is_emulated: false,
    })
}

/// A console game: rules on the data folder of Patina's copy of its
/// emulator. An emulator the user installed keeps its saves where its own
/// settings say, which Patina does not read.
async fn prepare_emulated(
    state: &AppState,
    game_id: &str,
    copy: GameCopy,
) -> CommandResult<Prepared> {
    let options = crate::library::load_launch_options(&state.pool, game_id).await?;
    let found = match crate::launch::game_emulator(state, game_id, &options).await {
        Ok(found) => Some(found),
        // No emulator yet: nothing to back up.
        Err(error) if error.code == ErrorCode::EmulatorMissing => None,
        Err(error) => return Err(error),
    };
    let managed = found.and_then(|(emulator, installation)| match installation {
        Installation::Managed { data_dir, .. } => Some((emulator, data_dir)),
        Installation::System { .. } => None,
    });
    let rules = managed
        .as_ref()
        .zip(copy.serial.as_deref())
        .and_then(|((emulator, _), serial)| {
            patina_saves::emulator::game_rules(emulator.id, &copy.title, serial)
        });
    let (rules, emulator_data) = match (rules, managed) {
        (Some(rules), Some((_, data_dir))) => (SaveRules::Emulator(rules), Some(data_dir)),
        _ => (SaveRules::Unknown, None),
    };
    let context = SaveContext {
        os: if cfg!(windows) {
            Os::Windows
        } else {
            Os::Linux
        },
        store: None,
        install_dir: None,
        home: dirs::home_dir().unwrap_or_default(),
        xdg_data: None,
        xdg_config: None,
        windows: None,
        user_name: String::new(),
        emulator_data,
    };
    Ok(Prepared {
        game_key: copy.game_key,
        rules,
        context,
        is_emulated: true,
    })
}

/// Blocking: the save files of a prepared game, or `None` when Patina does
/// not know where they are.
fn find_files(prepared: &Prepared) -> CommandResult<Option<Vec<patina_saves::SaveFile>>> {
    let game = match &prepared.rules {
        SaveRules::Manifest {
            manifest,
            title,
            steam_id,
            gog_id,
        } => match manifest.find(title, *steam_id, *gog_id) {
            Some(game) => game,
            None => return Ok(None),
        },
        SaveRules::Emulator(game) => game,
        SaveRules::Unknown => return Ok(None),
    };
    prepared
        .context
        .find_files(game)
        .map(Some)
        .map_err(|error| CommandError::new(ErrorCode::Storage, error.to_string()))
}

async fn playtime_minutes(state: &AppState, game_id: &str) -> CommandResult<i64> {
    let seconds = sqlx::query_scalar!(
        r#"SELECT COALESCE(SUM(duration_seconds), 0) AS "seconds!: i64" FROM play_sessions WHERE game_id = ?"#,
        game_id
    )
    .fetch_one(&state.pool)
    .await?;
    Ok(seconds / 60)
}

/// Snapshots the game's saves here; with a Depot and sync on, uploads it.
/// `None` when there is nothing new to save.
pub async fn back_up(
    app: &AppHandle,
    game_id: &str,
    reason: Reason,
) -> CommandResult<Option<SaveEntry>> {
    let state = app.state::<AppState>();
    let _busy = state.saves.busy.lock().await;
    back_up_locked(&state, game_id, reason).await
}

async fn back_up_locked(
    state: &AppState,
    game_id: &str,
    reason: Reason,
) -> CommandResult<Option<SaveEntry>> {
    let prepared = Arc::new(prepare(state, game_id).await?);
    let for_files = prepared.clone();
    let Some(files) = tokio::task::spawn_blocking(move || find_files(&for_files)).await?? else {
        return Ok(None);
    };
    let Some(newest) = patina_saves::snapshot::newest_modified(&files) else {
        return Ok(None);
    };
    let latest_saved_at = sqlx::query_scalar!(
        "SELECT saved_at FROM save_snapshots WHERE game_id = ? ORDER BY created_at DESC LIMIT 1",
        game_id
    )
    .fetch_optional(&state.pool)
    .await?;
    if reason == Reason::Session && latest_saved_at.is_some_and(|saved_at| saved_at >= newest) {
        return Ok(None);
    }

    let snapshot_id = uuid::Uuid::new_v4().to_string();
    let destination = archive_path(&state.paths, game_id, &snapshot_id);
    if let Some(folder) = destination.parent() {
        tokio::fs::create_dir_all(folder).await?;
    }
    let archive = destination.clone();
    let summary =
        tokio::task::spawn_blocking(move || patina_saves::snapshot::create(&files, &archive))
            .await?
            .map_err(|error| CommandError::new(ErrorCode::Storage, error.to_string()))?;
    let entry = SaveEntry {
        id: snapshot_id,
        is_local: true,
        is_on_depot: false,
        created_at: now_seconds(),
        saved_at: summary.saved_at,
        device_name: device_name(),
        playtime_minutes: playtime_minutes(state, game_id).await?,
        file_count: i64::try_from(summary.file_count).unwrap_or(i64::MAX),
        size_bytes: i64::try_from(summary.size_bytes).unwrap_or(i64::MAX),
        reason: Some(reason.as_text().to_owned()),
    };
    let reason_text = reason.as_text();
    sqlx::query!(
        "INSERT INTO save_snapshots (id, game_id, created_at, saved_at, device_name, playtime_minutes,
             file_count, size_bytes, checksum, reason)
         VALUES (?, ?, ?, ?, ?, ?, ?, ?, ?, ?)",
        entry.id,
        game_id,
        entry.created_at,
        entry.saved_at,
        entry.device_name,
        entry.playtime_minutes,
        entry.file_count,
        entry.size_bytes,
        summary.checksum,
        reason_text
    )
    .execute(&state.pool)
    .await?;
    prune(state, game_id).await?;

    let mut entry = entry;
    if reason != Reason::BeforeRestore {
        match upload(
            state,
            game_id,
            &prepared.game_key,
            &entry,
            &summary.checksum,
        )
        .await
        {
            Ok(true) => entry.is_on_depot = true,
            Ok(false) => {}
            Err(error) => tracing::warn!(%error, "could not upload a save snapshot"),
        }
    }
    Ok(Some(entry))
}

/// Sends a local snapshot to the Depot when one is linked and sync is on.
async fn upload(
    state: &AppState,
    game_id: &str,
    game_key: &str,
    entry: &SaveEntry,
    checksum: &str,
) -> CommandResult<bool> {
    let settings = crate::db::load_settings(&state.pool).await?;
    if !settings.sync_saves {
        return Ok(false);
    }
    let client = match crate::depot::client(state).await {
        Ok(client) => client,
        Err(error) if error.code == ErrorCode::NotLinked => return Ok(false),
        Err(error) => return Err(error),
    };
    let details = UploadSaveQuery {
        game_key: game_key.to_owned(),
        saved_at: entry.saved_at,
        device_name: entry.device_name.clone(),
        playtime_minutes: entry.playtime_minutes,
        file_count: entry.file_count,
    };
    let stored = client
        .upload_save(
            &archive_path(&state.paths, game_id, &entry.id),
            &details,
            checksum,
        )
        .await?;
    sqlx::query!(
        "UPDATE save_snapshots SET depot_snapshot_id = ? WHERE id = ?",
        stored.id,
        entry.id
    )
    .execute(&state.pool)
    .await?;
    Ok(true)
}

/// Keeps the newest local snapshots of a game.
async fn prune(state: &AppState, game_id: &str) -> CommandResult<()> {
    let old = sqlx::query_scalar!(
        "SELECT id FROM save_snapshots WHERE game_id = ? ORDER BY created_at DESC LIMIT -1 OFFSET ?",
        game_id,
        LOCAL_SNAPSHOTS_KEPT
    )
    .fetch_all(&state.pool)
    .await?;
    for snapshot_id in old {
        sqlx::query!("DELETE FROM save_snapshots WHERE id = ?", snapshot_id)
            .execute(&state.pool)
            .await?;
        if let Err(error) =
            tokio::fs::remove_file(archive_path(&state.paths, game_id, &snapshot_id)).await
        {
            tracing::warn!(%error, "could not remove an old save snapshot");
        }
    }
    Ok(())
}

/// The Depot's snapshots of the game, or `None` without a linked Depot or
/// with sync off.
async fn depot_snapshots(
    state: &AppState,
    game_key: &str,
) -> CommandResult<Option<Vec<SaveSnapshot>>> {
    let settings = crate::db::load_settings(&state.pool).await?;
    if !settings.sync_saves {
        return Ok(None);
    }
    let client = match crate::depot::client(state).await {
        Ok(client) => client,
        Err(error) if error.code == ErrorCode::NotLinked => return Ok(None),
        Err(error) => return Err(error),
    };
    client.save_snapshots(game_key).await.map(Some)
}

pub async fn overview(app: &AppHandle, game_id: &str) -> CommandResult<SavesOverview> {
    let state = app.state::<AppState>();
    let prepared = Arc::new(prepare(&state, game_id).await?);
    let for_files = prepared.clone();
    let files = tokio::task::spawn_blocking(move || find_files(&for_files)).await??;
    let local = sqlx::query!(
        r#"SELECT id, created_at, saved_at, device_name, playtime_minutes, file_count, size_bytes,
                  checksum, reason, depot_snapshot_id
           FROM save_snapshots WHERE game_id = ? ORDER BY created_at DESC"#,
        game_id
    )
    .fetch_all(&state.pool)
    .await?;
    let (depot, is_depot_unreachable) = match depot_snapshots(&state, &prepared.game_key).await {
        Ok(snapshots) => (snapshots.unwrap_or_default(), false),
        Err(error) => {
            tracing::warn!(%error, "could not list the Depot's save snapshots");
            (Vec::new(), true)
        }
    };
    let depot_checksums: std::collections::HashSet<&str> = depot
        .iter()
        .map(|snapshot| snapshot.checksum.as_str())
        .collect();
    let local_checksums: std::collections::HashSet<&str> =
        local.iter().map(|row| row.checksum.as_str()).collect();
    let mut entries: Vec<SaveEntry> = local
        .iter()
        .map(|row| SaveEntry {
            id: row.id.clone(),
            is_local: true,
            is_on_depot: row.depot_snapshot_id.is_some()
                || depot_checksums.contains(row.checksum.as_str()),
            created_at: row.created_at,
            saved_at: row.saved_at,
            device_name: row.device_name.clone(),
            playtime_minutes: row.playtime_minutes,
            file_count: row.file_count,
            size_bytes: row.size_bytes,
            reason: Some(row.reason.clone()),
        })
        .collect();
    entries.extend(
        depot
            .iter()
            .filter(|snapshot| !local_checksums.contains(snapshot.checksum.as_str()))
            .map(|snapshot| SaveEntry {
                id: snapshot.id.clone(),
                is_local: false,
                is_on_depot: true,
                created_at: snapshot.created_at,
                saved_at: snapshot.saved_at,
                device_name: snapshot.device_name.clone(),
                playtime_minutes: snapshot.playtime_minutes,
                file_count: snapshot.file_count,
                size_bytes: snapshot.size_bytes,
                reason: None,
            }),
    );
    entries.sort_by(|left, right| {
        right
            .saved_at
            .cmp(&left.saved_at)
            .then(right.created_at.cmp(&left.created_at))
    });
    Ok(SavesOverview {
        is_supported: files.is_some(),
        file_count: files.map_or(0, |files| i64::try_from(files.len()).unwrap_or(i64::MAX)),
        entries,
        is_depot_unreachable,
        is_emulated: prepared.is_emulated,
    })
}

/// Restores a snapshot, local or from the Depot, after snapshotting the
/// files it replaces.
pub async fn restore(
    app: &AppHandle,
    game_id: &str,
    snapshot_id: &str,
    is_local: bool,
) -> CommandResult<usize> {
    let state = app.state::<AppState>();
    if state.is_running(game_id) {
        return Err(CommandError::new(
            ErrorCode::AlreadyRunning,
            "close the game before restoring its saves",
        ));
    }
    let _busy = state.saves.busy.lock().await;
    let archive = if is_local {
        let known = sqlx::query_scalar!(
            "SELECT id FROM save_snapshots WHERE id = ? AND game_id = ?",
            snapshot_id,
            game_id
        )
        .fetch_optional(&state.pool)
        .await?;
        known.ok_or_else(|| CommandError::not_found("save snapshot"))?;
        archive_path(&state.paths, game_id, snapshot_id)
    } else {
        fetch_from_depot(&state, game_id, snapshot_id).await?
    };
    restore_archive(&state, game_id, &archive).await
}

/// Downloads a Depot snapshot, checks it, and keeps it as a local one.
async fn fetch_from_depot(
    state: &AppState,
    game_id: &str,
    depot_snapshot_id: &str,
) -> CommandResult<PathBuf> {
    let prepared = prepare(state, game_id).await?;
    let client = crate::depot::client(state).await?;
    let snapshot = client
        .save_snapshots(&prepared.game_key)
        .await?
        .into_iter()
        .find(|snapshot| snapshot.id == depot_snapshot_id)
        .ok_or_else(|| CommandError::not_found("save snapshot"))?;
    let (bytes, checksum) = client.save_archive(depot_snapshot_id).await?;
    let snapshot_id = uuid::Uuid::new_v4().to_string();
    let destination = archive_path(&state.paths, game_id, &snapshot_id);
    if let Some(folder) = destination.parent() {
        tokio::fs::create_dir_all(folder).await?;
    }
    tokio::fs::write(&destination, &bytes).await?;
    let written = destination.clone();
    let actual = tokio::task::spawn_blocking(move || patina_saves::snapshot::checksum(&written))
        .await?
        .map_err(|error| CommandError::new(ErrorCode::Storage, error.to_string()))?;
    if actual != checksum || actual != snapshot.checksum {
        let _ = tokio::fs::remove_file(&destination).await;
        return Err(CommandError::new(
            ErrorCode::ChecksumMismatch,
            "the save snapshot did not arrive intact",
        ));
    }
    let reason = Reason::FromDepot.as_text();
    let created_at = now_seconds();
    let size_bytes = i64::try_from(bytes.len()).unwrap_or(i64::MAX);
    sqlx::query!(
        "INSERT INTO save_snapshots (id, game_id, created_at, saved_at, device_name, playtime_minutes,
             file_count, size_bytes, checksum, reason, depot_snapshot_id)
         VALUES (?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?)",
        snapshot_id,
        game_id,
        created_at,
        snapshot.saved_at,
        snapshot.device_name,
        snapshot.playtime_minutes,
        snapshot.file_count,
        size_bytes,
        actual,
        reason,
        depot_snapshot_id
    )
    .execute(&state.pool)
    .await?;
    prune(state, game_id).await?;
    Ok(destination)
}

async fn restore_archive(state: &AppState, game_id: &str, archive: &Path) -> CommandResult<usize> {
    if let Err(error) = back_up_locked(state, game_id, Reason::BeforeRestore).await {
        // Never overwrite files that could not be kept first.
        return Err(CommandError::new(
            error.code,
            format!(
                "the current saves could not be kept first: {}",
                error.detail
            ),
        ));
    }
    let prepared = prepare(state, game_id).await?;
    let archive = archive.to_path_buf();
    let context = prepared.context.clone();
    tokio::task::spawn_blocking(move || patina_saves::snapshot::restore(&archive, &context))
        .await?
        .map_err(|error| CommandError::new(ErrorCode::Storage, error.to_string()))
}

/// After a session: snapshot the saves when backups are on.
pub async fn after_session(app: &AppHandle, game_id: &str) {
    let state = app.state::<AppState>();
    let is_on = crate::db::load_settings(&state.pool)
        .await
        .is_ok_and(|settings| settings.back_up_saves);
    if !is_on {
        return;
    }
    match back_up(app, game_id, Reason::Session).await {
        Ok(Some(_)) => tracing::info!("backed up a game's saves"),
        Ok(None) => {}
        Err(error) if error.code == ErrorCode::InvalidInput => {}
        Err(error) => tracing::warn!(%error, "could not back up a game's saves"),
    }
}

/// Before a launch: restore the Depot's newest snapshot when its saves are
/// newer than the files here. Cheap checks first, so a game without
/// snapshots on the Depot starts at once.
pub async fn before_launch(app: &AppHandle, game_id: &str) -> CommandResult<bool> {
    let state = app.state::<AppState>();
    let copy = game_copy(&state, game_id).await?;
    let has_saves =
        copy.platform == Platform::Pc.info().folder || copy.launch_kind.as_deref() == Some("rom");
    if !has_saves {
        return Ok(false);
    }
    let listed = tokio::time::timeout(DEPOT_CHECK_TIMEOUT, depot_snapshots(&state, &copy.game_key))
        .await
        .map_err(|_| CommandError::new(ErrorCode::Network, "the Depot did not answer in time"))??;
    let Some(newest) = listed.and_then(|snapshots| {
        snapshots
            .into_iter()
            .max_by_key(|snapshot| snapshot.saved_at)
    }) else {
        return Ok(false);
    };
    let _busy = state.saves.busy.lock().await;
    let prepared = tokio::time::timeout(PREPARE_TIMEOUT, prepare(&state, game_id))
        .await
        .map_err(|_| CommandError::new(ErrorCode::Network, "the save manifest took too long"))??;
    let prepared = Arc::new(prepared);
    let for_files = prepared.clone();
    let Some(files) = tokio::task::spawn_blocking(move || find_files(&for_files)).await?? else {
        return Ok(false);
    };
    let here = patina_saves::snapshot::newest_modified(&files).unwrap_or(0);
    if !is_newer(newest.saved_at, here) {
        return Ok(false);
    }
    let archive = fetch_from_depot(&state, game_id, &newest.id).await?;
    let restored = restore_archive(&state, game_id, &archive).await?;
    tracing::info!(restored, "restored newer saves from the Depot");
    Ok(true)
}

/// True when the Depot's saves are newer than the files here.
fn is_newer(depot_saved_at: i64, here: i64) -> bool {
    depot_saved_at > here + NEWER_TOLERANCE_SECONDS
}

#[cfg(test)]
mod tests {
    use super::*;

    fn copy(store: &str, install_path: &Path, launch_kind: &str, target: &str) -> GameCopy {
        GameCopy {
            game_key: "pc:hades".to_owned(),
            title: "Hades".to_owned(),
            platform: "pc".to_owned(),
            store: store.to_owned(),
            external_id: "1145360".to_owned(),
            install_path: Some(install_path.display().to_string()),
            launch_kind: Some(launch_kind.to_owned()),
            launch_target: Some(target.to_owned()),
            serial: None,
        }
    }

    #[test]
    fn newest_wins_with_a_small_tolerance() {
        assert!(is_newer(1_000, 900));
        assert!(!is_newer(1_001, 1_000), "a second apart is the same save");
        assert!(!is_newer(900, 1_000));
    }

    #[cfg(not(windows))]
    #[test]
    fn finds_the_proton_prefix_of_a_steam_game() {
        let temp = tempfile::tempdir().unwrap();
        let steamapps = temp.path().join("SteamLibrary/steamapps");
        let install = steamapps.join("common/Hades");
        std::fs::create_dir_all(&install).unwrap();
        std::fs::create_dir_all(steamapps.join("compatdata/1145360/pfx/drive_c/users/steamuser"))
            .unwrap();
        let paths = AppPaths::new(temp.path().join("data"));

        let context = save_context(
            &paths,
            "game",
            &copy("steam", &install, "uri", "steam://rungameid/1145360"),
        );
        assert_eq!(context.os, Os::Windows);
        assert_eq!(context.store.as_deref(), Some("steam"));
        assert_eq!(
            context.windows.unwrap().documents,
            steamapps.join("compatdata/1145360/pfx/drive_c/users/steamuser/Documents")
        );
    }

    #[cfg(not(windows))]
    #[test]
    fn a_native_game_uses_linux_folders() {
        let temp = tempfile::tempdir().unwrap();
        let install = temp.path().join("Games/Hades");
        std::fs::create_dir_all(&install).unwrap();
        let paths = AppPaths::new(temp.path().join("data"));
        let context = save_context(
            &paths,
            "game",
            &copy(
                "manual",
                &install,
                "executable",
                "/games/Hades/Hades.x86_64",
            ),
        );
        assert_eq!(context.os, Os::Linux);
        assert_eq!(context.windows, None);
    }

    #[cfg(not(windows))]
    #[test]
    fn a_patina_wine_prefix_uses_its_own_user() {
        let temp = tempfile::tempdir().unwrap();
        let install = temp.path().join("Games/Hades");
        std::fs::create_dir_all(&install).unwrap();
        let paths = AppPaths::new(temp.path().join("data"));
        std::fs::create_dir_all(paths.prefixes_dir.join("game/drive_c/users/max")).unwrap();
        std::fs::create_dir_all(paths.prefixes_dir.join("game/drive_c/users/Public")).unwrap();
        let exe = install.join("Hades.exe");
        let context = save_context(
            &paths,
            "game",
            &copy("manual", &install, "executable", &exe.display().to_string()),
        );
        assert_eq!(context.os, Os::Windows);
        assert_eq!(
            context.windows.unwrap().profile,
            paths.prefixes_dir.join("game/drive_c/users/max")
        );
    }
}
