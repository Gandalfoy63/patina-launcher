//! Choosing what to play (section 8.16): the "What should I play?" picker,
//! backlog roulette and "Not tonight". Everything comes from the local
//! library: genres, tags, completion and the user's own sessions.

use std::collections::HashSet;

use serde::{Deserialize, Serialize};
use sqlx::SqlitePool;
use ts_rs::TS;

use crate::db::now_seconds;
use crate::error::CommandResult;
use crate::model::GameSummary;
use patina_recommend::Completion;

/// How many games the picker suggests at once.
pub const PICK_COUNT: usize = 3;
/// "Not tonight" hides a game for this long.
const SKIP_SECONDS: i64 = 12 * 60 * 60;
/// Sessions under this long are launches that went nowhere, not play.
const MIN_SESSION_SECONDS: i64 = 120;
/// An average needs this many real sessions to mean anything.
pub const MIN_SESSIONS_FOR_AVERAGE: i64 = 2;
/// A game whose sessions run longer than the time available by this
/// factor does not fit.
const TOO_LONG_FACTOR: f64 = 1.5;
/// Games played less than this count as untouched for the roulette.
const UNTOUCHED_MINUTES: i32 = 60;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "snake_case")]
#[ts(export)]
pub enum Mood {
    Relaxed,
    Intense,
    Story,
    Competitive,
}

impl Mood {
    /// Words in genres and tags (IGDB, Steam) that fit the mood.
    fn words(self) -> &'static [&'static str] {
        match self {
            Mood::Relaxed => &[
                "puzzle",
                "simulat",
                "casual",
                "relaxing",
                "cozy",
                "farming",
                "point-and-click",
                "card & board",
                "building",
                "sandbox",
                "exploration",
            ],
            Mood::Intense => &[
                "shooter",
                "fighting",
                "hack and slash",
                "action",
                "horror",
                "survival",
                "bullet hell",
                "rogue",
                "souls",
                "platform",
            ],
            Mood::Story => &[
                "role-playing",
                "rpg",
                "adventure",
                "story rich",
                "visual novel",
                "drama",
                "mystery",
                "narrat",
                "choices matter",
            ],
            Mood::Competitive => &[
                "fighting",
                "sport",
                "racing",
                "moba",
                "strategy",
                "pvp",
                "competitive",
                "battle royale",
                "esports",
                "tactical",
            ],
        }
    }
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "snake_case")]
#[ts(export)]
pub enum Players {
    #[default]
    Any,
    Solo,
    Together,
}

const TOGETHER_WORDS: &[&str] = &[
    "co-op",
    "coop",
    "co-operative",
    "multiplayer",
    "split screen",
    "split-screen",
    "party",
    "local multiplayer",
];
/// Games that need other people online, never offered for solo play.
const ONLINE_ONLY_WORDS: &[&str] = &["massively multiplayer", "mmo", "moba", "battle royale"];

#[derive(Debug, Clone, Default, Deserialize, TS)]
#[serde(default)]
#[ts(export)]
pub struct PickRequest {
    pub mood: Option<Mood>,
    /// Time available; `None` for "no limit".
    pub minutes: Option<u32>,
    pub players: Players,
    /// Games already suggested, left out of a reroll.
    pub seen: Vec<String>,
    /// From the UI, so each reroll orders equal games differently.
    pub seed: u32,
}

/// Why a game was suggested, shown beside it.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, TS)]
#[serde(rename_all = "snake_case")]
#[ts(export)]
pub enum PickReason {
    FitsMood,
    FitsTime,
    Playing,
    Backlog,
    Installed,
}

#[derive(Debug, Clone, Serialize, TS)]
#[ts(export)]
pub struct PickedGame {
    pub game: GameSummary,
    pub reasons: Vec<PickReason>,
    pub average_session_minutes: Option<i32>,
}

/// What the picker knows about one library game.
#[derive(Debug, Clone)]
pub struct Candidate {
    pub summary: GameSummary,
    /// Genres and tags, lowercase.
    pub words: Vec<String>,
    pub completion: Option<Completion>,
    pub average_session_minutes: Option<i32>,
}

impl Candidate {
    fn has_any(&self, wanted: &[&str]) -> bool {
        self.words
            .iter()
            .any(|word| wanted.iter().any(|wanted| word.contains(wanted)))
    }

