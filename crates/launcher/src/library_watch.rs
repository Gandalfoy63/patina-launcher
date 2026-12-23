//! Tells the UI which games changed, and only when some did. Scans, Depot
//! syncs and the metadata pass run again and again and mostly find nothing
//! new; each needless event had the whole library read and compared again on
//! the thread that draws the window.

use std::collections::HashMap;
use std::collections::hash_map::DefaultHasher;
use std::hash::{Hash, Hasher};

use sqlx::SqlitePool;
use tauri::{AppHandle, Emitter, Manager};

use crate::error::CommandResult;
use crate::import::LIBRARY_CHANGED_EVENT;
use crate::state::AppState;

/// One hash per game id over everything the UI shows of it.
pub type Snapshot = HashMap<String, u64>;

/// The library as the UI last heard of it. `None` until the first look.
#[derive(Default)]
pub struct LibraryWatch(tokio::sync::Mutex<Option<Snapshot>>);

/// Takes the library as it is now as known to the UI: called at startup,
/// before anything writes to it.
pub async fn remember(state: &AppState) -> CommandResult<()> {
    *state.library_watch.0.lock().await = Some(snapshot(&state.pool).await?);
    Ok(())
}

/// Sends `library-changed` with the ids of the games that differ from what
/// was last announced, or nothing when none do. Returns how many differ.
/// Other senders give no ids, which means "anything may have changed".
pub async fn announce_changes(app: &AppHandle) -> CommandResult<usize> {
    let state = app.state::<AppState>();
    let mut known = state.library_watch.0.lock().await;
    let now = snapshot(&state.pool).await?;
    let changed = match known.as_ref() {
        Some(before) => changed_ids(before, &now),
        None => now.keys().cloned().collect(),
    };
    *known = Some(now);
    if !changed.is_empty() {
        let _ = app.emit(LIBRARY_CHANGED_EVENT, &changed);
    }
    Ok(changed.len())
}

/// Games that are new, gone or different, in a stable order.
fn changed_ids(before: &Snapshot, now: &Snapshot) -> Vec<String> {
    let mut changed: Vec<String> = now
        .iter()
        .filter(|(id, hash)| before.get(*id) != Some(*hash))
        .map(|(id, _)| id)
        .chain(before.keys().filter(|id| !now.contains_key(*id)))
        .cloned()
        .collect();
    changed.sort();
    changed
}

/// Leaves out what a scan writes each time without changing anything to see:
/// `seen_at`, `updated_at` and `metadata_checked_at`.
async fn snapshot(pool: &SqlitePool) -> CommandResult<Snapshot> {
    let games = sqlx::query!(
        r#"SELECT id AS "id!",
             json_array(title, sort_title, platform, merge_key, description, developer, publisher,
                 release_year, release_date, genres, tags, multiplayer, series, related,
                 cover_path, hero_path, logo_path, header_path, icon_path,
                 sharp_cover_path, sharp_hero_path, sharp_logo_path, sharp_icon_path,
                 is_adult, age_rating, added_at) AS "facts!: String"
           FROM games"#
    )
    .fetch_all(pool)
    .await?;
    let sources = sqlx::query!(
        r#"SELECT s.game_id AS "id!",
             json_array(s.store, s.external_id, s.is_installed, s.install_path, s.size_bytes,
                 s.launch_kind, s.launch_target, s.launch_arguments, s.launch_working_directory,
                 s.store_playtime_minutes, s.store_last_played, s.version, s.file_format,
                 s.serial, s.verified_name) AS "facts!: String",
             (SELECT group_concat(json_array(u.profile_id, u.build_id, u.from_version, u.to_version, u.size_bytes))
              FROM depot_updates u
              WHERE s.store = 'depot' AND u.depot_game_id = s.external_id) AS "update: String"
           FROM game_sources s
           ORDER BY s.id"#
    )
    .fetch_all(pool)
    .await?;

    let mut hashers: HashMap<String, DefaultHasher> = HashMap::with_capacity(games.len());
    for game in games {
        game.facts.hash(hashers.entry(game.id).or_default());
    }
    for source in sources {
        (source.facts, source.update).hash(hashers.entry(source.id).or_default());
    }
    Ok(hashers
        .into_iter()
        .map(|(id, hasher)| (id, hasher.finish()))
        .collect())
}

#[cfg(test)]
mod tests {
    use patina_core::game::Store;
    use patina_importers::ImportedGame;

    use super::*;
    use crate::db::test_pool;
    use crate::library::{Scope, merge_scan};

    async fn scan(pool: &SqlitePool, games: &[ImportedGame]) {
        merge_scan(pool, Store::Steam, Scope::Store, games)
            .await
            .expect("merge");
    }

    #[tokio::test]
    async fn a_scan_that_finds_the_same_games_changes_nothing() {
        let pool = test_pool().await;
        let games = [
            ImportedGame::pc(Store::Steam, "620", "Portal 2"),
            ImportedGame::pc(Store::Steam, "440", "Team Fortress 2"),
        ];
        scan(&pool, &games).await;
        let before = snapshot(&pool).await.expect("snapshot");
        sqlx::query("UPDATE game_sources SET seen_at = 0")
            .execute(&pool)
            .await
            .expect("age the sources");
        scan(&pool, &games).await;
        let after = snapshot(&pool).await.expect("snapshot");
        assert_eq!(before.len(), 2);
        assert!(changed_ids(&before, &after).is_empty());
    }

    #[tokio::test]
    async fn new_changed_and_removed_games_are_named() {
        let pool = test_pool().await;
        let mut portal = ImportedGame::pc(Store::Steam, "620", "Portal 2");
        let fortress = ImportedGame::pc(Store::Steam, "440", "Team Fortress 2");
        scan(&pool, &[portal.clone(), fortress.clone()]).await;
        let before = snapshot(&pool).await.expect("snapshot");

        portal.playtime_minutes += 60;
        scan(&pool, &[portal, fortress]).await;
        let after = snapshot(&pool).await.expect("snapshot");
        let portal_id: String =
            sqlx::query_scalar("SELECT game_id FROM game_sources WHERE external_id = '620'")
                .fetch_one(&pool)
                .await
                .expect("portal");
        assert_eq!(changed_ids(&before, &after), vec![portal_id.clone()]);

        assert_eq!(changed_ids(&Snapshot::new(), &after).len(), 2);
        let mut without = after.clone();
        without.remove(&portal_id);
        assert_eq!(changed_ids(&after, &without), vec![portal_id]);
    }
}
