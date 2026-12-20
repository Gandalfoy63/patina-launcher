//! IGDB metadata with the user's own Twitch client id and secret (IGDB's
//! sign-up). The client secret buys a token that lasts about two months.

use patina_core::platform::Platform;
use serde::Deserialize;

use crate::{ArtworkUrls, FoundMetadata, MetadataError, Result, check_status};

const TOKEN_URL: &str = "https://id.twitch.tv/oauth2/token";
const GAMES_URL: &str = "https://api.igdb.com/v4/games";
const IMAGE_URL: &str = "https://images.igdb.com/igdb/image/upload";
/// IGDB's theme id for erotic games, used by the content filter.
const EROTIC_THEME: u64 = 42;

#[derive(Debug, Clone, Deserialize)]
pub struct Token {
    pub access_token: String,
    /// Seconds.
    pub expires_in: u64,
}

pub async fn fetch_token(
    http: &reqwest::Client,
    client_id: &str,
    client_secret: &str,
) -> Result<Token> {
    let encode = crate::steamgriddb::encode_segment;
    let body = format!(
        "client_id={}&client_secret={}&grant_type=client_credentials",
        encode(client_id),
        encode(client_secret)
    );
    let response = http
        .post(TOKEN_URL)
        .header(
            reqwest::header::CONTENT_TYPE,
            "application/x-www-form-urlencoded",
        )
        .body(body)
        .send()
        .await?;
    // Twitch answers 400 for a wrong id and 403 for a wrong secret.
    if response.status() == reqwest::StatusCode::BAD_REQUEST {
        return Err(MetadataError::Unauthorized);
    }
    let body = check_status(response)?.text().await?;
    serde_json::from_str(&body).map_err(|error| MetadataError::Format(error.to_string()))
}

/// IGDB's platform ids.
pub fn platform_id(platform: Platform) -> Option<u32> {
    Some(match platform {
        Platform::Pc => 6,
        Platform::Switch => 130,
        Platform::N3ds => 37,
        Platform::WiiU => 41,
        Platform::GameCube => 21,
        Platform::Wii => 5,
        Platform::Nds => 20,
        Platform::N64 => 4,
        Platform::Nes => 18,
        Platform::Snes => 19,
        Platform::Gb => 33,
        Platform::Gbc => 22,
        Platform::Gba => 24,
        Platform::Ps1 => 7,
        Platform::Ps2 => 8,
        Platform::Ps3 => 9,
        Platform::Ps4 => 48,
        Platform::Ps5 => 167,
        Platform::Psp => 38,
        Platform::Xbox360 => 12,
        Platform::XboxSeries => 169,
        Platform::Genesis => 29,
        Platform::Saturn => 32,
        Platform::Dreamcast => 23,
    })
}

/// The Apicalypse query for `title` on `platform`.
pub fn search_query(title: &str, platform: Platform) -> String {
    let escaped = title.replace('\\', "\\\\").replace('"', "\\\"");
    let filter = platform_id(platform)
        .map(|id| format!(" where platforms = ({id});"))
        .unwrap_or_default();
    format!(
        "search \"{escaped}\"; fields name,summary,first_release_date,genres.name,themes.id,themes.name,\
         involved_companies.developer,involved_companies.publisher,involved_companies.company.name,\
         cover.image_id,artworks.image_id,screenshots.image_id;{filter} limit 5;"
    )
}

#[derive(Debug, Deserialize)]
struct Game {
    name: String,
    summary: Option<String>,
    /// Unix seconds.
    first_release_date: Option<i64>,
    #[serde(default)]
    genres: Vec<Named>,
    #[serde(default)]
    themes: Vec<Theme>,
    #[serde(default)]
    involved_companies: Vec<InvolvedCompany>,
    cover: Option<ImageRef>,
    #[serde(default)]
    artworks: Vec<ImageRef>,
    #[serde(default)]
    screenshots: Vec<ImageRef>,
}

#[derive(Debug, Deserialize)]
struct Named {
    name: String,
}

#[derive(Debug, Deserialize)]
struct Theme {
    id: u64,
    name: Option<String>,
}

#[derive(Debug, Deserialize)]
struct InvolvedCompany {
    #[serde(default)]
    developer: bool,
    #[serde(default)]
    publisher: bool,
    company: Option<Named>,
}

#[derive(Debug, Deserialize)]
struct ImageRef {
    image_id: String,
}