    fn is_finished(&self) -> bool {
        matches!(
            self.completion,
            Some(Completion::Beaten | Completion::Abandoned)
        )
    }
}

/// Equal games are ordered by this, so a reroll shuffles them.
fn shuffle_key(seed: u32, game_id: &str) -> u64 {
    let mut hasher = blake3::Hasher::new();
    hasher.update(&seed.to_le_bytes());
    hasher.update(game_id.as_bytes());
    let bytes = hasher.finalize();
    u64::from_le_bytes(bytes.as_bytes()[..8].try_into().expect("8 bytes"))
}

/// Scores a game for the request, or `None` when it does not fit.
fn score(candidate: &Candidate, request: &PickRequest) -> Option<(i32, Vec<PickReason>)> {
    if candidate.is_finished() {
        return None;
    }
    let mut points = 0;
    let mut reasons = Vec::new();
    if let Some(mood) = request.mood {
        let matched = candidate
            .words
            .iter()
            .filter(|word| mood.words().iter().any(|wanted| word.contains(wanted)))
            .count();
        if matched == 0 {
            return None;
        }
        points += 10 * i32::try_from(matched.min(3)).unwrap_or(3);
        reasons.push(PickReason::FitsMood);
    }
    match request.players {
        Players::Any => {}
        Players::Solo if candidate.has_any(ONLINE_ONLY_WORDS) => return None,
        Players::Solo => {}
        Players::Together if !candidate.has_any(TOGETHER_WORDS) => return None,
        Players::Together => points += 5,
    }
    if let (Some(available), Some(average)) = (request.minutes, candidate.average_session_minutes) {
        if f64::from(average) > f64::from(available) * TOO_LONG_FACTOR {
            return None;
        }
        if u32::try_from(average).is_ok_and(|average| average <= available) {
            points += 6;
            reasons.push(PickReason::FitsTime);
        }
    }
    match candidate.completion {
        Some(Completion::Playing) => {
            points += 6;
            reasons.push(PickReason::Playing);
        }
        Some(Completion::Backlog) => {
            points += 4;
            reasons.push(PickReason::Backlog);
        }
        _ => {}
    }
    if candidate.summary.is_installed {
        points += 8;
        reasons.push(PickReason::Installed);
    }
    Some((points, reasons))
}

/// The best few games for the request. When every fitting game was already
/// seen, the seen ones come back rather than nothing.
pub fn pick(candidates: &[Candidate], request: &PickRequest) -> Vec<PickedGame> {
    let seen: HashSet<&str> = request.seen.iter().map(String::as_str).collect();
    let mut scored: Vec<(i32, u64, &Candidate, Vec<PickReason>)> = candidates
        .iter()
        .filter_map(|candidate| {
            let (points, reasons) = score(candidate, request)?;
            Some((
                points,
                shuffle_key(request.seed, &candidate.summary.id),
                candidate,
                reasons,
            ))
        })
        .collect();
    let fresh_count = scored
        .iter()
        .filter(|(_, _, candidate, _)| !seen.contains(candidate.summary.id.as_str()))
        .count();
    if fresh_count > 0 {
        scored.retain(|(_, _, candidate, _)| !seen.contains(candidate.summary.id.as_str()));
    }
    scored.sort_by_key(|(points, key, _, _)| (std::cmp::Reverse(*points), *key));
    scored
        .into_iter()
        .take(PICK_COUNT)
        .map(|(_, _, candidate, reasons)| PickedGame {
            game: candidate.summary.clone(),
            reasons,
            average_session_minutes: candidate.average_session_minutes,
        })
        .collect()
}

