//! Runs every library source, merges the results, copies artwork into the
//! launcher data folder, and fetches missing Steam artwork in the background.

use std::collections::HashSet;
use std::path::{Path, PathBuf};

use patina_core::game::Store;
use patina_core::manifest::{COVER_FILE, HERO_FILE, LOGO_FILE};
use patina_core::sources::Service;
use patina_importers::library_folder::LibraryFolderSource;
use patina_importers::rom_folder::RomFolderSource;
use patina_importers::steam::SteamSource;
use patina_importers::{Artwork, ImportedGame, LibrarySource};
use patina_metadata::steam_owned::OwnedGame;
use tauri::{AppHandle, Manager};

use crate::error::CommandResult;
use crate::library::{self, MergeOutcome};
use crate::library_watch;
use crate::model::{ImportReport, SourceReport};
use crate::sources::Sources;
use crate::state::{AppPaths, AppState};

pub const LIBRARY_CHANGED_EVENT: &str = "library-changed";
const HEADER_FILE: &str = "header.jpg";
/// Steam's list icons are JPEG.
const ICON_FILE: &str = "icon.jpg";
const MAX_ARTWORK_BYTES: u64 = 20 * 1024 * 1024;
const STEAM_CDN: &str = "https://shared.steamstatic.com/store_item_assets/steam/apps";

pub async fn import_all(app: &AppHandle) -> CommandResult<ImportReport> {
    let state = app.state::<AppState>();
    let _guard = state.import_lock.lock().await;
    let mut report = ImportReport::default();

    let steam = tokio::task::spawn_blocking(|| {
        SteamSource::detect().map(|steam| {
            (
                steam.root().display().to_string(),
                steam.scan(),
                steam.most_recent_account(),
            )
        })
    })
    .await?;
    if let Some((location, scan, account)) = steam {
        let scan = match (scan, account) {
            (Ok(installed), Some(account)) => {
                Ok(add_owned_steam_games(&state, installed, &account).await)
            }
            (scan, _) => scan,
        };
        import_source(
            &state,
            &mut report,
            Store::Steam,
            location,
            library::Scope::Store,
            scan,
        )
        .await?;
    }
    for (store, location, scan) in scan_other_stores().await? {
        import_source(
            &state,
            &mut report,
            store,
            location,
            library::Scope::Store,
            scan,
        )
        .await?;
    }
    let mut plugin_covers = Vec::new();
    for scan in crate::plugins::scan_libraries(&state).await? {
        let games = scan.games.map_err(patina_importers::ImportError::Plugin);
        import_source(
            &state,
            &mut report,
            Store::Plugin,
            scan.name,
            library::Scope::Plugin(&scan.plugin_id),
            games,
        )
        .await?;
        plugin_covers.extend(scan.covers);
    }
    if !plugin_covers.is_empty() {
        let covers_app = app.clone();
        tauri::async_runtime::spawn(async move {
            let state = covers_app.state::<AppState>();
            if let Err(error) = crate::plugins::fetch_covers(&state, &plugin_covers).await {
                tracing::warn!(?error, "could not fetch plugin covers");
            }
            if let Err(error) = library_watch::announce_changes(&covers_app).await {
                tracing::warn!(?error, "could not announce plugin covers");
            }
        });
    }

    let folders = sqlx::query_scalar!("SELECT path FROM library_folders ORDER BY id")
        .fetch_all(&state.pool)
        .await?;
    for folder in folders {
        let root = PathBuf::from(&folder);
        allow_artwork_folder(app, &root);
        // Games with a `.patina` manifest, then loose ROMs and disc images.
        let manifests = LibraryFolderSource::new(root.clone());
        let roms = RomFolderSource::new(root.clone());
        let scan = tokio::task::spawn_blocking(move || {
            let mut games = manifests.scan()?;
            games.extend(roms.scan()?);
            Ok(games)
        })
        .await?;
        import_source(
            &state,
            &mut report,
            Store::Manual,
            folder,
            library::Scope::Folder(&root),
            scan,
        )
        .await?;
    }

    reindex(&state).await?;
    library_watch::announce_changes(app).await?;

    start_background_pass(app);
    Ok(report)
}

