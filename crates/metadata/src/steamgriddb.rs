//! SteamGridDB artwork (covers, heroes, logos, icons), with the user's own API key
//! from steamgriddb.com/profile/preferences/api.
//! API: `https://www.steamgriddb.com/api/v2`, bearer key.

use serde::Deserialize;

use crate::{ArtworkUrls, MetadataError, Result, check_status};

const API: &str = "https://www.steamgriddb.com/api/v2";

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

async fn get(http: &reqwest::Client, key: &str, url: &str) -> Result<String> {
    let response = check_status(http.get(url).bearer_auth(key).send().await?)?;
    Ok(response.text().await?)
}

/// Which game the artwork is for.
pub enum GameRef<'a> {
    Steam(&'a str),
    Title(&'a str),
}

pub async fn find_artwork(
    http: &reqwest::Client,
    key: &str,
    game: GameRef<'_>,
) -> Result<ArtworkUrls> {
    let (route, id) = match game {
        GameRef::Steam(app_id) => ("platform/steam", app_id.to_owned()),
        GameRef::Title(title) => {
            let url = format!("{API}/search/autocomplete/{}", encode_segment(title));
            let Some(id) = pick_game(&get(http, key, &url).await?, title)? else {
                return Ok(ArtworkUrls::default());
            };
            ("game", id.to_string())
        }
    };
    let filters = "nsfw=false&humor=false";
    let cover = first_image(
        &get(
            http,
            key,
            &format!("{API}/grids/{route}/{id}?dimensions=600x900&{filters}"),
        )
        .await?,
    )?;
    let hero =
        first_image(&get(http, key, &format!("{API}/heroes/{route}/{id}?{filters}")).await?)?;
    let logo = first_image(&get(http, key, &format!("{API}/logos/{route}/{id}?{filters}")).await?)?;
    let header = first_image(
        &get(
            http,
            key,
            &format!("{API}/grids/{route}/{id}?dimensions=460x215,920x430&{filters}"),
        )
        .await?,
    )?;
    // PNG only: Windows .ico files do not show in the webview everywhere.
    let icon = first_image(
        &get(
            http,
            key,
            &format!("{API}/icons/{route}/{id}?mimes=image/png&{filters}"),
        )
        .await?,
    )?;
    Ok(ArtworkUrls {
        cover,
        hero,
        logo,
        header,
        icon,
    })
}

/// Percent-encodes one path segment.
pub fn encode_segment(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    for byte in text.bytes() {
        if byte.is_ascii_alphanumeric() || matches!(byte, b'-' | b'_' | b'.' | b'~') {
            out.push(byte as char);
        } else {
            out.push_str(&format!("%{byte:02X}"));
        }
    }
    out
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

    #[test]
    fn encodes_titles() {
        assert_eq!(
            encode_segment("Tom & Jerry: The Game"),
            "Tom%20%26%20Jerry%3A%20The%20Game"
        );
    }
}
