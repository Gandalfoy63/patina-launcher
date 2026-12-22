//! IGDB metadata with the user's own Twitch client id and secret (IGDB's
//! sign-up). The client secret buys a token that lasts about two months.

use patina_core::platform::{PLATFORMS, Platform};
use serde::Deserialize;

use patina_core::multiplayer::{MAX_RELATED, MAX_SERIES, Multiplayer, RelatedGame, RelatedKind};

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
         cover.image_id,artworks.image_id,screenshots.image_id,game_modes.name,\
         multiplayer_modes.offlinecoop,multiplayer_modes.offlinecoopmax,multiplayer_modes.offlinemax,\
         multiplayer_modes.onlinecoop,multiplayer_modes.onlinemax,multiplayer_modes.lancoop,\
         multiplayer_modes.splitscreen,collections.name,franchise.name,franchises.name,\
         remakes.name,remasters.name,ports.name;{filter} limit 5;"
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
    #[serde(default)]
    game_modes: Vec<GameMode>,
    #[serde(default)]
    multiplayer_modes: Vec<MultiplayerMode>,
    #[serde(default)]
    collections: Vec<Named>,
    franchise: Option<Named>,
    #[serde(default)]
    franchises: Vec<Named>,
    #[serde(default)]
    remakes: Vec<Named>,
    #[serde(default)]
    remasters: Vec<Named>,
    #[serde(default)]
    ports: Vec<Named>,
}

#[derive(Debug, Deserialize)]
struct GameMode {
    name: Option<String>,
}

