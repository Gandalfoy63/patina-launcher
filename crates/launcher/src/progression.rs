//! Badges, levels and goals for the profile (section 8.14), worked out from
//! this profile's play history. The rules and the level curve are in
//! `patina_core::progression`. A linked Depot gets the summary for the
//! profile showcase and gives back the minutes played with others.

use std::collections::{BTreeMap, BTreeSet, HashMap};
use std::sync::Mutex;
use std::time::{Duration, Instant};

use patina_core::progression::{
    BEATEN_XP, BadgeId, DAILY_BEATEN_GAMES, DAILY_PLAY_XP, EarnedBadge, GoalKind, GoalProgress,
    MAX_GOALS, ProgressionSummary, is_valid_goal, level_for_xp, level_start_xp,
};
use serde::{Deserialize, Serialize};
use ts_rs::TS;

use crate::db::now_seconds;
use crate::error::{CommandError, CommandResult, ErrorCode};
use crate::state::AppState;

const SECONDS_PER_DAY: i64 = 24 * 60 * 60;
const SECONDS_PER_MINUTE: i64 = 60;
const MINUTES_PER_HOUR: i64 = 60;
/// The Depot hears from the launcher at most this often from the profile page.
const PUSH_INTERVAL: Duration = Duration::from_secs(60 * 60);

#[derive(Debug, Clone, Serialize, TS)]
#[ts(export)]
pub struct BadgeStatus {
    pub badge: BadgeId,
    /// 0 until the first tier.
    pub tier: u8,
    pub tiers: Vec<u32>,
    /// Where the person stands: games, platforms or hours.
    pub value: u32,
    #[ts(type = "number | null")]
    pub earned_at: Option<i64>,
}

#[derive(Debug, Clone, Serialize, TS)]
#[ts(export)]
pub struct Goal {
    #[ts(type = "number")]
    pub id: i64,
    pub kind: GoalKind,
    pub target: u32,
    pub progress: u32,
    #[ts(type = "number")]
    pub starts_at: i64,
    #[ts(type = "number")]
    pub ends_at: i64,
}

#[derive(Debug, Clone, Serialize, TS)]
#[ts(export)]
pub struct Progression {
    pub level: u32,
    #[ts(type = "number")]
    pub xp: u64,
    #[ts(type = "number")]
    pub level_start_xp: u64,
    #[ts(type = "number")]
    pub next_level_xp: u64,
    /// Play XP earned today (UTC) and the most a day gives.
    pub today_play_xp: u32,
    pub daily_play_xp: u32,
    pub badges: Vec<BadgeStatus>,
    pub goals: Vec<Goal>,
}

#[derive(Debug, Clone, Deserialize, TS)]
#[ts(export)]
pub struct NewGoal {
    pub kind: GoalKind,
    pub target: u32,
    #[ts(type = "number")]
    pub starts_at: i64,
    #[ts(type = "number")]
    pub ends_at: i64,
}

/// One session as XP sees it.
#[derive(Debug, Clone)]
pub struct PlayedSession {
    pub game_id: String,
    pub platform: String,
    pub started_at: i64,
    pub seconds: i64,
    pub has_cheats: bool,
}

#[derive(Debug, Clone)]
pub struct BeatenGame {
    pub platform: String,
    pub beaten_at: i64,
}

