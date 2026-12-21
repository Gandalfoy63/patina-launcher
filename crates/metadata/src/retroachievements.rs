//! RetroAchievements Web API, with the user's own username and key. The key
//! travels in the query string (`y`), as the API requires, so request
//! errors are reported without their URL.

use std::collections::HashMap;

use serde::Deserialize;

use crate::{MetadataError, Result, check_status};

const API: &str = "https://retroachievements.org/API";
const BADGES: &str = "https://media.retroachievements.org/Badge";

#[derive(Debug, Clone, PartialEq)]
pub struct RetroAchievement {
    pub id: u64,
    pub title: String,
    pub description: Option<String>,
    pub points: i64,
    pub badge_url: Option<String>,
    pub badge_locked_url: Option<String>,
    /// Share of the game's players who have it, in percent.
    pub percent: Option<f32>,
    pub unlocked_at: Option<i64>,
    pub is_hardcore: bool,
    pub display_order: i64,
}

fn strip_url(error: reqwest::Error) -> MetadataError {
    MetadataError::Network(error.without_url())
}

async fn get(http: &reqwest::Client, endpoint: &str, query: &[(&str, &str)]) -> Result<String> {
    let url = format!("{API}/{endpoint}");
    let response = http.get(url).query(query).send().await.map_err(strip_url)?;
    let response = check_status(response).map_err(|error| match error {
        MetadataError::Network(error) => strip_url(error),
        other => other,
    })?;
    response.text().await.map_err(strip_url)
}

/// Every supported ROM hash of a console, mapped to its game id. The list
/// is large: the caller keeps it.
pub async fn console_hashes(http: &reqwest::Client, key: &str, console_id: u32) -> Result<String> {
    let console = console_id.to_string();
    get(
        http,
        "API_GetGameList.php",
        &[("y", key), ("i", &console), ("h", "1"), ("f", "1")],
    )
    .await
}

pub fn parse_console_hashes(body: &str) -> Result<HashMap<String, u64>> {
    #[derive(Deserialize)]
    struct Game {
        #[serde(alias = "id")]
        #[serde(rename = "ID")]
        id: u64,
        #[serde(rename = "Hashes", alias = "hashes", default)]
        hashes: Vec<String>,
    }
    let games: Vec<Game> =
        serde_json::from_str(body).map_err(|error| MetadataError::Format(error.to_string()))?;
    Ok(games
        .into_iter()
        .flat_map(|game| {
            game.hashes
                .into_iter()
                .map(move |hash| (hash.to_ascii_lowercase(), game.id))
        })
        .collect())
}

pub async fn game_progress(
    http: &reqwest::Client,
    key: &str,
    user: &str,
    game_id: u64,
) -> Result<Vec<RetroAchievement>> {
    let game = game_id.to_string();
    let body = get(
        http,
        "API_GetGameInfoAndUserProgress.php",
        &[("y", key), ("u", user), ("g", &game)],
    )
    .await?;
    parse_game_progress(&body)
}

