//! Year in review: the active profile's year from sessions launched through
//! Patina and completion marks, in the user's local time. What only the
//! Depot knows (friends played with, achievement rarity, the Depot's own
//! year) comes from its recap routes. A year opens on 1 December and is
//! announced on 1 January.

use std::collections::{BTreeMap, BTreeSet, HashMap};
use std::time::Duration;

use patina_core::dates::civil_from_unix;
use patina_core::platform::Platform;
use patina_core::recap::{is_recap_open, year_bounds};
use serde::Serialize;
use sqlx::SqlitePool;
use tauri::{AppHandle, Manager};
use ts_rs::TS;

use crate::db::now_seconds;
use crate::error::CommandResult;
use crate::model::GameSummary;
use crate::notifications::{self, NotificationBody};
use crate::state::AppState;
use crate::stats::{MonthTime, PlatformTime, TopGame};

const TOP_GAMES: usize = 5;
const TOP_GENRES: usize = 3;
const SECONDS_PER_MINUTE: i64 = 60;
const SECONDS_PER_DAY: i64 = 86_400;
/// No time zone is more than 14 hours from UTC.
const MAX_UTC_OFFSET_MINUTES: i32 = 14 * 60;
const FIRST_CHECK_DELAY: Duration = Duration::from_secs(60);
const CHECK_INTERVAL: Duration = Duration::from_secs(6 * 60 * 60);
const NOTIFIED_KEY_PREFIX: &str = "recap_notified_year:";

/// A genre's share of the year, beside the year before.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, TS)]
#[ts(export)]
pub struct GenreShift {
    pub genre: String,
    pub minutes: i32,
    pub previous_minutes: i32,
}

#[derive(Debug, Clone, Serialize, TS)]
#[ts(export)]
pub struct YearInReview {
    pub year: i32,
    pub total_minutes: i32,
    pub session_count: i32,
    pub days_played: i32,
    pub games_played: i32,
    pub top_games: Vec<TopGame>,
    pub top_platform: Option<PlatformTime>,
    /// Games marked beaten during the year, with their minutes in it.
    pub games_beaten: Vec<TopGame>,
    /// The year's leading genres, and how they stood the year before.
    pub genres: Vec<GenreShift>,
    pub busiest_month: Option<MonthTime>,
    /// Goals that ran during the year, with their progress.
    pub goals: Vec<crate::progression::Goal>,
}

/// A session in local wall-clock seconds.
#[derive(Debug, Clone)]
struct Session {
    game_id: String,
    started_at: i64,
    seconds: i64,
}

fn offset_seconds(utc_offset_minutes: i32) -> i64 {
    i64::from(utc_offset_minutes.clamp(-MAX_UTC_OFFSET_MINUTES, MAX_UTC_OFFSET_MINUTES))
        * SECONDS_PER_MINUTE
}

fn saturating_i32(value: i64) -> i32 {
    i32::try_from(value).unwrap_or(i32::MAX)
}

fn local_year(local_seconds: i64) -> i32 {
    i32::try_from(civil_from_unix(local_seconds).0).unwrap_or(i32::MAX)
}

/// Minutes per game in `sessions`.
fn minutes_by_game(sessions: &[Session]) -> HashMap<&str, i64> {
    let mut minutes: HashMap<&str, i64> = HashMap::new();
    for session in sessions {
        *minutes.entry(session.game_id.as_str()).or_default() += session.seconds;
    }
    for value in minutes.values_mut() {
        *value /= SECONDS_PER_MINUTE;
    }
    minutes
}

fn genre_minutes(
    by_game: &HashMap<&str, i64>,
    games: &HashMap<&str, &GameSummary>,
) -> BTreeMap<String, i64> {
    let mut genres: BTreeMap<String, i64> = BTreeMap::new();
    for (game_id, minutes) in by_game {
        let Some(game) = games.get(game_id) else {
            continue;
        };
        for genre in &game.genres {
            *genres.entry(genre.clone()).or_default() += minutes;
        }
    }
    genres
}

fn top_game(game: &GameSummary, minutes: i64) -> TopGame {
    TopGame {
        game_id: game.id.clone(),
        title: game.title.clone(),
        cover_path: game.cover_path.clone(),
        minutes: saturating_i32(minutes),
    }
}