/// Steam's local files list only installed games. With a Steam key
/// (the Depot's or the user's own), the account's other games join as not installed, with
/// their playtime, so Steam's Install button is one click away.
async fn add_owned_steam_games(
    state: &AppState,
    installed: Vec<ImportedGame>,
    account: &str,
) -> Vec<ImportedGame> {
    let sources = match Sources::load(state).await {
        Ok(sources) if sources.has(Service::Steam) => sources,
        Ok(_) => return installed,
        Err(error) => {
            tracing::warn!(?error, "could not load the Steam key");
            return installed;
        }
    };
    let account = match crate::accounts::steam_id(state).await {
        Ok(signed_in) => signed_in.unwrap_or_else(|| account.to_owned()),
        Err(error) => {
            tracing::warn!(?error, "could not read the Steam account");
            return installed;
        }
    };
    let owned = match patina_metadata::steam_owned::owned_games(&sources, &account).await {
        Ok(owned) => owned,
        Err(error) => {
            tracing::warn!(%error, "could not list the Steam account's games");
            return installed;
        }
    };
    // Steam's cache keeps the art of every owned game, not only installed ones.
    let fallback = installed.clone();
    tokio::task::spawn_blocking(move || {
        let steam = SteamSource::detect();
        with_owned(installed, owned, |app_id| {
            steam
                .as_ref()
                .map(|steam| steam.artwork(app_id))
                .unwrap_or_default()
        })
    })
    .await
    .unwrap_or_else(|error| {
        tracing::warn!(?error, "could not read Steam's artwork cache");
        fallback
    })
}

fn with_owned(
    mut games: Vec<ImportedGame>,
    owned: Vec<OwnedGame>,
    artwork: impl Fn(u32) -> Artwork,
) -> Vec<ImportedGame> {
    let installed: HashSet<String> = games.iter().map(|game| game.external_id.clone()).collect();
    games.extend(
        owned
            .into_iter()
            .filter(|game| !installed.contains(&game.app_id.to_string()))
            .map(|game| {
                let mut imported =
                    ImportedGame::pc(Store::Steam, game.app_id.to_string(), game.name);
                imported.artwork = artwork(game.app_id);
                imported.playtime_minutes = game.playtime_minutes;
                imported.last_played = game.last_played;
                imported
            }),
    );
    games
}

type StoreScan = (
    Store,
    String,
    Result<Vec<ImportedGame>, patina_importers::ImportError>,
);

/// Every other store app here, each from whichever of its launchers is
/// installed.
async fn scan_other_stores() -> CommandResult<Vec<StoreScan>> {
    Ok(tokio::task::spawn_blocking(|| {
        patina_importers::detect_other_stores()
            .into_iter()
            .map(|found| (found.source.store(), found.location, found.source.scan()))
            .collect()
    })
    .await?)
}

async fn import_source(
    state: &AppState,
    report: &mut ImportReport,
    store: Store,
    location: String,
    scope: library::Scope<'_>,
    scan: Result<Vec<ImportedGame>, patina_importers::ImportError>,
) -> CommandResult<()> {
    let games = match scan {
        Ok(games) => games,
        Err(error) => {
            tracing::warn!(%error, ?store, "a library source failed");
            report.sources.push(SourceReport {
                store,
                location,
                game_count: 0,
                error: Some(error.to_string()),
            });
            return Ok(());
        }
    };
    let MergeOutcome {
        added,
        updated,
        game_ids,
    } = library::merge_scan(&state.pool, store, scope, &games).await?;
    report.added += added;
    report.updated += updated;
    report.sources.push(SourceReport {
        store,
        location,
        game_count: i32::try_from(games.len()).unwrap_or(i32::MAX),
        error: None,
    });

    for (game, game_id) in games.iter().zip(game_ids) {
        let artwork = if store == Store::Manual {
            game.artwork.clone()
        } else {
            let paths = state.paths.clone();
            let source = game.artwork.clone();
            let id = game_id.clone();
            tokio::task::spawn_blocking(move || copy_artwork(&paths, &id, &source)).await?
        };
        library::fill_artwork(
            &state.pool,
            &game_id,
            path_string(artwork.cover),
            path_string(artwork.hero),
            path_string(artwork.logo),
            path_string(artwork.header),
        )
        .await?;
        library::fill_icon(&state.pool, &game_id, path_string(artwork.icon)).await?;
    }
    Ok(())
}

/// After a scan: Steam artwork, then ROM identification, then metadata from
/// outside sources. One pass at a time; a scan during a pass just skips it,
/// and the next scan picks up what is left.
pub fn start_background_pass(app: &AppHandle) {
    let app = app.clone();
    tauri::async_runtime::spawn(async move {
        let state = app.state::<AppState>();
        let Ok(_guard) = state.background_lock.try_lock() else {
            return;
        };
        if let Err(error) = fetch_missing_steam_artwork(&app).await {
            tracing::warn!(%error, "could not fetch Steam artwork");
        }
        match crate::identify::identify_all(&app).await {
            Ok(count) if count > 0 => tracing::info!(count, "identified ROMs from DAT files"),
            Ok(_) => {}
            Err(error) => tracing::warn!(%error, "ROM identification failed"),
        }
        if let Err(error) = crate::metadata::refresh_all(&app).await {
            tracing::warn!(%error, "metadata refresh failed");
        }
        if let Err(error) = crate::sharp_art::refresh(&app).await {
            tracing::warn!(?error, "could not fetch larger pictures");
        }
    });
}

