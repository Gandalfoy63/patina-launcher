//! Achievements on the game page: Patina milestones for every game, and the
//! Steam list when the user saved a Steam Web API key. A Steam copy shows
//! what the Steam account unlocked; any other copy shows the same list to
//! tick by hand, labelled self-reported.

use std::time::Duration;

use patina_metadata::steam_achievements as steam;
use serde::{Deserialize, Serialize};
use tauri::{AppHandle, Manager};
use ts_rs::TS;

use crate::db::now_seconds;
use crate::error::{CommandError, CommandResult, ErrorCode};
use crate::secrets::{self, Secret};
use crate::settings::Language;
use crate::state::AppState;

const STEAM_SOURCE: &str = "steam";
/// A fetched list is shown as is for this long before asking Steam again.
const LIST_FRESH_SECONDS: i64 = 6 * 60 * 60;
const ICONS_DIR: &str = "achievements";
const ICON_MAX_BYTES: u64 = 512 * 1024;
const ICON_DOWNLOADS_AT_ONCE: usize = 8;
const STEAM_TIMEOUT: Duration = Duration::from_secs(20);
const ONE_HOUR_SECONDS: i64 = 60 * 60;
const TEN_HOURS_SECONDS: i64 = 10 * ONE_HOUR_SECONDS;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, TS)]
#[serde(rename_all = "snake_case")]
#[ts(export)]
pub enum MilestoneKind {
    FirstLaunch,
    OneHour,
    TenHours,
    Beaten,
}

/// A Patina milestone. `reached_at` is missing when it was reached before
/// Patina tracked the game, through store playtime.
#[derive(Debug, Clone, Serialize, TS)]
#[ts(export)]
pub struct Milestone {
    pub kind: MilestoneKind,
    pub is_reached: bool,
    #[ts(type = "number | null")]
    pub reached_at: Option<i64>,
}

#[derive(Debug, Clone, Serialize, Deserialize, TS)]
#[ts(export)]
pub struct Achievement {
    pub api_name: String,
    pub title: String,
    pub description: Option<String>,
    pub icon_url: Option<String>,
    pub icon_locked_url: Option<String>,
    /// The icons saved on this computer, which the page shows.
    pub icon_path: Option<String>,
    pub icon_locked_path: Option<String>,
    pub is_hidden: bool,
    /// Share of Steam players who have it.
    pub percent: Option<f32>,
    #[ts(type = "number | null")]
    pub unlocked_at: Option<i64>,
    /// Ticked by hand on a copy the store does not track.
    pub is_self_reported: bool,
}

#[derive(Debug, Clone, Serialize, TS)]
#[ts(export)]
pub struct AchievementList {
    pub source: String,
    pub external_id: String,
    #[ts(type = "number")]
    pub fetched_at: i64,
    /// The store tracks unlocks for this copy; otherwise the user ticks them.
    pub is_tracked: bool,
    pub achievements: Vec<Achievement>,
}

#[derive(Debug, Clone, Serialize, TS)]
#[ts(export)]
pub struct AchievementsOverview {
    pub milestones: Vec<Milestone>,
    pub list: Option<AchievementList>,
    /// No Steam Web API key is saved, so no list could be fetched.
    pub needs_steam_key: bool,
    /// The last fetch failed: the list shown is older, or missing.
    pub fetch_error: Option<CommandError>,
}

struct SessionRow {
    started_at: i64,
    duration_seconds: i64,
}

/// The moment tracked playtime passed `threshold` seconds, inside the
/// session that crossed it.
fn crossed_at(sessions: &[SessionRow], threshold: i64) -> Option<i64> {
    let mut played = 0_i64;
    for session in sessions {
        if played + session.duration_seconds >= threshold {
            return Some(session.started_at + (threshold - played));
        }
        played += session.duration_seconds;
    }
    None
}

