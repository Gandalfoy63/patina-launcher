//! The games a Steam account owns, installed or not, through the Steam Web
//! API with the user's own key. The key travels only in the query of an
//! HTTPS request to Steam and is never logged: errors drop their URL.

use serde::Deserialize;

use patina_core::sources::SourceRequest;

use crate::source::Source;
use crate::{MetadataError, Result};

/// One owned game.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct OwnedGame {
    pub app_id: u32,
    pub name: String,
    pub playtime_minutes: u64,
    /// Unix seconds; `None` when never played.
    pub last_played: Option<i64>,
}

/// Every game the account owns, free games it played included. A private
/// profile answers with an empty list, which Steam does not tell apart.
pub async fn owned_games(source: &impl Source, steam_id: &str) -> Result<Vec<OwnedGame>> {
    let request = SourceRequest::SteamOwned {
        steam_id: steam_id.to_owned(),
    };
    parse_owned(&source.ask(&request).await?)
}

/// The account's public name.
pub async fn player_name(source: &impl Source, steam_id: &str) -> Result<Option<String>> {
    let request = SourceRequest::SteamPlayer {
        steam_id: steam_id.to_owned(),
    };
    parse_player_name(&source.ask(&request).await?)
}

pub fn parse_player_name(body: &str) -> Result<Option<String>> {
    #[derive(Deserialize)]
    struct Body {
        response: Players,
    }
    #[derive(Deserialize)]
    struct Players {
        #[serde(default)]
        players: Vec<Player>,
    }
    #[derive(Deserialize)]
    struct Player {
        #[serde(default)]
        personaname: String,
    }
    let body: Body =
        serde_json::from_str(body).map_err(|error| MetadataError::Format(error.to_string()))?;
    Ok(body
        .response
        .players
        .into_iter()
        .map(|player| player.personaname.trim().to_owned())
        .find(|name| !name.is_empty()))
}

pub fn parse_owned(body: &str) -> Result<Vec<OwnedGame>> {
    #[derive(Deserialize)]
    struct Body {
        response: Owned,
    }
    #[derive(Deserialize)]
    struct Owned {
        #[serde(default)]
        games: Vec<Game>,
    }
    #[derive(Deserialize)]
    struct Game {
        appid: u32,
        #[serde(default)]
        name: Option<String>,
        #[serde(default)]
        playtime_forever: u64,
        #[serde(default)]
        rtime_last_played: i64,
    }
    let body: Body =
        serde_json::from_str(body).map_err(|error| MetadataError::Format(error.to_string()))?;
    Ok(body
        .response
        .games
        .into_iter()
        // Without app info there is no title to show.
        .filter_map(|game| {
            let name = game
                .name
                .map(|name| name.trim().to_owned())
                .filter(|name| !name.is_empty())?;
            Some(OwnedGame {
                app_id: game.appid,
                name,
                playtime_minutes: game.playtime_forever,
                last_played: (game.rtime_last_played > 0).then_some(game.rtime_last_played),
            })
        })
        .collect())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reads_a_player_name() {
        let body = r#"{"response":{"players":[{"steamid":"1","personaname":"Robin"}]}}"#;
        assert_eq!(parse_player_name(body).unwrap().as_deref(), Some("Robin"));
        assert_eq!(
            parse_player_name(r#"{"response":{"players":[]}}"#).unwrap(),
            None
        );
    }

    #[test]
    fn reads_owned_games_and_skips_nameless_ones() {
        let body = r#"{"response":{"game_count":3,"games":[
            {"appid":620,"name":"Portal 2","playtime_forever":754,"rtime_last_played":1700000000,"img_icon_url":"x"},
            {"appid":400,"name":"Portal","playtime_forever":0,"rtime_last_played":0},
            {"appid":1,"playtime_forever":5}
        ]}}"#;
        assert_eq!(
            parse_owned(body).unwrap(),
            [
                OwnedGame {
                    app_id: 620,
                    name: "Portal 2".to_owned(),
                    playtime_minutes: 754,
                    last_played: Some(1_700_000_000),
                },
                OwnedGame {
                    app_id: 400,
                    name: "Portal".to_owned(),
                    playtime_minutes: 0,
                    last_played: None,
                },
            ]
        );
    }

    #[test]
    fn a_private_profile_owns_nothing_visible() {
        assert!(parse_owned(r#"{"response":{}}"#).unwrap().is_empty());
        assert!(parse_owned("not json").is_err());
    }
}