/// One random untouched game from the backlog: games marked backlog first,
/// else owned games barely played and not finished.
pub fn roulette(candidates: &[Candidate], seen: &[String], seed: u32) -> Option<PickedGame> {
    let seen: HashSet<&str> = seen.iter().map(String::as_str).collect();
    let marked: Vec<&Candidate> = candidates
        .iter()
        .filter(|candidate| candidate.completion == Some(Completion::Backlog))
        .collect();
    let pool: Vec<&Candidate> = if marked.is_empty() {
        candidates
            .iter()
            .filter(|candidate| {
                !candidate.is_finished() && candidate.summary.playtime_minutes < UNTOUCHED_MINUTES
            })
            .collect()
    } else {
        marked
    };
    let fresh: Vec<&Candidate> = pool
        .iter()
        .copied()
        .filter(|candidate| !seen.contains(candidate.summary.id.as_str()))
        .collect();
    let choices = if fresh.is_empty() { pool } else { fresh };
    let chosen = choices
        .into_iter()
        .min_by_key(|candidate| shuffle_key(seed, &candidate.summary.id))?;
    let mut reasons = vec![PickReason::Backlog];
    if chosen.summary.is_installed {
        reasons.push(PickReason::Installed);
    }
    Some(PickedGame {
        game: chosen.summary.clone(),
        reasons,
        average_session_minutes: chosen.average_session_minutes,
    })
}

/// The library as the picker sees it, without games set aside tonight.
pub async fn candidates(pool: &SqlitePool, profile_id: &str) -> CommandResult<Vec<Candidate>> {
    let summaries = crate::library::list_summaries(pool, profile_id).await?;
    let now = now_seconds();
    let rows = sqlx::query!(
        r#"SELECT g.id AS "id!", g.genres, g.tags,
                  (SELECT c.status FROM completion c WHERE c.game_id = g.id AND c.profile_id = ?1) AS status,
                  EXISTS (SELECT 1 FROM picker_skips k
                          WHERE k.game_id = g.id AND k.profile_id = ?1 AND k.until > ?2) AS "is_skipped!: bool"
           FROM games g"#,
        profile_id,
        now
    )
    .fetch_all(pool)
    .await?;
    let averages = average_session_minutes(pool, profile_id).await?;
    let extra: std::collections::HashMap<String, _> =
        rows.into_iter().map(|row| (row.id.clone(), row)).collect();
    Ok(summaries
        .into_iter()
        .filter_map(|summary| {
            let row = extra.get(&summary.id)?;
            if row.is_skipped {
                return None;
            }
            let mut words: Vec<String> = serde_json::from_str::<Vec<String>>(&row.genres)
                .unwrap_or_default()
                .into_iter()
                .chain(crate::library::parse_tags(&row.tags))
                .map(|word| word.to_lowercase())
                .collect();
            words.dedup();
            Some(Candidate {
                average_session_minutes: averages.get(&summary.id).copied(),
                completion: row
                    .status
                    .as_deref()
                    .and_then(crate::discover::parse_completion),
                words,
                summary,
            })
        })
        .collect())
}

/// Each game's average session length from the user's own sessions, for
/// games with enough of them.
pub async fn average_session_minutes(
    pool: &SqlitePool,
    profile_id: &str,
) -> CommandResult<std::collections::HashMap<String, i32>> {
    let rows = sqlx::query!(
        r#"SELECT game_id AS "game_id!", avg(duration_seconds) AS "average!: f64", count(*) AS "count!: i64"
           FROM play_sessions WHERE profile_id = ? AND duration_seconds >= ?
           GROUP BY game_id"#,
        profile_id,
        MIN_SESSION_SECONDS
    )
    .fetch_all(pool)
    .await?;
    Ok(rows
        .into_iter()
        .filter(|row| row.count >= MIN_SESSIONS_FOR_AVERAGE)
        .map(|row| (row.game_id, (row.average / 60.0).round() as i32))
        .collect())
}