/// When each playtime milestone was crossed, from the sessions in order.
fn milestones_from(
    sessions: &[SessionRow],
    store_minutes: i64,
    beaten_at: Option<i64>,
) -> Vec<Milestone> {
    let tracked_seconds: i64 = sessions
        .iter()
        .map(|session| session.duration_seconds)
        .sum();
    let total_seconds = tracked_seconds.max(store_minutes * 60);
    let reached = |threshold: i64, at: Option<i64>| Milestone {
        kind: MilestoneKind::FirstLaunch,
        is_reached: total_seconds >= threshold || at.is_some(),
        reached_at: at,
    };
    let first_launch = Milestone {
        kind: MilestoneKind::FirstLaunch,
        is_reached: !sessions.is_empty() || store_minutes > 0,
        reached_at: sessions.first().map(|session| session.started_at),
    };
    let one_hour = Milestone {
        kind: MilestoneKind::OneHour,
        ..reached(ONE_HOUR_SECONDS, crossed_at(sessions, ONE_HOUR_SECONDS))
    };
    let ten_hours = Milestone {
        kind: MilestoneKind::TenHours,
        ..reached(TEN_HOURS_SECONDS, crossed_at(sessions, TEN_HOURS_SECONDS))
    };
    let beaten = Milestone {
        kind: MilestoneKind::Beaten,
        is_reached: beaten_at.is_some(),
        reached_at: beaten_at,
    };
    vec![first_launch, one_hour, ten_hours, beaten]
}

async fn milestones(state: &AppState, game_id: &str) -> CommandResult<Vec<Milestone>> {
    let profile_id = state.profile_id();
    let sessions = sqlx::query_as!(
        SessionRow,
        "SELECT started_at, duration_seconds FROM play_sessions
         WHERE game_id = ? AND profile_id = ? ORDER BY started_at",
        game_id,
        profile_id
    )
    .fetch_all(&state.pool)
    .await?;
    let store_minutes = sqlx::query_scalar!(
        r#"SELECT COALESCE(MAX(store_playtime_minutes), 0) AS "minutes!: i64" FROM game_sources WHERE game_id = ?"#,
        game_id
    )
    .fetch_one(&state.pool)
    .await?;
    let beaten_at = sqlx::query_scalar!(
        "SELECT updated_at FROM completion WHERE game_id = ? AND profile_id = ? AND status = 'beaten'",
        game_id,
        profile_id
    )
    .fetch_optional(&state.pool)
    .await?;
    Ok(milestones_from(&sessions, store_minutes, beaten_at))
}

/// The Steam app this game is: its Steam copy, the app found before, or a
/// store search on the exact title.
async fn steam_app(state: &AppState, game_id: &str) -> CommandResult<Option<(String, bool)>> {
    let owned = sqlx::query_scalar!(
        "SELECT external_id FROM game_sources WHERE game_id = ? AND store = 'steam' LIMIT 1",
        game_id
    )
    .fetch_optional(&state.pool)
    .await?;
    if let Some(app_id) = owned {
        return Ok(Some((app_id, true)));
    }
    let known = sqlx::query_scalar!(
        "SELECT external_id FROM achievement_lists WHERE game_id = ? AND source = 'steam'",
        game_id
    )
    .fetch_optional(&state.pool)
    .await?;
    if let Some(app_id) = known {
        return Ok(Some((app_id, false)));
    }
    let game = sqlx::query!(
        "SELECT title, platform, merge_key FROM games WHERE id = ?",
        game_id
    )
    .fetch_optional(&state.pool)
    .await?
    .ok_or_else(|| CommandError::not_found("game"))?;
    if game.platform != patina_core::platform::Platform::Pc.info().folder {
        return Ok(None);
    }
    let found = tokio::time::timeout(STEAM_TIMEOUT, steam::search(&state.http, &game.title))
        .await
        .map_err(|_| timed_out())?
        .map_err(metadata_error)?;
    let platform = patina_core::platform::Platform::Pc;
    Ok(found
        .into_iter()
        .find(|(_, name)| crate::library::merge_key(name, platform) == game.merge_key)
        .map(|(app_id, _)| (app_id, false)))
}

fn timed_out() -> CommandError {
    CommandError::new(ErrorCode::Network, "Steam did not answer in time")
}

