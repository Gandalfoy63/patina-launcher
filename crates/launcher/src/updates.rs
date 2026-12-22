//! Newer Depot builds of installed games. Each sync compares the build an
//! installed game's manifest records with the build the Depot offers now.

use std::path::{Path, PathBuf};

use patina_core::api::DepotGame;
use patina_core::game::Store;
use patina_core::manifest::{GameManifest, MANIFEST_DIR, MANIFEST_FILE};
use serde::Serialize;
use sqlx::SqlitePool;
use ts_rs::TS;

use crate::db::now_seconds;
use crate::error::{CommandError, CommandResult};

/// What the game page shows next to **Update**.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, TS)]
#[ts(export)]
pub struct GameUpdate {
    pub from_version: Option<String>,
    pub to_version: Option<String>,
    /// A full download: delta updates come later.
    #[ts(type = "number")]
    pub size_bytes: i64,
}

/// The build an installed game came from, as its manifest records it.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct InstalledBuild {
    pub build: Option<String>,
    pub version: Option<String>,
}

/// True when the Depot offers another build than the one installed. Games
/// installed before builds were recorded compare by version.
pub fn needs_update(installed: &InstalledBuild, offered: &DepotGame) -> bool {
    match installed.build.as_deref() {
        Some(build) => !offered.build_id.is_empty() && build != offered.build_id,
        None => offered.version.is_some() && offered.version != installed.version,
    }
}

/// Blocking: the build recorded in an installed game's manifest.
fn read_installed(install_path: &Path) -> Option<InstalledBuild> {
    let text = std::fs::read_to_string(install_path.join(MANIFEST_DIR).join(MANIFEST_FILE)).ok()?;
    let manifest: GameManifest = serde_json::from_str(&text).ok()?;
    Some(InstalledBuild {
        build: manifest.build,
        version: manifest.version,
    })
}

/// After a sync: records which installed Depot games have a newer build.
/// Returns the games whose update appeared since the last sync.
/// Between the game id and the build id in the manifest id of an extra
/// version; such copies stay at their build.
pub const EXTRA_VERSION_SEPARATOR: &str = "#";

pub async fn refresh(
    pool: &SqlitePool,
    profile_id: &str,
    offered: &[DepotGame],
) -> CommandResult<Vec<String>> {
    let store = Store::Depot.id();
    let installed = sqlx::query!(
        r#"SELECT external_id, install_path AS "install_path!" FROM game_sources
           WHERE store = ? AND is_installed = 1 AND install_path IS NOT NULL
             AND instr(external_id, ?) = 0"#,
        store,
        EXTRA_VERSION_SEPARATOR
    )
    .fetch_all(pool)
    .await?;
    let paths: Vec<(String, PathBuf)> = installed
        .into_iter()
        .map(|row| (row.external_id, PathBuf::from(row.install_path)))
        .collect();
    let builds = tokio::task::spawn_blocking(move || {
        paths
            .into_iter()
            .filter_map(|(id, path)| Some((id, read_installed(&path)?)))
            .collect::<Vec<_>>()
    })
    .await?;

    let mut fresh = Vec::new();
    let mut kept = Vec::new();
    let now = now_seconds();
    for (depot_game_id, installed) in builds {
        let Some(game) = offered.iter().find(|game| game.id == depot_game_id) else {
            continue;
        };
        if !needs_update(&installed, game) {
            continue;
        }
        let known = sqlx::query_scalar!(
            "SELECT build_id FROM depot_updates WHERE profile_id = ? AND depot_game_id = ?",
            profile_id,
            depot_game_id
        )
        .fetch_optional(pool)
        .await?;
        if known.as_deref() != Some(game.build_id.as_str()) {
            fresh.push(depot_game_id.clone());
        }
        sqlx::query!(
            "INSERT INTO depot_updates (profile_id, depot_game_id, build_id, from_version, to_version, size_bytes, found_at)
             VALUES (?, ?, ?, ?, ?, ?, ?)
             ON CONFLICT (profile_id, depot_game_id) DO UPDATE SET build_id = excluded.build_id,
                 from_version = excluded.from_version, to_version = excluded.to_version,
                 size_bytes = excluded.size_bytes,
                 found_at = CASE WHEN depot_updates.build_id = excluded.build_id
                                 THEN depot_updates.found_at ELSE excluded.found_at END",
            profile_id,
            depot_game_id,
            game.build_id,
            installed.version,
            game.version,
            game.size_bytes,
            now
        )
        .execute(pool)
        .await?;
        kept.push(depot_game_id);
    }
    let rows = sqlx::query_scalar!(
        "SELECT depot_game_id FROM depot_updates WHERE profile_id = ?",
        profile_id
    )
    .fetch_all(pool)
    .await?;
    for stale in rows.into_iter().filter(|id| !kept.contains(id)) {
        forget(pool, profile_id, &stale).await?;
    }
    Ok(fresh)
}

