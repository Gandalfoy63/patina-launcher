//! SteamGridDB artwork (covers, heroes, logos, icons), from its API
//! (`https://www.steamgriddb.com/api/v2`).

use serde::Deserialize;

use patina_core::sources::{ArtGame, ArtKind, MAX_TEXT_CHARS, SourceRequest};

use crate::source::Source;
use crate::{ArtworkUrls, MetadataError, Result};

#[derive(Debug, Deserialize)]
struct Envelope<T> {
    success: bool,
    #[serde(default = "Option::default")]
    data: Option<T>,
}

#[derive(Debug, Deserialize)]
pub struct GameHit {
    pub id: u64,
    pub name: String,
}

#[derive(Debug, Deserialize)]
struct Image {
    url: String,
    #[serde(default)]
    nsfw: bool,
    #[serde(default)]
    humor: bool,
}

fn parse<T: serde::de::DeserializeOwned>(body: &str) -> Result<Option<T>> {
    let envelope: Envelope<T> =
        serde_json::from_str(body).map_err(|error| MetadataError::Format(error.to_string()))?;
    Ok(envelope.data.filter(|_| envelope.success))
}

/// The best SteamGridDB game for `title`: an exact name match, else the first hit.
pub fn pick_game(body: &str, title: &str) -> Result<Option<u64>> {
    let hits: Vec<GameHit> = parse(body)?.unwrap_or_default();
    let exact = hits.iter().find(|hit| hit.name.eq_ignore_ascii_case(title));
    Ok(exact.or(hits.first()).map(|hit| hit.id))
}

/// The first safe image in a list: no adult or joke art.
pub fn first_image(body: &str) -> Result<Option<String>> {
    let images: Vec<Image> = parse(body)?.unwrap_or_default();
    Ok(images
        .into_iter()
        .find(|image| !image.nsfw && !image.humor)
        .map(|image| image.url))
}

/// Which game the artwork is for.
pub enum GameRef<'a> {
    Steam(&'a str),
    Title(&'a str),
}

/// The first image of one kind; a game SteamGridDB does not know has none.
async fn image(source: &impl Source, art: ArtKind, game: ArtGame) -> Result<Option<String>> {
    match source
        .ask(&SourceRequest::SteamGridImages { art, game })
        .await
    {
        Ok(body) => first_image(&body),
        Err(MetadataError::NotFound) => Ok(None),
        Err(error) => Err(error),
    }
}

pub async fn find_artwork(source: &impl Source, game: GameRef<'_>) -> Result<ArtworkUrls> {
    let game = match game {
        GameRef::Steam(app_id) => ArtGame::SteamApp(
            app_id
                .parse()
                .map_err(|_| MetadataError::Format("not a Steam app id".to_owned()))?,
        ),
        GameRef::Title(title) => {
            let request = SourceRequest::SteamGridSearch {
                title: title.chars().take(MAX_TEXT_CHARS).collect(),
            };
            let Some(id) = pick_game(&source.ask(&request).await?, title)? else {
                return Ok(ArtworkUrls::default());
            };
            ArtGame::Grid(id)
        }
    };
    Ok(ArtworkUrls {
        cover: image(source, ArtKind::Cover, game).await?,
        hero: image(source, ArtKind::Hero, game).await?,
        logo: image(source, ArtKind::Logo, game).await?,
        header: image(source, ArtKind::Header, game).await?,
        icon: image(source, ArtKind::Icon, game).await?,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn picks_the_exact_title_first() {
        let body = r#"{"success":true,"data":[{"id":1,"name":"Okami HD","types":[]},{"id":2,"name":"Okami","types":[]}]}"#;
        assert_eq!(pick_game(body, "okami").unwrap(), Some(2));
        assert_eq!(pick_game(body, "Something else").unwrap(), Some(1));
        assert_eq!(
            pick_game(r#"{"success":true,"data":[]}"#, "x").unwrap(),
            None
        );
    }

    #[test]
    fn skips_adult_and_joke_images() {
        let body = r#"{"success":true,"data":[{"id":1,"url":"https://cdn/a.png","nsfw":true,"humor":false},{"id":2,"url":"https://cdn/b.png","nsfw":false,"humor":true},{"id":3,"url":"https://cdn/c.png","nsfw":false,"humor":false}]}"#;
        assert_eq!(
            first_image(body).unwrap().as_deref(),
            Some("https://cdn/c.png")
        );
        assert_eq!(
            first_image(r#"{"success":false,"errors":["Game not found"]}"#).unwrap(),
            None
        );
    }
}