fn metadata_error(error: patina_metadata::MetadataError) -> CommandError {
    use patina_metadata::MetadataError;
    let code = match error {
        MetadataError::Unauthorized => ErrorCode::Unauthorized,
        MetadataError::Network(_) | MetadataError::RateLimited => ErrorCode::Network,
        MetadataError::Format(_) => ErrorCode::InvalidInput,
    };
    CommandError::new(code, error.to_string())
}

/// Fetches the Steam list, with the account's unlocks for a Steam copy.
async fn fetch_steam(
    state: &AppState,
    key: &str,
    app_id: &str,
    is_owned: bool,
) -> CommandResult<Vec<Achievement>> {
    let language = match crate::db::load_settings(&state.pool)
        .await?
        .resolved_language()
    {
        Language::Fr => "fr",
        _ => "en",
    };
    let request = async {
        let schema = steam::schema(&state.http, key, app_id, language).await?;
        let percentages = steam::global_percentages(&state.http, app_id)
            .await
            .unwrap_or_default();
        let unlocks = if is_owned {
            let account = tokio::task::spawn_blocking(|| {
                patina_importers::steam::SteamSource::detect()
                    .and_then(|steam| steam.most_recent_account())
            })
            .await
            .map_err(|error| patina_metadata::MetadataError::Format(error.to_string()))?;
            match account {
                Some(account) => steam::player_unlocks(&state.http, key, &account, app_id).await?,
                None => Vec::new(),
            }
        } else {
            Vec::new()
        };
        Ok::<_, patina_metadata::MetadataError>((schema, percentages, unlocks))
    };
    let (schema, percentages, unlocks) = tokio::time::timeout(STEAM_TIMEOUT * 3, request)
        .await
        .map_err(|_| timed_out())?
        .map_err(metadata_error)?;
    Ok(schema
        .into_iter()
        .map(|entry| {
            let unlocked_at = unlocks
                .iter()
                .find(|unlock| unlock.api_name == entry.api_name)
                .map(|unlock| unlock.unlocked_at);
            Achievement {
                percent: percentages.get(&entry.api_name).copied(),
                api_name: entry.api_name,
                title: entry.title,
                description: entry.description,
                icon_url: entry.icon_url,
                icon_locked_url: entry.icon_locked_url,
                icon_path: None,
                icon_locked_path: None,
                is_hidden: entry.is_hidden,
                unlocked_at,
                is_self_reported: false,
            }
        })
        .collect())
}

/// Saves the icons next to the library's artwork, since the page shows only
/// local images. An icon that fails to download is left out.
async fn cache_icons(state: &AppState, app_id: &str, achievements: &mut [Achievement]) {
    use futures_util::StreamExt;
    if app_id.is_empty() || !app_id.bytes().all(|byte| byte.is_ascii_digit()) {
        return;
    }
    let folder = state.paths.data_dir.join(ICONS_DIR).join(app_id);
    let mut wanted: Vec<(String, std::path::PathBuf)> = achievements
        .iter()
        .flat_map(|achievement| [&achievement.icon_url, &achievement.icon_locked_url])
        .flatten()
        .map(|url| (url.clone(), folder.join(icon_file_name(url))))
        .collect();
    wanted.sort();
    wanted.dedup();
    let missing: Vec<_> = wanted
        .into_iter()
        .filter(|(_, path)| !path.is_file())
        .collect();
    let results: Vec<_> = futures_util::stream::iter(missing)
        .map(|(url, path)| async move {
            crate::http::download_to(&state.http, &url, &path, ICON_MAX_BYTES, |_, _| {}).await
        })
        .buffer_unordered(ICON_DOWNLOADS_AT_ONCE)
        .collect()
        .await;
    if let Some(error) = results.into_iter().find_map(Result::err) {
        tracing::warn!(%error, "could not save some achievement icons");
    }
    let local = |url: &Option<String>| {
        url.as_ref()
            .map(|url| folder.join(icon_file_name(url)))
            .filter(|path| path.is_file())
            .map(|path| path.to_string_lossy().into_owned())
    };
    for achievement in achievements {
        achievement.icon_path = local(&achievement.icon_url);
        achievement.icon_locked_path = local(&achievement.icon_locked_url);
    }
}