/// "Not tonight": hides the game from the picker and the roulette for a while.
pub async fn skip_tonight(pool: &SqlitePool, profile_id: &str, game_id: &str) -> CommandResult<()> {
    let until = now_seconds() + SKIP_SECONDS;
    sqlx::query!(
        "INSERT INTO picker_skips (profile_id, game_id, until) VALUES (?, ?, ?)
         ON CONFLICT (profile_id, game_id) DO UPDATE SET until = excluded.until",
        profile_id,
        game_id,
        until
    )
    .execute(pool)
    .await?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use patina_core::platform::Platform;

    use super::*;

    fn candidate(id: &str, words: &[&str], completion: Option<Completion>) -> Candidate {
        Candidate {
            summary: GameSummary {
                id: id.to_owned(),
                game_key: id.to_owned(),
                title: id.to_owned(),
                sort_title: id.to_owned(),
                platform: Platform::Pc,
                stores: Vec::new(),
                is_installed: true,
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
                genres: Vec::new(),
                release_year: None,
                average_session_minutes: None,
                multiplayer: None,
                series: Vec::new(),
            },
            words: words.iter().map(|word| word.to_string()).collect(),
            completion,
            average_session_minutes: None,
        }
    }

    fn ids(picked: &[PickedGame]) -> Vec<&str> {
        picked.iter().map(|game| game.game.id.as_str()).collect()
    }

    #[test]
    fn mood_and_players_narrow_the_picks() {
        let games = [
            candidate("puzzle", &["puzzle"], None),
            candidate("shooter", &["shooter", "co-op"], None),
            candidate(
                "mmo",
                &["role-playing (rpg)", "massively multiplayer"],
                None,
            ),
            candidate("novel", &["visual novel"], None),
        ];
        let relaxed = PickRequest {
            mood: Some(Mood::Relaxed),
            ..PickRequest::default()
        };
        assert_eq!(ids(&pick(&games, &relaxed)), ["puzzle"]);
        let together = PickRequest {
            players: Players::Together,
            ..PickRequest::default()
        };
        // Massively multiplayer games are played together too.
        let together_picks = pick(&games, &together);
        let mut together_ids = ids(&together_picks);
        together_ids.sort_unstable();
        assert_eq!(together_ids, ["mmo", "shooter"]);
        let solo_story = PickRequest {
            mood: Some(Mood::Story),
            players: Players::Solo,
            ..PickRequest::default()
        };
        assert_eq!(ids(&pick(&games, &solo_story)), ["novel"]);
    }

    #[test]
    fn long_sessions_do_not_fit_a_short_evening_and_finished_games_never_come_back() {
        let mut long = candidate("long", &["action"], None);
        long.average_session_minutes = Some(120);
        let mut short = candidate("short", &["action"], None);
        short.average_session_minutes = Some(20);
        let unknown = candidate("unknown", &["action"], None);
        let beaten = candidate("beaten", &["action"], Some(Completion::Beaten));
        let request = PickRequest {
            minutes: Some(30),
            ..PickRequest::default()
        };
        let picked = pick(&[long, short, unknown, beaten], &request);
        // The game known to fit ranks above the unknown one.
        assert_eq!(ids(&picked), ["short", "unknown"]);
        assert_eq!(
            picked[0].reasons,
            [PickReason::FitsTime, PickReason::Installed]
        );
    }

    #[test]
    fn a_reroll_leaves_out_what_was_seen_until_nothing_else_fits() {
        let games: Vec<Candidate> = ["a", "b", "c", "d", "e"]
            .iter()
            .map(|id| candidate(id, &["puzzle"], None))
            .collect();
        let first = pick(&games, &PickRequest::default());
        assert_eq!(first.len(), PICK_COUNT);
        let seen: Vec<String> = ids(&first).iter().map(|id| id.to_string()).collect();
        let second = pick(
            &games,
            &PickRequest {
                seen: seen.clone(),
                seed: 1,
                ..PickRequest::default()
            },
        );
        assert_eq!(second.len(), 2);
        assert!(
            ids(&second)
                .iter()
                .all(|id| !seen.contains(&id.to_string()))
        );
        let everything: Vec<String> = games.iter().map(|game| game.summary.id.clone()).collect();
        let again = pick(
            &games,
            &PickRequest {
                seen: everything,
                ..PickRequest::default()
            },
        );
        assert_eq!(again.len(), PICK_COUNT);
    }

    #[test]
    fn the_roulette_prefers_marked_backlog_games() {
        let marked = candidate("marked", &[], Some(Completion::Backlog));
        let untouched = candidate("untouched", &[], None);
        let mut played = candidate("played", &[], None);
        played.summary.playtime_minutes = 600;
        let games = [marked, untouched, played];
        assert_eq!(roulette(&games, &[], 7).unwrap().game.id, "marked");
        // Without marked games, untouched ones are the backlog.
        assert_eq!(roulette(&games[1..], &[], 7).unwrap().game.id, "untouched");
        assert!(roulette(&games[2..], &[], 7).is_none());
        // A reroll with everything seen still answers.
        assert_eq!(
            roulette(&games, &["marked".to_owned()], 7).unwrap().game.id,
            "marked"
        );
    }
}
