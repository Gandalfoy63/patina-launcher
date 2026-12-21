//! Reports the active profile's progress to its Depot, for leaderboards,
//! challenges and recaps: unlocks from store-tracked achievement lists
//! (never self-reported ones) and games marked beaten. Nothing is sent
//! while tracking is paused, or when nothing changed since the last report.

use std::collections::HashMap;
use std::sync::Mutex;
use std::time::Duration;

use patina_core::progress::{
    AchievementSource, GameProgress, MAX_REPORT_BYTES, UnlockedAchievement, split_report,
};
use patina_core::social::PresenceGame;
use sha2::{Digest, Sha256};
use tauri::{AppHandle, Manager};

use crate::achievements::Achievement;
use crate::error::CommandResult;
use crate::state::AppState;

const FIRST_REPORT_DELAY: Duration = Duration::from_secs(3 * 60);
const REPORT_INTERVAL: Duration = Duration::from_secs(20 * 60);

/// The last report's hash per profile, so an unchanged library sends nothing.
static LAST_REPORT: Mutex<Option<HashMap<String, Vec<u8>>>> = Mutex::new(None);

pub async fn run(app: AppHandle) {
    tokio::time::sleep(FIRST_REPORT_DELAY).await;
    loop {
        if let Err(error) = report_once(&app).await {
            tracing::info!(?error, "progress report stopped");
        }
        tokio::time::sleep(REPORT_INTERVAL).await;
    }
}

struct GameRow {
    merge_key: String,
    title: String,
    platform: String,
    lists: Vec<(String, String)>,
    beaten_at: Option<i64>,
}

/// One game's progress from its cached achievement lists and completion.
fn game_progress(row: GameRow) -> Option<GameProgress> {
    let mut total = 0_u32;
    let mut unlocked = Vec::new();
    for (source, list) in &row.lists {
        let Some(source) = AchievementSource::parse(source) else {
            continue;
        };
        let achievements: Vec<Achievement> = serde_json::from_str(list).unwrap_or_default();
        total = total.saturating_add(u32::try_from(achievements.len()).unwrap_or(u32::MAX));
        unlocked.extend(achievements.into_iter().filter_map(|achievement| {
            if achievement.is_self_reported {
                return None;
            }
            Some(UnlockedAchievement {
                source,
                unlocked_at: achievement.unlocked_at?,
                api_name: achievement.api_name,
                title: achievement.title,
                points: achievement.points,
            })
        }));
    }
    if unlocked.is_empty() && row.beaten_at.is_none() {
        return None;
    }
    Some(GameProgress {
        game: PresenceGame {
            game_key: row.merge_key,
            title: row.title,
            platform: row.platform,
        },
        achievements_total: total,
        unlocked,
        beaten_at: row.beaten_at,
    })
}

async fn collect(state: &AppState, profile_id: &str) -> CommandResult<Vec<GameProgress>> {
    let games = sqlx::query!(
        r#"SELECT g.id AS "id!", g.merge_key, g.title, g.platform,
                  (SELECT c.updated_at FROM completion c
                   WHERE c.game_id = g.id AND c.profile_id = ? AND c.status = 'beaten') AS beaten_at
           FROM games g ORDER BY g.id"#,
        profile_id
    )
    .fetch_all(&state.pool)
    .await?;
    let lists = sqlx::query!(
        "SELECT game_id, source, list FROM achievement_lists ORDER BY game_id, source"
    )
    .fetch_all(&state.pool)
    .await?;
    let mut by_game: HashMap<String, Vec<(String, String)>> = HashMap::new();
    for list in lists {
        by_game
            .entry(list.game_id)
            .or_default()
            .push((list.source, list.list));
    }
    Ok(games
        .into_iter()
        .filter_map(|game| {
            game_progress(GameRow {
                lists: by_game.remove(&game.id).unwrap_or_default(),
                merge_key: game.merge_key,
                title: game.title,
                platform: game.platform,
                beaten_at: game.beaten_at,
            })
        })
        .collect())
}

async fn report_once(app: &AppHandle) -> CommandResult<()> {
    let state = app.state::<AppState>();
    let profile_id = state.profile_id();
    let is_linked = crate::depot::status(&state.pool, &profile_id)
        .await
        .is_ok_and(|status| status.is_linked);
    if !is_linked || crate::db::load_settings(&state.pool).await?.pause_tracking {
        return Ok(());
    }
    let games = collect(&state, &profile_id).await?;
    if games.is_empty() {
        return Ok(());
    }
    let reports =
        tokio::task::spawn_blocking(move || split_report(games, MAX_REPORT_BYTES)).await?;
    let hash = Sha256::digest(serde_json::to_vec(&reports).unwrap_or_default()).to_vec();
    let is_unchanged = LAST_REPORT
        .lock()
        .ok()
        .and_then(|last| {
            last.as_ref()
                .and_then(|last| last.get(&profile_id).cloned())
        })
        .is_some_and(|last| last == hash);
    if is_unchanged {
        return Ok(());
    }
    let client = crate::depot::client(&state).await?;
    for report in &reports {
        client.report_progress(report).await?;
    }
    if let Ok(mut last) = LAST_REPORT.lock() {
        last.get_or_insert_with(HashMap::new)
            .insert(profile_id, hash);
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_tracked_unlocks_are_reported() {
        let list = serde_json::json!([
            { "api_name": "A", "title": "First", "description": null, "icon_url": null,
              "icon_locked_url": null, "icon_path": null, "icon_locked_path": null,
              "is_hidden": false, "percent": null, "unlocked_at": 1_700_000_000,
              "is_self_reported": false, "points": 5, "is_hardcore": true },
            { "api_name": "B", "title": "Ticked", "description": null, "icon_url": null,
              "icon_locked_url": null, "icon_path": null, "icon_locked_path": null,
              "is_hidden": false, "percent": null, "unlocked_at": 1_700_000_100,
              "is_self_reported": true },
            { "api_name": "C", "title": "Locked", "description": null, "icon_url": null,
              "icon_locked_url": null, "icon_path": null, "icon_locked_path": null,
              "is_hidden": false, "percent": null, "unlocked_at": null,
              "is_self_reported": false }
        ])
        .to_string();
        let row = |lists: Vec<(String, String)>, beaten_at| GameRow {
            merge_key: "snes:super metroid".to_owned(),
            title: "Super Metroid".to_owned(),
            platform: "snes".to_owned(),
            lists,
            beaten_at,
        };
        let progress =
            game_progress(row(vec![("retroachievements".to_owned(), list)], None)).unwrap();
        assert_eq!(progress.achievements_total, 3);
        assert_eq!(progress.unlocked.len(), 1);
        assert_eq!(progress.unlocked[0].points, Some(5));
        assert!(
            game_progress(row(Vec::new(), None)).is_none(),
            "nothing to report"
        );
        assert!(game_progress(row(Vec::new(), Some(1_700_000_000))).is_some());
    }
}