/// A file name from the icon's address, so a changed icon is saved anew.
fn icon_file_name(url: &str) -> String {
    // The asset protocol picks the image type from the extension.
    let extension = if url.to_ascii_lowercase().ends_with(".png") {
        "png"
    } else {
        "jpg"
    };
    format!(
        "{}.{extension}",
        &blake3::hash(url.as_bytes()).to_hex()[..32]
    )
}

struct CachedList {
    external_id: String,
    fetched_at: i64,
    list: String,
}

async fn cached(state: &AppState, game_id: &str) -> CommandResult<Option<CachedList>> {
    Ok(sqlx::query_as!(
        CachedList,
        "SELECT external_id, fetched_at, list FROM achievement_lists WHERE game_id = ? AND source = 'steam'",
        game_id
    )
    .fetch_optional(&state.pool)
    .await?)
}

/// Adds the profile's hand ticks to a list the store does not track.
async fn with_ticks(
    state: &AppState,
    game_id: &str,
    mut achievements: Vec<Achievement>,
) -> CommandResult<Vec<Achievement>> {
    let profile_id = state.profile_id();
    let ticks = sqlx::query!(
        "SELECT api_name, unlocked_at FROM self_reported_achievements
         WHERE profile_id = ? AND game_id = ? AND source = 'steam'",
        profile_id,
        game_id
    )
    .fetch_all(&state.pool)
    .await?;
    for achievement in &mut achievements {
        if let Some(tick) = ticks
            .iter()
            .find(|tick| tick.api_name == achievement.api_name)
        {
            achievement.unlocked_at = Some(tick.unlocked_at);
            achievement.is_self_reported = true;
        }
    }
    Ok(achievements)
}

pub async fn overview(
    app: &AppHandle,
    game_id: &str,
    is_refresh: bool,
) -> CommandResult<AchievementsOverview> {
    let state = app.state::<AppState>();
    let milestones = milestones(&state, game_id).await?;
    let key = tokio::task::spawn_blocking(|| secrets::get(Secret::SteamWebApiKey)).await??;
    let cache = cached(&state, game_id).await?;
    let mut fetch_error = None;

    let is_fresh = cache
        .as_ref()
        .is_some_and(|cache| now_seconds() - cache.fetched_at < LIST_FRESH_SECONDS);
    let app_found = if is_fresh && !is_refresh {
        None
    } else if let Some(key) = &key {
        match steam_app(&state, game_id).await {
            Ok(found) => found.map(|app| (key.clone(), app)),
            Err(error) => {
                fetch_error = Some(error);
                None
            }
        }
    } else {
        None
    };
    if let Some((key, (app_id, is_owned))) = app_found {
        match fetch_steam(&state, &key, &app_id, is_owned).await {
            Ok(achievements) if achievements.is_empty() => {}
            Ok(mut achievements) => {
                cache_icons(&state, &app_id, &mut achievements).await;
                let list = serde_json::to_string(&achievements)
                    .map_err(|error| CommandError::new(ErrorCode::Internal, error.to_string()))?;
                let fetched_at = now_seconds();
                sqlx::query!(
                    "INSERT INTO achievement_lists (game_id, source, external_id, fetched_at, list)
                     VALUES (?, 'steam', ?, ?, ?)
                     ON CONFLICT (game_id, source) DO UPDATE
                     SET external_id = excluded.external_id, fetched_at = excluded.fetched_at, list = excluded.list",
                    game_id,
                    app_id,
                    fetched_at,
                    list
                )
                .execute(&state.pool)
                .await?;
            }
            Err(error) => fetch_error = Some(error),
        }
    }

    let is_tracked = sqlx::query_scalar!(
        r#"SELECT EXISTS (SELECT 1 FROM game_sources WHERE game_id = ? AND store = 'steam') AS "owned!: bool""#,
        game_id
    )
    .fetch_one(&state.pool)
    .await?;
    let list = match cached(&state, game_id).await? {
        Some(cache) => {
            let achievements: Vec<Achievement> =
                serde_json::from_str(&cache.list).unwrap_or_default();
            let achievements = if is_tracked {
                achievements
            } else {
                with_ticks(&state, game_id, achievements).await?
            };
            Some(AchievementList {
                source: STEAM_SOURCE.to_owned(),
                external_id: cache.external_id,
                fetched_at: cache.fetched_at,
                is_tracked,
                achievements,
            })
        }
        None => None,
    };
    Ok(AchievementsOverview {
        milestones,
        needs_steam_key: key.is_none() && list.is_none(),
        list,
        fetch_error,
    })
}