/// The review from local sessions of the year and the one before, and the
/// games marked beaten in the year.
fn summarize(
    year: i32,
    sessions: &[Session],
    previous: &[Session],
    beaten: &[String],
    library: &[GameSummary],
) -> YearInReview {
    let games: HashMap<&str, &GameSummary> = library
        .iter()
        .map(|game| (game.id.as_str(), game))
        .collect();
    let by_game = minutes_by_game(sessions);

    let mut top_games: Vec<TopGame> = by_game
        .iter()
        .filter(|(_, minutes)| **minutes > 0)
        .filter_map(|(game_id, minutes)| Some(top_game(games.get(game_id)?, *minutes)))
        .collect();
    top_games.sort_by(|first, second| {
        second
            .minutes
            .cmp(&first.minutes)
            .then_with(|| first.title.cmp(&second.title))
    });
    let games_played = saturating_i32(i64::try_from(top_games.len()).unwrap_or(i64::MAX));
    top_games.truncate(TOP_GAMES);

    let mut platforms: BTreeMap<Platform, (i64, i32)> = BTreeMap::new();
    for (game_id, minutes) in &by_game {
        if let Some(game) = games.get(game_id) {
            let entry = platforms.entry(game.platform).or_default();
            entry.0 += minutes;
            entry.1 += 1;
        }
    }
    let top_platform = platforms
        .into_iter()
        .filter(|(_, (minutes, _))| *minutes > 0)
        .max_by_key(|(_, (minutes, count))| (*minutes, *count))
        .map(|(platform, (minutes, game_count))| PlatformTime {
            platform,
            minutes: saturating_i32(minutes),
            game_count,
        });

    let current_genres = genre_minutes(&by_game, &games);
    let previous_genres = genre_minutes(&minutes_by_game(previous), &games);
    let mut genres: Vec<GenreShift> = current_genres
        .iter()
        .filter(|(_, minutes)| **minutes > 0)
        .map(|(genre, minutes)| GenreShift {
            genre: genre.clone(),
            minutes: saturating_i32(*minutes),
            previous_minutes: saturating_i32(previous_genres.get(genre).copied().unwrap_or(0)),
        })
        .collect();
    genres.sort_by(|first, second| {
        second
            .minutes
            .cmp(&first.minutes)
            .then_with(|| first.genre.cmp(&second.genre))
    });
    genres.truncate(TOP_GENRES);

    let mut months: BTreeMap<u32, i64> = BTreeMap::new();
    let mut days = BTreeSet::new();
    for session in sessions {
        let (_, month, _) = civil_from_unix(session.started_at);
        *months.entry(month).or_default() += session.seconds;
        days.insert(session.started_at.div_euclid(SECONDS_PER_DAY));
    }
    let busiest_month = months
        .into_iter()
        .filter(|(_, seconds)| *seconds >= SECONDS_PER_MINUTE)
        // Ties go to the earlier month.
        .max_by(|first, second| first.1.cmp(&second.1).then_with(|| second.0.cmp(&first.0)))
        .map(|(month, seconds)| MonthTime {
            year,
            month,
            minutes: saturating_i32(seconds / SECONDS_PER_MINUTE),
        });

    let mut games_beaten: Vec<TopGame> = beaten
        .iter()
        .filter_map(|game_id| {
            let game = games.get(game_id.as_str())?;
            Some(top_game(
                game,
                by_game.get(game_id.as_str()).copied().unwrap_or(0),
            ))
        })
        .collect();
    games_beaten.sort_by(|first, second| first.title.cmp(&second.title));

    YearInReview {
        year,
        total_minutes: saturating_i32(by_game.values().sum()),
        session_count: saturating_i32(i64::try_from(sessions.len()).unwrap_or(i64::MAX)),
        days_played: saturating_i32(i64::try_from(days.len()).unwrap_or(i64::MAX)),
        games_played,
        top_games,
        top_platform,
        games_beaten,
        genres,
        busiest_month,
        goals: Vec::new(),
    }
}

/// Sessions that started in the local `year`, in local seconds.
async fn sessions_in(
    pool: &SqlitePool,
    profile_id: &str,
    year: i32,
    offset: i64,
) -> CommandResult<Vec<Session>> {
    let (start, end) = year_bounds(year);
    let (start, end) = (start - offset, end - offset);
    let rows = sqlx::query!(
        "SELECT game_id, started_at, duration_seconds FROM play_sessions
         WHERE profile_id = ? AND started_at >= ? AND started_at <= ?",
        profile_id,
        start,
        end
    )
    .fetch_all(pool)
    .await?;
    Ok(rows
        .into_iter()
        .map(|row| Session {
            game_id: row.game_id,
            started_at: row.started_at + offset,
            seconds: row.duration_seconds,
        })
        .collect())
}

pub async fn year_in_review(
    pool: &SqlitePool,
    profile_id: &str,
    year: i32,
    utc_offset_minutes: i32,
) -> CommandResult<YearInReview> {
    let offset = offset_seconds(utc_offset_minutes);
    let sessions = sessions_in(pool, profile_id, year, offset).await?;
    let previous = sessions_in(pool, profile_id, year.saturating_sub(1), offset).await?;
    let (start, end) = year_bounds(year);
    let (start, end) = (start - offset, end - offset);
    let beaten = sqlx::query_scalar!(
        "SELECT game_id FROM completion
         WHERE profile_id = ? AND status = 'beaten' AND updated_at >= ? AND updated_at <= ?",
        profile_id,
        start,
        end
    )
    .fetch_all(pool)
    .await?;
    let library = crate::library::list_summaries(pool, profile_id).await?;
    Ok(summarize(year, &sessions, &previous, &beaten, &library))
}