/// Everything the numbers come from.
#[derive(Debug, Clone, Default)]
pub struct History {
    pub sessions: Vec<PlayedSession>,
    pub beaten: Vec<BeatenGame>,
    pub together_minutes: i64,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Totals {
    pub play_xp: u64,
    pub beaten_xp: u64,
    pub today_play_xp: u32,
    /// Each badge's value and reached tier.
    pub badges: Vec<(BadgeId, u32, u8)>,
}

fn day_of(seconds: i64) -> i64 {
    seconds.div_euclid(SECONDS_PER_DAY)
}

fn saturating_u32(value: i64) -> u32 {
    u32::try_from(value.max(0)).unwrap_or(u32::MAX)
}

/// The XP from play and beaten games, and where each badge stands.
pub fn totals(history: &History, now: i64) -> Totals {
    let fair: Vec<&PlayedSession> = history
        .sessions
        .iter()
        .filter(|session| !session.has_cheats)
        .collect();
    let mut minutes_by_day: BTreeMap<i64, i64> = BTreeMap::new();
    for session in &fair {
        *minutes_by_day
            .entry(day_of(session.started_at))
            .or_default() += session.seconds / SECONDS_PER_MINUTE;
    }
    let daily_xp = |minutes: i64| u64::from(saturating_u32(minutes).min(DAILY_PLAY_XP));
    let play_xp = minutes_by_day
        .values()
        .map(|&minutes| daily_xp(minutes))
        .sum();
    let today_play_xp = minutes_by_day
        .get(&day_of(now))
        .map_or(0, |&minutes| saturating_u32(minutes).min(DAILY_PLAY_XP));

    let mut beaten_by_day: BTreeMap<i64, u32> = BTreeMap::new();
    for game in &history.beaten {
        *beaten_by_day.entry(day_of(game.beaten_at)).or_default() += 1;
    }
    let beaten_xp = beaten_by_day
        .values()
        .map(|&count| u64::from(count.min(DAILY_BEATEN_GAMES) * BEATEN_XP))
        .sum();

    let total_minutes: i64 = fair
        .iter()
        .map(|session| session.seconds / SECONDS_PER_MINUTE)
        .sum();
    let platforms: BTreeSet<&str> = fair
        .iter()
        .map(|session| session.platform.as_str())
        .collect();
    let retro_beaten = history
        .beaten
        .iter()
        .filter(|game| game.platform != "pc")
        .count();
    let value = |badge: BadgeId| match badge {
        BadgeId::RetroBeaten => saturating_u32(i64::try_from(retro_beaten).unwrap_or(i64::MAX)),
        BadgeId::PlatformsPlayed => {
            saturating_u32(i64::try_from(platforms.len()).unwrap_or(i64::MAX))
        }
        BadgeId::PlayedTogether => saturating_u32(history.together_minutes / MINUTES_PER_HOUR),
        BadgeId::GamesBeaten => {
            saturating_u32(i64::try_from(history.beaten.len()).unwrap_or(i64::MAX))
        }
        BadgeId::HoursPlayed => saturating_u32(total_minutes / MINUTES_PER_HOUR),
    };
    Totals {
        play_xp,
        beaten_xp,
        today_play_xp,
        badges: BadgeId::ALL
            .into_iter()
            .map(|badge| {
                let value = value(badge);
                (badge, value, badge.tier_for(value))
            })
            .collect(),
    }
}

/// A goal's progress over its own dates. `first_played` is each game's
/// first session.
pub fn goal_progress(
    kind: GoalKind,
    starts_at: i64,
    ends_at: i64,
    history: &History,
    first_played: &HashMap<&str, i64>,
) -> u32 {
    let is_inside = |at: i64| at >= starts_at && at <= ends_at;
    let count = match kind {
        GoalKind::BeatGames => history
            .beaten
            .iter()
            .filter(|game| is_inside(game.beaten_at))
            .count() as i64,
        GoalKind::PlayHours => {
            history
                .sessions
                .iter()
                .filter(|session| !session.has_cheats && is_inside(session.started_at))
                .map(|session| session.seconds)
                .sum::<i64>()
                / (SECONDS_PER_MINUTE * MINUTES_PER_HOUR)
        }
        GoalKind::PlayNewGames => first_played
            .values()
            .filter(|&&first| is_inside(first))
            .count() as i64,
    };
    saturating_u32(count)
}

pub fn first_played(history: &History) -> HashMap<&str, i64> {
    let mut first: HashMap<&str, i64> = HashMap::new();
    for session in &history.sessions {
        first
            .entry(session.game_id.as_str())
            .and_modify(|at| *at = (*at).min(session.started_at))
            .or_insert(session.started_at);
    }
    first
}

async fn history(state: &AppState, profile_id: &str) -> CommandResult<History> {
    let sessions = sqlx::query!(
        "SELECT s.game_id, g.platform, s.started_at, s.duration_seconds, s.has_cheats
         FROM play_sessions s JOIN games g ON g.id = s.game_id
         WHERE s.profile_id = ?",
        profile_id
    )
    .fetch_all(&state.pool)
    .await?
    .into_iter()
    .map(|row| PlayedSession {
        game_id: row.game_id,
        platform: row.platform,
        started_at: row.started_at,
        seconds: row.duration_seconds,
        has_cheats: row.has_cheats != 0,
    })
    .collect();
    let beaten = sqlx::query!(
        "SELECT g.platform, c.updated_at FROM completion c JOIN games g ON g.id = c.game_id
         WHERE c.profile_id = ? AND c.status = 'beaten'",
        profile_id
    )
    .fetch_all(&state.pool)
    .await?
    .into_iter()
    .map(|row| BeatenGame {
        platform: row.platform,
        beaten_at: row.updated_at,
    })
    .collect();
    let together_minutes = sqlx::query_scalar!(
        "SELECT minutes FROM together_minutes WHERE profile_id = ?",
        profile_id
    )
    .fetch_optional(&state.pool)
    .await?
    .unwrap_or(0);
    Ok(History {
        sessions,
        beaten,
        together_minutes,
    })
}

fn badge_name(badge: BadgeId) -> String {
    serde_json::to_value(badge)
        .ok()
        .and_then(|value| value.as_str().map(str::to_owned))
        .unwrap_or_default()
}

fn parse_badge(name: &str) -> Option<BadgeId> {
    BadgeId::ALL
        .into_iter()
        .find(|badge| badge_name(*badge) == name)
}

fn kind_name(kind: GoalKind) -> &'static str {
    match kind {
        GoalKind::BeatGames => "beat_games",
        GoalKind::PlayHours => "play_hours",
        GoalKind::PlayNewGames => "play_new_games",
    }
}

