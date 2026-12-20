//! Library statistics for the active profile (section 8.10): playtime totals,
//! by platform and genre, the most played games, completion counts, and a
//! monthly history of sessions played through Patina.

use std::collections::BTreeMap;

use patina_core::platform::Platform;
use patina_metadata::dates::civil_date;
use serde::Serialize;
use sqlx::SqlitePool;
use ts_rs::TS;

use crate::db::now_seconds;
use crate::error::CommandResult;
use crate::library;

const TOP_GAMES: usize = 10;
const TOP_GENRES: usize = 8;
const HISTORY_MONTHS: u32 = 12;
const SECONDS_PER_MINUTE: i64 = 60;

#[derive(Debug, Clone, Serialize, TS)]
#[ts(export)]
pub struct PlatformTime {
    pub platform: Platform,
    pub minutes: i32,
    pub game_count: i32,
}

#[derive(Debug, Clone, Serialize, TS)]
#[ts(export)]
pub struct GenreTime {
    pub genre: String,
    pub minutes: i32,
}

#[derive(Debug, Clone, Serialize, TS)]
#[ts(export)]
pub struct TopGame {
    pub game_id: String,
    pub title: String,
    pub cover_path: Option<String>,
    pub minutes: i32,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, TS)]
#[ts(export)]
pub struct MonthTime {
    pub year: i32,
    /// 1 to 12.
    pub month: u32,
    pub minutes: i32,
}

#[derive(Debug, Clone, Default, Serialize, TS)]
#[ts(export)]
pub struct CompletionCounts {
    pub backlog: i32,
    pub playing: i32,
    pub beaten: i32,
    pub abandoned: i32,
}

#[derive(Debug, Clone, Serialize, TS)]
#[ts(export)]
pub struct LibraryStats {
    pub game_count: i32,
    pub played_count: i32,
    pub installed_count: i32,
    pub total_minutes: i32,
    pub by_platform: Vec<PlatformTime>,
    pub by_genre: Vec<GenreTime>,
    pub top_games: Vec<TopGame>,
    pub completion: CompletionCounts,
    /// Sessions launched through Patina, oldest month first.
    pub history: Vec<MonthTime>,
    /// Days in a row with a session, ending today or yesterday.
    pub current_streak_days: i32,
    pub longest_streak_days: i32,
}

const SECONDS_PER_DAY: i64 = 86_400;
/// No time zone is more than 14 hours from UTC.
const MAX_UTC_OFFSET_MINUTES: i32 = 14 * 60;

/// Seconds to add to a UTC time to get the user's wall-clock time.
fn offset_seconds(utc_offset_minutes: i32) -> i64 {
    i64::from(utc_offset_minutes.clamp(-MAX_UTC_OFFSET_MINUTES, MAX_UTC_OFFSET_MINUTES))
        * SECONDS_PER_MINUTE
}

/// Current and longest runs of consecutive days with play. `days` are day
/// numbers (local days since 1970) in any order; the current run counts if it
/// ends today or yesterday, so a streak survives until a day is missed.
fn streaks(days: &[i64], today: i64) -> (i32, i32) {
    let mut days = days.to_vec();
    days.sort_unstable();
    days.dedup();
    let mut longest = 0;
    let mut run = 0;
    let mut previous: Option<i64> = None;
    for day in &days {
        run = if previous == Some(day - 1) {
            run + 1
        } else {
            1
        };
        longest = longest.max(run);
        previous = Some(*day);
    }
    let current = match previous {
        Some(last) if last == today || last == today - 1 => run,
        _ => 0,
    };
    (current, longest)
}

fn saturating_i32(value: i64) -> i32 {
    i32::try_from(value).unwrap_or(i32::MAX)
}