/// Ticks or unticks an achievement by hand, on a copy Steam does not track.
pub async fn set_self_reported(
    app: &AppHandle,
    game_id: &str,
    api_name: &str,
    is_unlocked: bool,
) -> CommandResult<()> {
    let state = app.state::<AppState>();
    let is_tracked = sqlx::query_scalar!(
        r#"SELECT EXISTS (SELECT 1 FROM game_sources WHERE game_id = ? AND store = 'steam') AS "owned!: bool""#,
        game_id
    )
    .fetch_one(&state.pool)
    .await?;
    if is_tracked {
        return Err(CommandError::new(
            ErrorCode::InvalidInput,
            "Steam tracks this copy's achievements",
        ));
    }
    let list = cached(&state, game_id)
        .await?
        .ok_or_else(|| CommandError::not_found("achievement list"))?;
    let achievements: Vec<Achievement> = serde_json::from_str(&list.list).unwrap_or_default();
    if !achievements
        .iter()
        .any(|achievement| achievement.api_name == api_name)
    {
        return Err(CommandError::not_found("achievement"));
    }
    let profile_id = state.profile_id();
    if is_unlocked {
        let now = now_seconds();
        sqlx::query!(
            "INSERT INTO self_reported_achievements (profile_id, game_id, source, api_name, unlocked_at)
             VALUES (?, ?, 'steam', ?, ?) ON CONFLICT DO NOTHING",
            profile_id,
            game_id,
            api_name,
            now
        )
        .execute(&state.pool)
        .await?;
    } else {
        sqlx::query!(
            "DELETE FROM self_reported_achievements
             WHERE profile_id = ? AND game_id = ? AND source = 'steam' AND api_name = ?",
            profile_id,
            game_id,
            api_name
        )
        .execute(&state.pool)
        .await?;
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn session(started_at: i64, minutes: i64) -> SessionRow {
        SessionRow {
            started_at,
            duration_seconds: minutes * 60,
        }
    }

    #[test]
    fn dates_each_milestone_inside_the_session_that_crossed_it() {
        let sessions = [
            session(1_000, 40),
            session(10_000, 40),
            session(20_000, 600),
        ];
        let milestones = milestones_from(&sessions, 0, None);
        assert_eq!(milestones[0].reached_at, Some(1_000));
        // 40 minutes before, so the hour passes 20 minutes into the second session.
        assert_eq!(milestones[1].reached_at, Some(10_000 + 20 * 60));
        assert_eq!(milestones[2].reached_at, Some(20_000 + (600 - 80) * 60));
        assert!(!milestones[3].is_reached);
    }

    #[test]
    fn store_playtime_reaches_milestones_without_a_date() {
        let milestones = milestones_from(&[], 11 * 60, Some(5_000));
        assert!(milestones[0].is_reached);
        assert_eq!(milestones[0].reached_at, None);
        assert!(milestones[2].is_reached);
        assert_eq!(milestones[2].reached_at, None);
        assert_eq!(milestones[3].reached_at, Some(5_000));
    }

    #[test]
    fn nothing_is_reached_before_playing() {
        assert!(
            milestones_from(&[], 0, None)
                .iter()
                .all(|milestone| !milestone.is_reached)
        );
    }
}