fn parse_kind(name: &str) -> Option<GoalKind> {
    [
        GoalKind::BeatGames,
        GoalKind::PlayHours,
        GoalKind::PlayNewGames,
    ]
    .into_iter()
    .find(|kind| kind_name(*kind) == name)
}

/// Records tiers reached for the first time and returns every earned one.
async fn earned(
    state: &AppState,
    profile_id: &str,
    totals: &Totals,
    now: i64,
) -> CommandResult<Vec<EarnedBadge>> {
    for (badge, _, tier) in &totals.badges {
        let name = badge_name(*badge);
        for tier in 1..=*tier {
            sqlx::query!(
                "INSERT OR IGNORE INTO earned_badges (profile_id, badge, tier, earned_at)
                 VALUES (?, ?, ?, ?)",
                profile_id,
                name,
                tier,
                now
            )
            .execute(&state.pool)
            .await?;
        }
    }
    let rows = sqlx::query!(
        "SELECT badge, tier, earned_at FROM earned_badges WHERE profile_id = ? ORDER BY earned_at",
        profile_id
    )
    .fetch_all(&state.pool)
    .await?;
    Ok(rows
        .into_iter()
        .filter_map(|row| {
            let badge = parse_badge(&row.badge)?;
            let tier = u8::try_from(row.tier).ok()?;
            (1..=badge.tiers().len())
                .contains(&usize::from(tier))
                .then_some(EarnedBadge {
                    badge,
                    tier,
                    earned_at: row.earned_at,
                })
        })
        .collect())
}

async fn goals(state: &AppState, profile_id: &str, history: &History) -> CommandResult<Vec<Goal>> {
    let rows = sqlx::query!(
        "SELECT id, kind, target, starts_at, ends_at FROM goals WHERE profile_id = ?
         ORDER BY ends_at, id",
        profile_id
    )
    .fetch_all(&state.pool)
    .await?;
    let first = first_played(history);
    Ok(rows
        .into_iter()
        .filter_map(|row| {
            let kind = parse_kind(&row.kind)?;
            Some(Goal {
                id: row.id,
                kind,
                target: u32::try_from(row.target).ok()?,
                progress: goal_progress(kind, row.starts_at, row.ends_at, history, &first),
                starts_at: row.starts_at,
                ends_at: row.ends_at,
            })
        })
        .collect())
}