/// Years with play whose review is open, newest first.
pub async fn review_years(
    pool: &SqlitePool,
    profile_id: &str,
    utc_offset_minutes: i32,
) -> CommandResult<Vec<i32>> {
    let offset = offset_seconds(utc_offset_minutes);
    let starts = sqlx::query_scalar!(
        "SELECT started_at FROM play_sessions WHERE profile_id = ?",
        profile_id
    )
    .fetch_all(pool)
    .await?;
    let now = now_seconds() + offset;
    let years: BTreeSet<i32> = starts
        .into_iter()
        .map(|started_at| local_year(started_at + offset))
        .filter(|year| is_recap_open(*year, now))
        .collect();
    Ok(years.into_iter().rev().collect())
}

/// Announces last year's review once, from 1 January, when there was play.
pub async fn run(app: AppHandle) {
    tokio::time::sleep(FIRST_CHECK_DELAY).await;
    loop {
        if let Err(error) = announce_once(&app).await {
            tracing::warn!(?error, "year in review check failed");
        }
        tokio::time::sleep(CHECK_INTERVAL).await;
    }
}

async fn announce_once(app: &AppHandle) -> CommandResult<()> {
    let state = app.state::<AppState>();
    let profile_id = state.profile_id();
    let year = local_year(now_seconds()).saturating_sub(1);
    let key = format!("{NOTIFIED_KEY_PREFIX}{profile_id}");
    let notified = sqlx::query_scalar!("SELECT value FROM settings WHERE key = ?", key)
        .fetch_optional(&state.pool)
        .await?;
    if notified.as_deref() == Some(year.to_string().as_str()) {
        return Ok(());
    }
    let years = review_years(&state.pool, &profile_id, 0).await?;
    if years.contains(&year) {
        notifications::add(
            &state.pool,
            &state.notifications,
            &profile_id,
            NotificationBody::YearInReview { year },
        )
        .await?;
    }
    let value = year.to_string();
    sqlx::query!(
        "INSERT INTO settings (key, value) VALUES (?, ?) ON CONFLICT (key) DO UPDATE SET value = excluded.value",
        key,
        value
    )
    .execute(&state.pool)
    .await?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use patina_core::dates::days_from_civil;

    fn game(id: &str, platform: Platform, genres: &[&str]) -> GameSummary {
        GameSummary {
            id: id.to_owned(),
            game_key: format!("pc:{id}"),
            title: id.to_owned(),
            sort_title: id.to_owned(),
            platform,
            stores: Vec::new(),
            is_installed: false,
            cover_path: None,
            hero_path: None,
            large_hero_path: None,
            header_path: None,
            icon_path: None,
            age_rating: None,
            playtime_minutes: 0,
            last_played: None,
            added_at: 0,
            size_bytes: None,
            genres: genres.iter().map(|genre| (*genre).to_owned()).collect(),
            release_year: None,
            average_session_minutes: None,
            multiplayer: None,
            series: Vec::new(),
        }
    }

    fn session(game_id: &str, year: i64, month: u32, day: u32, minutes: i64) -> Session {
        Session {
            game_id: game_id.to_owned(),
            started_at: days_from_civil(year, month, day) * SECONDS_PER_DAY + 3600,
            seconds: minutes * SECONDS_PER_MINUTE,
        }
    }

    #[test]
    fn sums_the_year_and_compares_genres() {
        let library = vec![
            game("celeste", Platform::Pc, &["Platformer"]),
            game("zelda", Platform::Switch, &["Adventure"]),
        ];
        let sessions = vec![
            session("celeste", 2026, 3, 1, 120),
            session("celeste", 2026, 3, 2, 60),
            session("zelda", 2026, 7, 4, 90),
        ];
        let previous = vec![session("zelda", 2025, 5, 1, 600)];
        let review = summarize(2026, &sessions, &previous, &["zelda".to_owned()], &library);
        assert_eq!(review.total_minutes, 270);
        assert_eq!(review.session_count, 3);
        assert_eq!(review.days_played, 3);
        assert_eq!(review.games_played, 2);
        assert_eq!(review.top_games[0].game_id, "celeste");
        assert_eq!(
            review.top_platform.as_ref().map(|top| top.platform),
            Some(Platform::Pc)
        );
        assert_eq!(
            review.busiest_month.as_ref().map(|month| month.month),
            Some(3)
        );
        assert_eq!(review.games_beaten.len(), 1);
        assert_eq!(review.games_beaten[0].minutes, 90);
        assert_eq!(
            review.genres,
            vec![
                GenreShift {
                    genre: "Platformer".to_owned(),
                    minutes: 180,
                    previous_minutes: 0,
                },
                GenreShift {
                    genre: "Adventure".to_owned(),
                    minutes: 90,
                    previous_minutes: 600,
                },
            ]
        );
    }

    #[test]
    fn an_empty_year_has_no_highlights() {
        let review = summarize(2026, &[], &[], &[], &[]);
        assert_eq!(review.total_minutes, 0);
        assert!(review.top_platform.is_none());
        assert!(review.busiest_month.is_none());
        assert!(review.top_games.is_empty());
    }
}
