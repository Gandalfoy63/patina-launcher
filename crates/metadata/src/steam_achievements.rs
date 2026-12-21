//! Steam achievements through the Steam Web API. The full list needs the
//! user's own Web API key; the search and the global unlock rates do not.
//! The key travels only in the query of HTTPS requests to Steam, and is
//! never logged: request errors are reported without their URL.

use std::collections::HashMap;

use serde::Deserialize;

use crate::{MetadataError, Result, check_status};

const API: &str = "https://api.steampowered.com/ISteamUserStats";
const SEARCH_URL: &str = "https://store.steampowered.com/api/storesearch/";

/// One achievement from the game's schema.
#[derive(Debug, Clone, PartialEq)]
pub struct SchemaAchievement {
    pub api_name: String,
    pub title: String,
    pub description: Option<String>,
    pub is_hidden: bool,
    pub icon_url: Option<String>,
    pub icon_locked_url: Option<String>,
}

/// An achievement a player has, with its unlock time (0 when Steam does not
/// know it).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PlayerUnlock {
    pub api_name: String,
    pub unlocked_at: i64,
}

/// Steam's language names for the UI languages.
pub fn api_language(language: &str) -> &'static str {
    if language.starts_with("fr") {
        "french"
    } else {
        "english"
    }
}

fn strip_url(error: reqwest::Error) -> MetadataError {
    MetadataError::Network(error.without_url())
}

async fn get(http: &reqwest::Client, url: &str, query: &[(&str, &str)]) -> Result<String> {
    let response = http.get(url).query(query).send().await.map_err(strip_url)?;
    let response = check_status(response).map_err(|error| match error {
        MetadataError::Network(error) => strip_url(error),
        other => other,
    })?;
    response.text().await.map_err(strip_url)
}

/// Apps whose store name matches the search, as `(app id, name)`.
pub async fn search(http: &reqwest::Client, title: &str) -> Result<Vec<(String, String)>> {
    let body = get(
        http,
        SEARCH_URL,
        &[("term", title), ("l", "english"), ("cc", "US")],
    )
    .await?;
    parse_search(&body)
}

pub fn parse_search(body: &str) -> Result<Vec<(String, String)>> {
    #[derive(Deserialize)]
    struct Found {
        #[serde(default)]
        items: Vec<Item>,
    }
    #[derive(Deserialize)]
    struct Item {
        #[serde(rename = "type", default)]
        kind: String,
        id: u64,
        name: String,
    }
    let found: Found =
        serde_json::from_str(body).map_err(|error| MetadataError::Format(error.to_string()))?;
    Ok(found
        .items
        .into_iter()
        .filter(|item| item.kind == "app")
        .map(|item| (item.id.to_string(), item.name))
        .collect())
}

pub async fn schema(
    http: &reqwest::Client,
    key: &str,
    app_id: &str,
    language: &str,
) -> Result<Vec<SchemaAchievement>> {
    let url = format!("{API}/GetSchemaForGame/v2/");
    let body = get(
        http,
        &url,
        &[
            ("key", key),
            ("appid", app_id),
            ("l", api_language(language)),
        ],
    )
    .await?;
    parse_schema(&body)
}

pub fn parse_schema(body: &str) -> Result<Vec<SchemaAchievement>> {
    #[derive(Deserialize)]
    struct Body {
        #[serde(default)]
        game: Game,
    }
    #[derive(Deserialize, Default)]
    struct Game {
        #[serde(rename = "availableGameStats", default)]
        stats: Stats,
    }
    #[derive(Deserialize, Default)]
    struct Stats {
        #[serde(default)]
        achievements: Vec<Entry>,
    }
    #[derive(Deserialize)]
    struct Entry {
        name: String,
        #[serde(rename = "displayName", default)]
        display_name: Option<String>,
        #[serde(default)]
        description: Option<String>,
        #[serde(default)]
        hidden: u8,
        #[serde(default)]
        icon: Option<String>,
        #[serde(default)]
        icongray: Option<String>,
    }
    let parsed: Body =
        serde_json::from_str(body).map_err(|error| MetadataError::Format(error.to_string()))?;
    Ok(parsed
        .game
        .stats
        .achievements
        .into_iter()
        .map(|entry| SchemaAchievement {
            title: entry
                .display_name
                .filter(|name| !name.trim().is_empty())
                .unwrap_or_else(|| entry.name.clone()),
            api_name: entry.name,
            description: entry.description.filter(|text| !text.trim().is_empty()),
            is_hidden: entry.hidden != 0,
            icon_url: entry.icon.filter(|url| url.starts_with("https://")),
            icon_locked_url: entry.icongray.filter(|url| url.starts_with("https://")),
        })
        .collect())
}

/// Share of players with each achievement, in percent. Needs no key.
pub async fn global_percentages(
    http: &reqwest::Client,
    app_id: &str,
) -> Result<HashMap<String, f32>> {
    let url = format!("{API}/GetGlobalAchievementPercentagesForApp/v2/");
    let body = get(http, &url, &[("gameid", app_id)]).await?;
    parse_percentages(&body)
}