/// Drops a recorded update, once installed or no longer offered.
pub async fn forget(pool: &SqlitePool, profile_id: &str, depot_game_id: &str) -> CommandResult<()> {
    sqlx::query!(
        "DELETE FROM depot_updates WHERE profile_id = ? AND depot_game_id = ?",
        profile_id,
        depot_game_id
    )
    .execute(pool)
    .await?;
    Ok(())
}

/// The update waiting for a library game, if it came from the Depot.
pub async fn for_game(
    pool: &SqlitePool,
    profile_id: &str,
    game_id: &str,
) -> CommandResult<Option<GameUpdate>> {
    let store = Store::Depot.id();
    let row = sqlx::query!(
        r#"SELECT u.from_version, u.to_version, u.size_bytes
           FROM depot_updates u
           JOIN game_sources s ON s.external_id = u.depot_game_id AND s.store = ? AND s.is_installed = 1
           WHERE u.profile_id = ? AND s.game_id = ?"#,
        store,
        profile_id,
        game_id
    )
    .fetch_optional(pool)
    .await?;
    Ok(row.map(|row| GameUpdate {
        from_version: row.from_version,
        to_version: row.to_version,
        size_bytes: row.size_bytes,
    }))
}

/// The installed Depot copy of a library game: its Depot id and folder.
pub async fn installed_depot_copy(
    pool: &SqlitePool,
    game_id: &str,
) -> CommandResult<(String, PathBuf)> {
    let store = Store::Depot.id();
    let row = sqlx::query!(
        r#"SELECT external_id, install_path AS "install_path!" FROM game_sources
           WHERE game_id = ? AND store = ? AND is_installed = 1 AND install_path IS NOT NULL
             AND instr(external_id, ?) = 0"#,
        game_id,
        store,
        EXTRA_VERSION_SEPARATOR
    )
    .fetch_optional(pool)
    .await?
    .ok_or_else(|| CommandError::not_found("installed Depot game"))?;
    Ok((row.external_id, PathBuf::from(row.install_path)))
}

#[cfg(test)]
mod tests {
    use patina_core::platform::Platform;

    use super::*;

    fn offered(build_id: &str, version: Option<&str>) -> DepotGame {
        DepotGame {
            id: "6f0b6f8e-3f0c-4f53-9d0e-2a7c3b1d9e10".to_owned(),
            build_id: build_id.to_owned(),
            title: "Patina Quest".to_owned(),
            platform: Platform::Pc,
            format: "native".to_owned(),
            version: version.map(str::to_owned),
            size_bytes: 10,
            file_count: 1,
            has_setup: false,
            updated_at: 0,
        }
    }

    fn installed(build: Option<&str>, version: Option<&str>) -> InstalledBuild {
        InstalledBuild {
            build: build.map(str::to_owned),
            version: version.map(str::to_owned),
        }
    }

    #[test]
    fn a_different_build_is_an_update() {
        assert!(needs_update(
            &installed(Some("a"), Some("1.0")),
            &offered("b", Some("1.1"))
        ));
        assert!(!needs_update(
            &installed(Some("a"), Some("1.0")),
            &offered("a", Some("1.0"))
        ));
        // The owner renaming a version is not a new build.
        assert!(!needs_update(
            &installed(Some("a"), Some("1.0")),
            &offered("a", Some("1.0.0"))
        ));
        // An older Depot that sends no build id never asks for one.
        assert!(!needs_update(
            &installed(Some("a"), None),
            &offered("", Some("2"))
        ));
    }

    #[test]
    fn games_installed_before_builds_compare_versions() {
        assert!(needs_update(
            &installed(None, Some("1.0")),
            &offered("b", Some("1.1"))
        ));
        assert!(!needs_update(
            &installed(None, Some("1.1")),
            &offered("b", Some("1.1"))
        ));
        assert!(!needs_update(&installed(None, None), &offered("b", None)));
    }

    #[test]
    fn reads_the_installed_build_from_the_manifest() {
        let game = tempfile::tempdir().unwrap();
        assert_eq!(read_installed(game.path()), None);
        let manifest = GameManifest {
            schema_version: patina_core::manifest::CURRENT_SCHEMA_VERSION,
            build: Some("a".to_owned()),
            id: "6f0b6f8e-3f0c-4f53-9d0e-2a7c3b1d9e10".to_owned(),
            title: "Patina Quest".to_owned(),
            platform: Platform::Pc,
            format: "native".to_owned(),
            store: Some(Store::Depot),
            version: Some("1.0".to_owned()),
            launch: Default::default(),
            checksums: Default::default(),
            metadata: Default::default(),
            setup: None,
        };
        std::fs::create_dir_all(game.path().join(MANIFEST_DIR)).unwrap();
        std::fs::write(
            game.path().join(MANIFEST_DIR).join(MANIFEST_FILE),
            manifest.to_json(),
        )
        .unwrap();
        assert_eq!(
            read_installed(game.path()),
            Some(installed(Some("a"), Some("1.0")))
        );
    }
}