/// Copies store-cached artwork into the game's `.patina` folder in the
/// launcher data folder, so it survives the store clearing its cache.
fn copy_artwork(paths: &AppPaths, game_id: &str, source: &Artwork) -> Artwork {
    let target_dir = paths.game_metadata_dir(game_id);
    if let Err(error) = std::fs::create_dir_all(&target_dir) {
        tracing::warn!(%error, "could not create a game metadata folder");
        return Artwork::default();
    }
    let copy = |from: &Option<PathBuf>, file_name: &str| -> Option<PathBuf> {
        let target = target_dir.join(file_name);
        if target.is_file() {
            return Some(target);
        }
        let from = from.as_ref()?;
        match std::fs::copy(from, &target) {
            Ok(_) => Some(target),
            Err(error) => {
                tracing::warn!(%error, "could not copy artwork");
                None
            }
        }
    };
    Artwork {
        cover: copy(&source.cover, COVER_FILE),
        hero: copy(&source.hero, HERO_FILE),
        logo: copy(&source.logo, LOGO_FILE),
        header: copy(&source.header, HEADER_FILE),
        icon: copy(&source.icon, ICON_FILE),
    }
}

/// Downloads cover, hero, logo and header from the Steam CDN for Steam games
/// that have no local artwork. Public files: no key is needed.
async fn fetch_missing_steam_artwork(app: &AppHandle) -> CommandResult<()> {
    let state = app.state::<AppState>();
    let missing = sqlx::query!(
        r#"SELECT g.id AS "id!", s.external_id
           FROM games g JOIN game_sources s ON s.game_id = g.id AND s.store = 'steam'
           WHERE g.cover_path IS NULL OR g.hero_path IS NULL OR g.logo_path IS NULL"#
    )
    .fetch_all(&state.pool)
    .await?;

    for game in missing {
        let Ok(app_id) = game.external_id.parse::<u32>() else {
            continue;
        };
        let target_dir = state.paths.game_metadata_dir(&game.id);
        let fetch = async |remote: &str, file_name: &str| -> Option<String> {
            let target = target_dir.join(file_name);
            if target.is_file() {
                return Some(target.display().to_string());
            }
            let url = format!("{STEAM_CDN}/{app_id}/{remote}");
            match crate::http::download_to(&state.http, &url, &target, MAX_ARTWORK_BYTES, |_, _| {})
                .await
            {
                Ok(true) => Some(target.display().to_string()),
                Ok(false) => None,
                Err(error) => {
                    tracing::debug!(?error, "artwork download failed");
                    None
                }
            }
        };
        let cover = fetch("library_600x900_2x.jpg", COVER_FILE).await;
        let cover = match cover {
            Some(cover) => Some(cover),
            None => fetch("library_600x900.jpg", COVER_FILE).await,
        };
        let hero = fetch("library_hero.jpg", HERO_FILE).await;
        let logo = fetch("logo.png", LOGO_FILE).await;
        let header = fetch("header.jpg", HEADER_FILE).await;
        library::fill_artwork(&state.pool, &game.id, cover, hero, logo, header).await?;
    }
    library_watch::announce_changes(app).await?;
    Ok(())
}

pub async fn reindex(state: &AppState) -> CommandResult<()> {
    let documents = library::search_documents(&state.pool).await?;
    let search = state.search.clone();
    // Writing the index is processor work: on the async threads it would
    // hold up every other command.
    if let Err(error) = tokio::task::spawn_blocking(move || search.replace_all(&documents)).await? {
        tracing::error!(%error, "could not rebuild the search index");
    }
    Ok(())
}

/// Lets the webview load artwork from a library folder's `.patina` folders.
pub fn allow_artwork_folder(app: &AppHandle, folder: &Path) {
    if let Err(error) = app.asset_protocol_scope().allow_directory(folder, true) {
        tracing::warn!(%error, "could not allow a library folder for artwork");
    }
}

fn path_string(path: Option<PathBuf>) -> Option<String> {
    path.map(|path| path.display().to_string())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn owned_steam_games_join_the_installed_ones_once() {
        let mut installed = ImportedGame::pc(Store::Steam, "620", "Portal 2");
        installed.is_installed = true;
        let owned = |app_id, name: &str| OwnedGame {
            app_id,
            name: name.to_owned(),
            playtime_minutes: 90,
            last_played: Some(1_700_000_000),
        };
        let games = with_owned(
            vec![installed],
            vec![owned(620, "Portal 2"), owned(400, "Portal")],
            |app_id| Artwork {
                icon: Some(PathBuf::from(format!("/cache/{app_id}/icon.jpg"))),
                ..Artwork::default()
            },
        );
        assert_eq!(games.len(), 2);
        assert!(games[0].is_installed);
        assert_eq!(games[1].external_id, "400");
        assert!(!games[1].is_installed);
        assert_eq!(games[1].playtime_minutes, 90);
        assert_eq!(games[1].last_played, Some(1_700_000_000));
        assert_eq!(
            games[1].artwork.icon.as_deref(),
            Some(Path::new("/cache/400/icon.jpg"))
        );
    }
}