/// One platform's multiplayer details. Counts are absent when unknown.
#[derive(Debug, Default, Deserialize)]
#[serde(default)]
struct MultiplayerMode {
    offlinecoop: bool,
    offlinecoopmax: Option<u16>,
    offlinemax: Option<u16>,
    onlinecoop: bool,
    onlinemax: Option<u16>,
    lancoop: bool,
    splitscreen: bool,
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
        multiplayer: multiplayer_of(&game),
        series: series_of(&game),
        related: related_of(&game),
    };
    let image =
        |size: &str, reference: &ImageRef| format!("{IMAGE_URL}/{size}/{}.jpg", reference.image_id);
    let wide = game.artworks.first().or(game.screenshots.first());
    let artwork = ArtworkUrls {
        icon: None,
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

/// Words in IGDB's game mode names ("Split screen", "Co-operative" and so
/// on), matched loosely: the detailed multiplayer modes are the main source.
const SPLIT_SCREEN_WORD: &str = "split";
const ONLINE_WORDS: &[&str] = &["mmo", "massively", "battle royale"];
const TOGETHER_WORDS: &[&str] = &["multiplayer", "co-op", "cooperative"];

fn multiplayer_of(game: &Game) -> Option<Multiplayer> {
    let mode_names: Vec<String> = game
        .game_modes
        .iter()
        .filter_map(|mode| mode.name.as_deref())
        .map(|name| name.to_lowercase().replace('-', ""))
        .collect();
    let has_word = |word: &str| {
        let word = word.replace('-', "");
        mode_names.iter().any(|name| name.contains(&word))
    };
    let from_modes = Multiplayer {
        split_screen: has_word(SPLIT_SCREEN_WORD),
        online: ONLINE_WORDS.iter().any(|word| has_word(word)),
        ..Multiplayer::default()
    };
    let detailed = game
        .multiplayer_modes
        .iter()
        .map(|mode| Multiplayer {
            local_coop: mode.offlinecoop,
            split_screen: mode.splitscreen,
            online: mode.onlinecoop || mode.onlinemax.is_some_and(|players| players > 1),
            online_coop: mode.onlinecoop,
            lan: mode.lancoop,
            max_local_players: mode
                .offlinemax
                .max(mode.offlinecoopmax)
                .filter(|players| *players > 0),
            max_online_players: mode.onlinemax.filter(|players| *players > 0),
            ..Multiplayer::default()
        })
        .fold(from_modes, Multiplayer::merge);
    // A game listed as multiplayer or co-op without details still counts.
    let mut modes = detailed;
    if modes.is_empty() && TOGETHER_WORDS.iter().any(|word| has_word(word)) {
        modes.online = true;
    }
    let says_anything = !game.game_modes.is_empty() || !game.multiplayer_modes.is_empty();
    says_anything.then_some(modes)
}

fn series_of(game: &Game) -> Vec<String> {
    let mut names: Vec<String> = Vec::new();
    let all = game
        .franchise
        .iter()
        .chain(&game.franchises)
        .chain(&game.collections);
    for named in all {
        let name = named.name.trim();
        if !name.is_empty() && !names.iter().any(|known| known.eq_ignore_ascii_case(name)) {
            names.push(name.to_owned());
        }
    }
    names.truncate(MAX_SERIES);
    names
}

fn related_of(game: &Game) -> Vec<RelatedGame> {
    let tagged = |list: &[Named], kind: RelatedKind| {
        list.iter()
            .map(move |named| RelatedGame {
                title: named.name.clone(),
                kind,
            })
            .collect::<Vec<_>>()
    };
    let mut related = tagged(&game.remakes, RelatedKind::Remake);
    related.extend(tagged(&game.remasters, RelatedKind::Remaster));
    related.extend(tagged(&game.ports, RelatedKind::Port));
    related.retain(|other| !other.title.eq_ignore_ascii_case(&game.name));
    related.truncate(MAX_RELATED);
    related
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

/// The most games a series page lists from IGDB.
pub const MAX_SERIES_GAMES: usize = 100;

/// One game of a series as IGDB lists it, for the series page.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SeriesEntry {
    pub igdb_id: u64,
    pub title: String,
    pub release_year: Option<i32>,
    pub platforms: Vec<Platform>,
    /// IGDB's page for it, when its slug is a plain one.
    pub page_url: Option<String>,
}

/// Every game in the collection or franchise named `name`: the names the
/// launcher keeps come from those two fields of IGDB's own answers.
/// Filters on an expanded field use a dot (api-docs.igdb.com, Filters).
pub fn series_query(name: &str) -> String {
    let escaped = name.replace('\\', "\\\\").replace('"', "\\\"");
    format!(
        "fields name,slug,first_release_date,platforms,version_parent,themes; \
         where collections.name = \"{escaped}\" | franchises.name = \"{escaped}\"; \
         sort first_release_date asc; limit {MAX_SERIES_GAMES};"
    )
}

const GAME_PAGE_URL: &str = "https://www.igdb.com/games";
const MAX_SLUG_CHARS: usize = 200;

fn is_plain_slug(slug: &str) -> bool {
    !slug.is_empty()
        && slug.len() <= MAX_SLUG_CHARS
        && slug.chars().all(|character| {
            character.is_ascii_lowercase() || character.is_ascii_digit() || character == '-'
        })
}

fn platform_of(igdb_id: u32) -> Option<Platform> {
    PLATFORMS
        .iter()
        .map(|info| info.platform)
        .find(|platform| platform_id(*platform) == Some(igdb_id))
}

#[derive(Debug, Deserialize)]
struct SeriesGame {
    id: u64,
    name: String,
    first_release_date: Option<i64>,
    slug: Option<String>,
    #[serde(default)]
    platforms: Vec<u32>,
    /// Set on editions of another game, which the page leaves out.
    version_parent: Option<u64>,
    #[serde(default)]
    themes: Vec<u64>,
}

/// The series' games, oldest first, without editions or erotic games.
pub fn parse_series(body: &str) -> Result<Vec<SeriesEntry>> {
    let games: Vec<SeriesGame> =
        serde_json::from_str(body).map_err(|error| MetadataError::Format(error.to_string()))?;
    Ok(games
        .into_iter()
        .filter(|game| game.version_parent.is_none() && !game.themes.contains(&EROTIC_THEME))
        .take(MAX_SERIES_GAMES)
        .map(|game| SeriesEntry {
            igdb_id: game.id,
            title: game.name,
            release_year: game.first_release_date.map(year_of_timestamp),
            platforms: game.platforms.into_iter().filter_map(platform_of).collect(),
            page_url: game
                .slug
                .filter(|slug| is_plain_slug(slug))
                .map(|slug| format!("{GAME_PAGE_URL}/{slug}")),
        })
        .collect())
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
    fn a_series_query_asks_for_its_collection_or_franchise() {
        let query = series_query("The \"Legend\"");
        assert!(
            query.contains("where collections.name = \"The \\\"Legend\\\"\" | franchises.name = ")
        );
        assert!(query.ends_with("limit 100;"));
    }

    #[test]
    fn a_series_leaves_out_editions_and_erotic_games() {
        let body = r#"[
          {"id":1,"name":"Halo: Combat Evolved","first_release_date":1005177600,"platforms":[6,11],
           "slug":"halo-combat-evolved"},
          {"id":2,"name":"Halo: Combat Evolved Anniversary","version_parent":1},
          {"id":3,"name":"Halo 2","platforms":[12],"themes":[1,42]},
          {"id":4,"name":"Halo 3","platforms":[12],"slug":"../halo"}
        ]"#;
        let games = parse_series(body).unwrap();
        assert_eq!(games.len(), 2);
        assert_eq!(games[0].title, "Halo: Combat Evolved");
        assert_eq!(games[0].release_year, Some(2001));
        // IGDB platform 11 (the first Xbox) is not one Patina knows.
        assert_eq!(games[0].platforms, vec![Platform::Pc]);
        assert_eq!(
            games[0].page_url.as_deref(),
            Some("https://www.igdb.com/games/halo-combat-evolved")
        );
        assert_eq!(games[1].platforms, vec![Platform::Xbox360]);
        assert_eq!(
            games[1].page_url, None,
            "a slug that is not plain makes no link"
        );
    }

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
    fn reads_who_plays_together_and_other_releases() {
        let body = r#"[{"id":7,"name":"Halo","game_modes":[{"id":1,"name":"Single player"},{"id":4,"name":"Split screen"}],
           "multiplayer_modes":[{"id":1,"offlinecoop":true,"offlinecoopmax":2,"offlinemax":4,"onlinecoop":false,"lancoop":true},
                                {"id":2,"onlinecoop":true,"onlinemax":16}],
           "franchise":{"id":3,"name":"Halo"},"collections":[{"id":4,"name":"halo"},{"id":5,"name":"Master Chief Collection"}],
           "remasters":[{"id":8,"name":"Halo: Anniversary"}],"ports":[{"id":9,"name":"Halo"}]}]"#;
        let metadata = parse_games(body, "Halo").unwrap().unwrap().0;
        let modes = metadata.multiplayer.unwrap();
        assert!(modes.local_coop && modes.split_screen && modes.lan && modes.online_coop);
        assert_eq!(modes.max_local_players, Some(4));
        assert_eq!(modes.max_online_players, Some(16));
        assert_eq!(metadata.series, ["Halo", "Master Chief Collection"]);
        assert_eq!(
            metadata.related,
            [RelatedGame {
                title: "Halo: Anniversary".into(),
                kind: RelatedKind::Remaster
            }]
        );
    }

    #[test]
    fn single_player_only_is_known_and_silence_is_unknown() {
        let solo = r#"[{"id":1,"name":"X","game_modes":[{"id":1,"name":"Single player"}]}]"#;
        let modes = parse_games(solo, "X").unwrap().unwrap().0.multiplayer;
        assert_eq!(modes, Some(Multiplayer::default()));
        let silent = r#"[{"id":1,"name":"X"}]"#;
        assert_eq!(
            parse_games(silent, "X").unwrap().unwrap().0.multiplayer,
            None
        );
        let vague = r#"[{"id":1,"name":"X","game_modes":[{"id":3,"name":"Co-operative"}]}]"#;
        assert!(
            parse_games(vague, "X")
                .unwrap()
                .unwrap()
                .0
                .multiplayer
                .unwrap()
                .online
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