pub async fn progression(state: &AppState) -> CommandResult<Progression> {
    let profile_id = state.profile_id();
    let now = now_seconds();
    let history = history(state, &profile_id).await?;
    let totals = totals(&history, now);
    let earned = earned(state, &profile_id, &totals, now).await?;
    let badge_xp: u64 = earned
        .iter()
        .map(|badge| u64::from(BadgeId::tier_xp(badge.tier)))
        .sum();
    let xp = totals.play_xp + totals.beaten_xp + badge_xp;
    let level = level_for_xp(xp);
    let badges = totals
        .badges
        .iter()
        .map(|(badge, value, tier)| BadgeStatus {
            badge: *badge,
            tier: *tier,
            tiers: badge.tiers().to_vec(),
            value: *value,
            earned_at: earned
                .iter()
                .filter(|earned| earned.badge == *badge && earned.tier == *tier)
                .map(|earned| earned.earned_at)
                .next(),
        })
        .collect();
    Ok(Progression {
        level,
        xp,
        level_start_xp: level_start_xp(level),
        next_level_xp: level_start_xp(level + 1),
        today_play_xp: totals.today_play_xp,
        daily_play_xp: DAILY_PLAY_XP,
        badges,
        goals: goals(state, &profile_id, &history).await?,
    })
}

fn summary_of(progression: &Progression) -> ProgressionSummary {
    let mut badges = Vec::new();
    for status in &progression.badges {
        for tier in 1..=status.tier {
            badges.push(EarnedBadge {
                badge: status.badge,
                tier,
                earned_at: status.earned_at.unwrap_or_default(),
            });
        }
    }
    ProgressionSummary {
        level: progression.level,
        xp: progression.xp,
        badges,
        goals: progression
            .goals
            .iter()
            .map(|goal| GoalProgress {
                kind: goal.kind,
                target: goal.target,
                progress: goal.progress,
                starts_at: goal.starts_at,
                ends_at: goal.ends_at,
            })
            .collect(),
    }
}

/// Asks the Depot for the minutes played together, then sends the summary.
/// Does nothing without a linked Depot.
pub async fn push(state: &AppState) -> CommandResult<()> {
    let client = match crate::depot::client(state).await {
        Ok(client) => client,
        Err(error) if error.code == ErrorCode::NotLinked => return Ok(()),
        Err(error) => return Err(error),
    };
    let together = client.together_minutes().await?;
    let profile_id = state.profile_id();
    let now = now_seconds();
    sqlx::query!(
        "INSERT INTO together_minutes (profile_id, minutes, updated_at) VALUES (?, ?, ?)
         ON CONFLICT (profile_id) DO UPDATE SET minutes = excluded.minutes, updated_at = excluded.updated_at",
        profile_id,
        together.minutes,
        now
    )
    .execute(&state.pool)
    .await?;
    let progression = progression(state).await?;
    client.save_progression(&summary_of(&progression)).await
}

/// Sends the summary in the background, at most once an hour unless `is_due`.
pub fn push_soon(app: &tauri::AppHandle, is_due: bool) {
    static LAST_PUSH: Mutex<Option<Instant>> = Mutex::new(None);
    {
        let mut last = LAST_PUSH.lock().expect("push lock is never poisoned");
        if !is_due && last.is_some_and(|at| at.elapsed() < PUSH_INTERVAL) {
            return;
        }
        *last = Some(Instant::now());
    }
    let app = app.clone();
    tauri::async_runtime::spawn(async move {
        use tauri::Manager;
        let state = app.state::<AppState>();
        if let Err(error) = push(&state).await {
            tracing::warn!(%error, "could not send the progression to the Depot");
        }
    });
}

pub async fn add_goal(state: &AppState, goal: NewGoal) -> CommandResult<()> {
    if !is_valid_goal(goal.target, goal.starts_at, goal.ends_at) {
        return Err(CommandError::new(
            ErrorCode::InvalidInput,
            "the goal is not valid",
        ));
    }
    let profile_id = state.profile_id();
    let count = sqlx::query_scalar!(
        r#"SELECT COUNT(*) AS "count!: i64" FROM goals WHERE profile_id = ?"#,
        profile_id
    )
    .fetch_one(&state.pool)
    .await?;
    if count >= i64::try_from(MAX_GOALS).unwrap_or(i64::MAX) {
        return Err(CommandError::new(ErrorCode::InvalidInput, "too many goals"));
    }
    let kind = kind_name(goal.kind);
    let now = now_seconds();
    sqlx::query!(
        "INSERT INTO goals (profile_id, kind, target, starts_at, ends_at, created_at)
         VALUES (?, ?, ?, ?, ?, ?)",
        profile_id,
        kind,
        goal.target,
        goal.starts_at,
        goal.ends_at,
        now
    )
    .execute(&state.pool)
    .await?;
    Ok(())
}