/// The last `count` calendar months up to `now`, oldest first, with the
/// minutes of each session added to the month it started in.
fn monthly_history(sessions: &[(i64, i64)], now: i64, count: u32) -> Vec<MonthTime> {
    let (year, month, _) = civil_date(now);
    let mut months: Vec<(i64, u32)> = Vec::new();
    let (mut year, mut month) = (year, month);
    for _ in 0..count {
        months.push((year, month));
        if month == 1 {
            year -= 1;
            month = 12;
        } else {
            month -= 1;
        }
    }
    months.reverse();
    let mut seconds: BTreeMap<(i64, u32), i64> = months.iter().map(|key| (*key, 0)).collect();
    for (started_at, duration) in sessions {
        let (year, month, _) = civil_date(*started_at);
        if let Some(total) = seconds.get_mut(&(year, month)) {
            *total += duration;
        }
    }
    months
        .into_iter()
        .map(|(year, month)| MonthTime {
            year: saturating_i32(year),
            month,
            minutes: saturating_i32(
                seconds.get(&(year, month)).copied().unwrap_or(0) / SECONDS_PER_MINUTE,
            ),
        })
        .collect()
}

pub async fn library_stats(
    pool: &SqlitePool,
    profile_id: &str,
    utc_offset_minutes: i32,
) -> CommandResult<LibraryStats> {
    let games = library::list_summaries(pool, profile_id).await?;

    let mut by_platform: BTreeMap<Platform, (i64, i32)> = BTreeMap::new();
    let mut by_genre: BTreeMap<String, i64> = BTreeMap::new();
    for game in &games {
        let minutes = i64::from(game.playtime_minutes);
        let entry = by_platform.entry(game.platform).or_default();
        entry.0 += minutes;
        entry.1 += 1;
        for genre in &game.genres {
            *by_genre.entry(genre.clone()).or_default() += minutes;
        }
    }
    let mut by_platform: Vec<PlatformTime> = by_platform
        .into_iter()
        .map(|(platform, (minutes, game_count))| PlatformTime {
            platform,
            minutes: saturating_i32(minutes),
            game_count,
        })
        .collect();
    by_platform.sort_by_key(|entry| std::cmp::Reverse((entry.minutes, entry.game_count)));
    let mut by_genre: Vec<GenreTime> = by_genre
        .into_iter()
        .filter(|(_, minutes)| *minutes > 0)
        .map(|(genre, minutes)| GenreTime {
            genre,
            minutes: saturating_i32(minutes),
        })
        .collect();
    by_genre.sort_by_key(|entry| std::cmp::Reverse(entry.minutes));
    by_genre.truncate(TOP_GENRES);

    let mut top_games: Vec<TopGame> = games
        .iter()
        .filter(|game| game.playtime_minutes > 0)
        .map(|game| TopGame {
            game_id: game.id.clone(),
            title: game.title.clone(),
            cover_path: game.cover_path.clone(),
            minutes: game.playtime_minutes,
        })
        .collect();
    top_games.sort_by_key(|game| std::cmp::Reverse(game.minutes));
    let played_count = saturating_i32(i64::try_from(top_games.len()).unwrap_or(i64::MAX));
    top_games.truncate(TOP_GAMES);

    let mut completion = CompletionCounts::default();
    let rows = sqlx::query!(
        r#"SELECT status, count(*) AS "count!: i32" FROM completion WHERE profile_id = ? GROUP BY status"#,
        profile_id
    )
    .fetch_all(pool)
    .await?;
    for row in rows {
        match row.status.as_str() {
            "backlog" => completion.backlog = row.count,
            "playing" => completion.playing = row.count,
            "beaten" => completion.beaten = row.count,
            "abandoned" => completion.abandoned = row.count,
            _ => {}
        }
    }

    let offset = offset_seconds(utc_offset_minutes);
    // Every time below is shifted to local wall-clock time.
    let now = now_seconds() + offset;
    let sessions: Vec<(i64, i64)> = sqlx::query!(
        "SELECT started_at, duration_seconds FROM play_sessions WHERE profile_id = ?",
        profile_id
    )
    .fetch_all(pool)
    .await?
    .into_iter()
    .map(|row| (row.started_at + offset, row.duration_seconds))
    .collect();
    let days: Vec<i64> = sessions
        .iter()
        .map(|(started_at, _)| started_at.div_euclid(SECONDS_PER_DAY))
        .collect();
    let (current_streak, longest_streak) = streaks(&days, now.div_euclid(SECONDS_PER_DAY));

    Ok(LibraryStats {
        game_count: saturating_i32(i64::try_from(games.len()).unwrap_or(i64::MAX)),
        played_count,
        installed_count: saturating_i32(
            i64::try_from(games.iter().filter(|game| game.is_installed).count())
                .unwrap_or(i64::MAX),
        ),
        total_minutes: saturating_i32(
            games
                .iter()
                .map(|game| i64::from(game.playtime_minutes))
                .sum(),
        ),
        by_platform,
        by_genre,
        top_games,
        completion,
        history: monthly_history(&sessions, now, HISTORY_MONTHS),
        current_streak_days: current_streak,
        longest_streak_days: longest_streak,
    })
}