/// The best match in an IGDB answer: an exact name, else the first result.
pub fn parse_games(body: &str, title: &str) -> Result<Option<(FoundMetadata, ArtworkUrls)>> {
    let games: Vec<Game> =
        serde_json::from_str(body).map_err(|error| MetadataError::Format(error.to_string()))?;
    let index = games
        .iter()
        .position(|game| game.name.eq_ignore_ascii_case(title))
        .unwrap_or(0);
    let Some(game) = games.into_iter().nth(index) else {
        return Ok(None);
    };
    let company = |is_role: fn(&InvolvedCompany) -> bool| {
        game.involved_companies
            .iter()
            .filter(|involved| is_role(involved))
            .find_map(|involved| {
                involved
                    .company
                    .as_ref()
                    .map(|company| company.name.clone())
            })
    };
    let metadata = FoundMetadata {
        description: game.summary.clone(),
        developer: company(|involved| involved.developer),
        publisher: company(|involved| involved.publisher),
        genres: game.genres.iter().map(|genre| genre.name.clone()).collect(),
        tags: game
            .themes
            .iter()
            .filter_map(|theme| theme.name.clone())
            .collect(),
        release_year: game.first_release_date.map(year_of_timestamp),
        release_date: game.first_release_date,
        // The search query does not ask for age ratings.
        age_rating: None,
        is_adult: game.themes.iter().any(|theme| theme.id == EROTIC_THEME),
    };
    let image =
        |size: &str, reference: &ImageRef| format!("{IMAGE_URL}/{size}/{}.jpg", reference.image_id);
    let wide = game.artworks.first().or(game.screenshots.first());
    let artwork = ArtworkUrls {
        cover: game
            .cover
            .as_ref()
            .map(|cover| image("t_cover_big_2x", cover)),
        hero: wide.map(|art| image("t_1080p", art)),
        logo: None,
        header: wide.map(|art| image("t_screenshot_big", art)),
    };
    Ok(Some((metadata, artwork)))
}

fn year_of_timestamp(seconds: i64) -> i32 {
    // Days since 1970 to a civil year (Howard Hinnant's algorithm).
    let days = seconds.div_euclid(86_400);
    let shifted = days + 719_468;
    let era = shifted.div_euclid(146_097);
    let day_of_era = shifted - era * 146_097;
    let year_of_era =
        (day_of_era - day_of_era / 1460 + day_of_era / 36_524 - day_of_era / 146_096) / 365;
    let day_of_year = day_of_era - (365 * year_of_era + year_of_era / 4 - year_of_era / 100);
    let month_index = (5 * day_of_year + 2) / 153;
    let year = year_of_era + era * 400 + i64::from(month_index >= 10);
    year as i32
}

pub async fn search(
    http: &reqwest::Client,
    client_id: &str,
    token: &str,
    query: &str,
) -> Result<String> {
    let response = http
        .post(GAMES_URL)
        .header("Client-ID", client_id)
        .bearer_auth(token)
        .body(query.to_owned())
        .send()
        .await?;
    Ok(check_status(response)?.text().await?)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn builds_a_query_for_the_platform() {
        let query = search_query("Say \"Hi\"", Platform::Ps2);
        assert!(query.starts_with("search \"Say \\\"Hi\\\"\";"));
        assert!(query.contains("where platforms = (8);"));
    }

    #[test]
    fn parses_a_game() {
        let body = r#"[
          {"id":1,"name":"Final Fantasy X-2","summary":"Sequel."},
          {"id":2,"name":"Final Fantasy X","summary":"Tidus and Yuna.","first_release_date":1005177600,
           "genres":[{"id":12,"name":"Role-playing (RPG)"}],"themes":[{"id":17,"name":"Fantasy"}],
           "involved_companies":[{"id":5,"developer":true,"publisher":false,"company":{"id":1,"name":"Square"}},
                                 {"id":6,"developer":false,"publisher":true,"company":{"id":2,"name":"Square Enix"}}],
           "cover":{"id":9,"image_id":"co1abc"},"artworks":[{"id":3,"image_id":"ar2xyz"}]}
        ]"#;
        let (metadata, artwork) = parse_games(body, "final fantasy x").unwrap().unwrap();
        assert_eq!(metadata.description.as_deref(), Some("Tidus and Yuna."));
        assert_eq!(metadata.developer.as_deref(), Some("Square"));
        assert_eq!(metadata.publisher.as_deref(), Some("Square Enix"));
        assert_eq!(metadata.release_year, Some(2001));
        assert_eq!(metadata.genres, ["Role-playing (RPG)"]);
        assert!(!metadata.is_adult);
        assert_eq!(
            artwork.cover.as_deref(),
            Some("https://images.igdb.com/igdb/image/upload/t_cover_big_2x/co1abc.jpg")
        );
        assert_eq!(
            artwork.hero.as_deref(),
            Some("https://images.igdb.com/igdb/image/upload/t_1080p/ar2xyz.jpg")
        );
    }

    #[test]
    fn flags_erotic_games_and_handles_no_results() {
        let body = r#"[{"id":1,"name":"X","themes":[{"id":42,"name":"Erotic"}]}]"#;
        assert!(parse_games(body, "X").unwrap().unwrap().0.is_adult);
        assert_eq!(parse_games("[]", "X").unwrap(), None);
    }

    #[test]
    fn converts_timestamps_to_years() {
        assert_eq!(year_of_timestamp(0), 1970);
        assert_eq!(year_of_timestamp(1_005_177_600), 2001);
        assert_eq!(year_of_timestamp(951_782_400), 2000);
    }
}