pub fn parse_percentages(body: &str) -> Result<HashMap<String, f32>> {
    #[derive(Deserialize)]
    struct Body {
        achievementpercentages: Percentages,
    }
    #[derive(Deserialize)]
    struct Percentages {
        #[serde(default)]
        achievements: Vec<Entry>,
    }
    #[derive(Deserialize)]
    struct Entry {
        name: String,
        percent: serde_json::Value,
    }
    let parsed: Body =
        serde_json::from_str(body).map_err(|error| MetadataError::Format(error.to_string()))?;
    Ok(parsed
        .achievementpercentages
        .achievements
        .into_iter()
        .filter_map(|entry| {
            // Steam sends the rate as a string ("76.6") or a number.
            let percent = match &entry.percent {
                serde_json::Value::String(text) => text.parse().ok(),
                serde_json::Value::Number(number) => number.as_f64().map(|value| value as f32),
                _ => None,
            }?;
            Some((entry.name, percent))
        })
        .collect())
}

/// What the player has unlocked. Steam refuses when the profile's game
/// details are private.
pub async fn player_unlocks(
    http: &reqwest::Client,
    key: &str,
    steam_id: &str,
    app_id: &str,
) -> Result<Vec<PlayerUnlock>> {
    let url = format!("{API}/GetPlayerAchievements/v1/");
    let response = http
        .get(url)
        .query(&[("key", key), ("steamid", steam_id), ("appid", app_id)])
        .send()
        .await
        .map_err(strip_url)?;
    // A private profile answers 403 with a JSON body that says so.
    if response.status() == reqwest::StatusCode::FORBIDDEN {
        return Err(MetadataError::Format(
            "the Steam profile's game details are private".to_owned(),
        ));
    }
    let response = check_status(response).map_err(|error| match error {
        MetadataError::Network(error) => strip_url(error),
        other => other,
    })?;
    parse_player(&response.text().await.map_err(strip_url)?)
}

pub fn parse_player(body: &str) -> Result<Vec<PlayerUnlock>> {
    #[derive(Deserialize)]
    struct Body {
        playerstats: Stats,
    }
    #[derive(Deserialize)]
    struct Stats {
        #[serde(default)]
        success: bool,
        #[serde(default)]
        error: Option<String>,
        #[serde(default)]
        achievements: Vec<Entry>,
    }
    #[derive(Deserialize)]
    struct Entry {
        apiname: String,
        #[serde(default)]
        achieved: u8,
        #[serde(default)]
        unlocktime: i64,
    }
    let parsed: Body =
        serde_json::from_str(body).map_err(|error| MetadataError::Format(error.to_string()))?;
    if !parsed.playerstats.success {
        return Err(MetadataError::Format(
            parsed
                .playerstats
                .error
                .unwrap_or_else(|| "Steam did not share the achievements".to_owned()),
        ));
    }
    Ok(parsed
        .playerstats
        .achievements
        .into_iter()
        .filter(|entry| entry.achieved != 0)
        .map(|entry| PlayerUnlock {
            api_name: entry.apiname,
            unlocked_at: entry.unlocktime,
        })
        .collect())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reads_the_store_search() {
        // Trimmed from a real answer.
        let body = r#"{"total":2,"items":[{"type":"app","name":"Hollow Knight","id":367520,"price":{"currency":"USD","initial":1499,"final":749}},{"type":"bundle","name":"Hollow Knight Bundle","id":9}]}"#;
        assert_eq!(
            parse_search(body).unwrap(),
            [("367520".to_owned(), "Hollow Knight".to_owned())]
        );
    }

    #[test]
    fn reads_global_rates_as_strings_or_numbers() {
        // The string form is from a real answer.
        let body = r#"{"achievementpercentages":{"achievements":[{"name":"CHARMED","percent":"76.6"},{"name":"FK_DEFEAT","percent":71.2}]}}"#;
        let rates = parse_percentages(body).unwrap();
        assert!((rates["CHARMED"] - 76.6).abs() < 0.01);
        assert!((rates["FK_DEFEAT"] - 71.2).abs() < 0.01);
    }

    #[test]
    fn reads_the_schema_and_falls_back_to_the_api_name() {
        let body = r#"{"game":{"gameName":"Game","availableGameStats":{"achievements":[
            {"name":"CHARMED","defaultvalue":0,"displayName":"Charmed","hidden":0,"description":"Acquire a charm.","icon":"https://cdn.example/a.jpg","icongray":"https://cdn.example/b.jpg"},
            {"name":"SECRET","defaultvalue":0,"displayName":"","hidden":1,"icon":"http://insecure/x.jpg"}]}}}"#;
        let achievements = parse_schema(body).unwrap();
        assert_eq!(achievements[0].title, "Charmed");
        assert_eq!(
            achievements[0].icon_locked_url.as_deref(),
            Some("https://cdn.example/b.jpg")
        );
        assert_eq!(achievements[1].title, "SECRET");
        assert!(achievements[1].is_hidden);
        assert_eq!(achievements[1].description, None);
        assert_eq!(
            achievements[1].icon_url, None,
            "only HTTPS images are shown"
        );
        assert!(
            parse_schema(r#"{"game":{}}"#).unwrap().is_empty(),
            "a game without achievements"
        );
    }

    #[test]
    fn keeps_only_unlocked_achievements() {
        let body = r#"{"playerstats":{"steamID":"1","gameName":"Game","achievements":[
            {"apiname":"CHARMED","achieved":1,"unlocktime":1700000000},
            {"apiname":"SECRET","achieved":0,"unlocktime":0}],"success":true}}"#;
        assert_eq!(
            parse_player(body).unwrap(),
            [PlayerUnlock {
                api_name: "CHARMED".to_owned(),
                unlocked_at: 1_700_000_000
            }]
        );
        let refused = r#"{"playerstats":{"error":"Profile is not public","success":false}}"#;
        assert!(
            matches!(parse_player(refused), Err(MetadataError::Format(message)) if message == "Profile is not public")
        );
    }
}