/// One game's monthly playtime through Patina, for its game page chart.
pub async fn game_history(
    pool: &SqlitePool,
    profile_id: &str,
    game_id: &str,
    utc_offset_minutes: i32,
) -> CommandResult<Vec<MonthTime>> {
    let offset = offset_seconds(utc_offset_minutes);
    let now = now_seconds() + offset;
    let sessions: Vec<(i64, i64)> = sqlx::query!(
        "SELECT started_at, duration_seconds FROM play_sessions WHERE profile_id = ? AND game_id = ?",
        profile_id,
        game_id
    )
    .fetch_all(pool)
    .await?
    .into_iter()
    .map(|row| (row.started_at + offset, row.duration_seconds))
    .collect();
    Ok(monthly_history(&sessions, now, HISTORY_MONTHS))
}

#[cfg(test)]
mod tests {
    use patina_metadata::dates::unix_date;

    use super::*;

    #[test]
    fn buckets_sessions_into_the_last_twelve_months() {
        let now = unix_date(2026, 3, 15).expect("date");
        let sessions = [
            (unix_date(2026, 3, 1).expect("date"), 3600),
            (unix_date(2026, 3, 10).expect("date"), 1800),
            (unix_date(2025, 4, 2).expect("date"), 600),
            // Thirteen months ago: outside the window.
            (unix_date(2025, 2, 20).expect("date"), 9000),
        ];
        let history = monthly_history(&sessions, now, 12);
        assert_eq!(history.len(), 12);
        assert_eq!((history[0].year, history[0].month), (2025, 4));
        assert_eq!(history[0].minutes, 10);
        let last = history.last().expect("current month");
        assert_eq!((last.year, last.month, last.minutes), (2026, 3, 90));
        assert_eq!(history.iter().map(|month| month.minutes).sum::<i32>(), 100);
    }

    #[test]
    fn counts_current_and_longest_streaks() {
        // Days 10 to 13, then 20 and 21, with a duplicate session on day 11.
        let days = [12, 10, 11, 11, 13, 20, 21];
        assert_eq!(streaks(&days, 21), (2, 4));
        assert_eq!(
            streaks(&days, 22),
            (2, 4),
            "a streak survives until a day is missed"
        );
        assert_eq!(streaks(&days, 23), (0, 4));
        assert_eq!(streaks(&[], 5), (0, 0));
    }

    #[test]
    fn clamps_impossible_offsets() {
        assert_eq!(offset_seconds(60), 3600);
        assert_eq!(offset_seconds(-10_000), -14 * 3600);
    }

    #[test]
    fn history_crosses_the_new_year() {
        let now = unix_date(2027, 1, 5).expect("date");
        let history = monthly_history(&[], now, 3);
        let months: Vec<(i32, u32)> = history
            .iter()
            .map(|month| (month.year, month.month))
            .collect();
        assert_eq!(months, vec![(2026, 11), (2026, 12), (2027, 1)]);
    }
}