pub fn parse_game_progress(body: &str) -> Result<Vec<RetroAchievement>> {
    #[derive(Deserialize)]
    struct Game {
        #[serde(rename = "NumDistinctPlayers", default)]
        players: Option<serde_json::Value>,
        #[serde(rename = "Achievements", default)]
        achievements: Option<serde_json::Value>,
    }
    #[derive(Deserialize)]
    struct Entry {
        #[serde(rename = "ID")]
        id: u64,
        #[serde(rename = "Title")]
        title: String,
        #[serde(rename = "Description", default)]
        description: Option<String>,
        #[serde(rename = "Points", default)]
        points: i64,
        #[serde(rename = "BadgeName", default)]
        badge_name: Option<String>,
        #[serde(rename = "NumAwarded", default)]
        awarded: Option<serde_json::Value>,
        #[serde(rename = "DateEarned", default)]
        earned: Option<String>,
        #[serde(rename = "DateEarnedHardcore", default)]
        earned_hardcore: Option<String>,
        #[serde(rename = "DisplayOrder", default)]
        display_order: i64,
    }
    let game: Game =
        serde_json::from_str(body).map_err(|error| MetadataError::Format(error.to_string()))?;
    let players = game
        .players
        .as_ref()
        .and_then(number)
        .filter(|players| *players > 0.0);
    // An object keyed by id; an empty game sends an empty array.
    let entries: Vec<Entry> = match game.achievements {
        Some(serde_json::Value::Object(map)) => map
            .into_values()
            .map(serde_json::from_value)
            .collect::<std::result::Result<_, _>>()
            .map_err(|error| MetadataError::Format(error.to_string()))?,
        _ => Vec::new(),
    };
    let mut achievements: Vec<RetroAchievement> = entries
        .into_iter()
        .map(|entry| {
            let badge = entry.badge_name.filter(|name| {
                !name.is_empty() && name.bytes().all(|byte| byte.is_ascii_alphanumeric())
            });
            let hardcore_at = entry
                .earned_hardcore
                .as_deref()
                .and_then(patina_core::dates::parse_iso_datetime);
            let softcore_at = entry
                .earned
                .as_deref()
                .and_then(patina_core::dates::parse_iso_datetime);
            let awarded = entry.awarded.as_ref().and_then(number);
            RetroAchievement {
                id: entry.id,
                title: entry.title,
                description: entry.description.filter(|text| !text.trim().is_empty()),
                points: entry.points,
                badge_url: badge.as_ref().map(|name| format!("{BADGES}/{name}.png")),
                badge_locked_url: badge
                    .as_ref()
                    .map(|name| format!("{BADGES}/{name}_lock.png")),
                percent: awarded
                    .zip(players)
                    .map(|(awarded, players)| (awarded / players * 100.0) as f32),
                unlocked_at: hardcore_at.or(softcore_at),
                is_hardcore: hardcore_at.is_some(),
                display_order: entry.display_order,
            }
        })
        .collect();
    achievements.sort_by_key(|achievement| (achievement.display_order, achievement.id));
    Ok(achievements)
}

/// RetroAchievements sends some counts as numbers and some as strings.
fn number(value: &serde_json::Value) -> Option<f64> {
    match value {
        serde_json::Value::Number(number) => number.as_f64(),
        serde_json::Value::String(text) => text.parse().ok(),
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn maps_every_hash_to_its_game() {
        let body = r#"[{"Title":"Game A","ID":1,"ConsoleID":7,"Hashes":["ABC123","def456"]},{"Title":"Game B","ID":2,"Hashes":[]}]"#;
        let hashes = parse_console_hashes(body).unwrap();
        assert_eq!(hashes.get("abc123"), Some(&1));
        assert_eq!(hashes.get("def456"), Some(&1));
        assert_eq!(hashes.len(), 2);
    }

    #[test]
    fn reads_progress_with_hardcore_first() {
        // Field names as in the API docs' example.
        let body = r#"{"ID":14402,"Title":"Game","NumDistinctPlayers":200,"Achievements":{
            "2":{"ID":2,"NumAwarded":50,"NumAwardedHardcore":20,"Title":"Second","Description":"Do two.","Points":10,"BadgeName":"85541","DisplayOrder":2},
            "1":{"ID":1,"NumAwarded":"100","Title":"First","Description":"Do one.","Points":5,"BadgeName":"250336","DisplayOrder":1,
                 "DateEarned":"2024-01-02 10:00:00","DateEarnedHardcore":"2024-01-01 09:00:00"}}}"#;
        let achievements = parse_game_progress(body).unwrap();
        assert_eq!(achievements[0].title, "First");
        assert!(achievements[0].is_hardcore);
        assert_eq!(
            achievements[0].unlocked_at,
            patina_core::dates::parse_iso_datetime("2024-01-01T09:00:00")
        );
        assert_eq!(
            achievements[0].badge_url.as_deref(),
            Some("https://media.retroachievements.org/Badge/250336.png")
        );
        assert_eq!(achievements[0].percent, Some(50.0));
        assert_eq!(achievements[1].unlocked_at, None);
        assert_eq!(
            achievements[1].badge_locked_url.as_deref(),
            Some("https://media.retroachievements.org/Badge/85541_lock.png")
        );
    }

    #[test]
    fn a_game_without_achievements_is_empty_and_odd_badges_are_dropped() {
        assert!(
            parse_game_progress(r#"{"ID":1,"Achievements":[]}"#)
                .unwrap()
                .is_empty()
        );
        let body = r#"{"Achievements":{"1":{"ID":1,"Title":"x","BadgeName":"../../evil"}}}"#;
        assert_eq!(parse_game_progress(body).unwrap()[0].badge_url, None);
    }
}