pub async fn delete_goal(state: &AppState, goal_id: i64) -> CommandResult<()> {
    let profile_id = state.profile_id();
    sqlx::query!(
        "DELETE FROM goals WHERE id = ? AND profile_id = ?",
        goal_id,
        profile_id
    )
    .execute(&state.pool)
    .await?;
    Ok(())
}

/// The goals that ran during `[start, end]`, for the year in review.
pub async fn goals_between(state: &AppState, start: i64, end: i64) -> CommandResult<Vec<Goal>> {
    let profile_id = state.profile_id();
    let history = history(state, &profile_id).await?;
    Ok(goals(state, &profile_id, &history)
        .await?
        .into_iter()
        .filter(|goal| goal.starts_at <= end && goal.ends_at >= start)
        .collect())
}

#[cfg(test)]
mod tests {
    use super::*;

    const DAY: i64 = SECONDS_PER_DAY;

    fn session(
        game: &str,
        platform: &str,
        day: i64,
        minutes: i64,
        has_cheats: bool,
    ) -> PlayedSession {
        PlayedSession {
            game_id: game.to_owned(),
            platform: platform.to_owned(),
            started_at: day * DAY + 3600,
            seconds: minutes * 60,
            has_cheats,
        }
    }

    #[test]
    fn xp_is_capped_per_day_and_cheats_earn_nothing() {
        let history = History {
            sessions: vec![
                // Ten hours in one day earn the daily cap only.
                session("a", "switch", 0, 600, false),
                session("b", "ps2", 1, 30, false),
                session("b", "ps2", 1, 500, true),
            ],
            beaten: (0..5)
                .map(|_| BeatenGame {
                    platform: "switch".to_owned(),
                    beaten_at: 2 * DAY,
                })
                .collect(),
            together_minutes: 0,
        };
        let totals = totals(&history, DAY + 7200);
        assert_eq!(totals.play_xp, u64::from(DAILY_PLAY_XP) + 30);
        assert_eq!(totals.today_play_xp, 30);
        assert_eq!(
            totals.beaten_xp,
            u64::from(DAILY_BEATEN_GAMES * BEATEN_XP),
            "five beaten in a day count as three"
        );
        let hours = totals
            .badges
            .iter()
            .find(|(badge, ..)| *badge == BadgeId::HoursPlayed)
            .unwrap();
        assert_eq!(hours.1, 10, "the cheat session is not counted");
        let retro = totals
            .badges
            .iter()
            .find(|(badge, ..)| *badge == BadgeId::RetroBeaten)
            .unwrap();
        assert_eq!((retro.1, retro.2), (5, 1));
    }

    #[test]
    fn goals_count_only_their_dates() {
        let history = History {
            sessions: vec![
                session("old", "pc", 0, 90, false),
                session("old", "pc", 10, 90, false),
                session("new", "pc", 10, 60, false),
            ],
            beaten: vec![
                BeatenGame {
                    platform: "pc".to_owned(),
                    beaten_at: 10 * DAY,
                },
                BeatenGame {
                    platform: "pc".to_owned(),
                    beaten_at: 20 * DAY,
                },
            ],
            together_minutes: 0,
        };
        let first = first_played(&history);
        let (start, end) = (5 * DAY, 15 * DAY);
        assert_eq!(
            goal_progress(GoalKind::BeatGames, start, end, &history, &first),
            1
        );
        assert_eq!(
            goal_progress(GoalKind::PlayHours, start, end, &history, &first),
            2
        );
        assert_eq!(
            goal_progress(GoalKind::PlayNewGames, start, end, &history, &first),
            1
        );
    }

    #[test]
    fn names_read_back() {
        for badge in BadgeId::ALL {
            assert_eq!(parse_badge(&badge_name(badge)), Some(badge));
        }
        for kind in [
            GoalKind::BeatGames,
            GoalKind::PlayHours,
            GoalKind::PlayNewGames,
        ] {
            assert_eq!(parse_kind(kind_name(kind)), Some(kind));
        }
    }
}
