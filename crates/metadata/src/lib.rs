//! Metadata and artwork from outside sources (section 8.7).
//!
//! Each client builds requests and parses answers; the launcher caches the
//! answers on disk and decides when to ask. Every request goes through the
//! launcher's shared client, which has connect and total timeouts.

pub mod dates;
pub mod epic;
pub mod igdb;
pub mod libretro;
pub mod retroachievements;
pub mod source;
pub mod steam_achievements;
pub mod steam_events;
pub mod steam_news;
pub mod steam_owned;
pub mod steam_search;
pub mod steam_store;
pub mod steamgriddb;

/// What a source knows about a game. Empty fields mean "unknown".
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct FoundMetadata {
    pub description: Option<String>,
    pub developer: Option<String>,
    pub publisher: Option<String>,
    pub genres: Vec<String>,
    pub tags: Vec<String>,
    pub release_year: Option<i32>,
    /// Unix seconds, only when the source gives a full date.
    pub release_date: Option<i64>,
    /// Minimum age from PEGI, USK or ESRB, in years.
    pub age_rating: Option<u8>,
    /// Adult or erotic content, for the content filter.
    pub is_adult: bool,
    /// `None` when the source says nothing about playing together.
    pub multiplayer: Option<patina_core::multiplayer::Multiplayer>,
    /// Series and franchises, by name.
    pub series: Vec<String>,
    pub related: Vec<patina_core::multiplayer::RelatedGame>,
}

/// Image addresses a source offers.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct ArtworkUrls {
    /// Portrait 2:3.
    pub cover: Option<String>,
    /// Wide background.
    pub hero: Option<String>,
    /// Transparent title logo.
    pub logo: Option<String>,
    /// Wide store capsule.
    pub header: Option<String>,
    /// Small square icon for game lists.
    pub icon: Option<String>,
}

#[derive(Debug, thiserror::Error)]
pub enum MetadataError {
    #[error("network error: {0}")]
    Network(#[from] reqwest::Error),
    #[error("the service refused the key")]
    Unauthorized,
    #[error("the service does not know it")]
    NotFound,
    #[error("the Steam profile's game details are private")]
    Private,
    #[error("the Depot could not look it up: {0}")]
    Depot(String),
    #[error("the service is busy, try again later")]
    RateLimited,
    #[error("unexpected answer from the service: {0}")]
    Format(String),
}

pub type Result<T> = std::result::Result<T, MetadataError>;

/// Maps common HTTP failures to errors the user can act on.
pub(crate) fn check_status(response: reqwest::Response) -> Result<reqwest::Response> {
    match response.status() {
        reqwest::StatusCode::UNAUTHORIZED | reqwest::StatusCode::FORBIDDEN => {
            Err(MetadataError::Unauthorized)
        }
        reqwest::StatusCode::NOT_FOUND => Err(MetadataError::NotFound),
        reqwest::StatusCode::TOO_MANY_REQUESTS => Err(MetadataError::RateLimited),
        _ => Ok(response.error_for_status()?),
    }
}

/// HTML from store descriptions, as plain text.
pub fn strip_html(html: &str) -> String {
    let mut text = String::with_capacity(html.len());
    let mut is_in_tag = false;
    for character in html.chars() {
        match character {
            '<' => is_in_tag = true,
            '>' => {
                is_in_tag = false;
                text.push(' ');
            }
            _ if !is_in_tag => text.push(character),
            _ => {}
        }
    }
    let text = text
        .replace("&quot;", "\"")
        .replace("&#39;", "'")
        .replace("&apos;", "'")
        .replace("&lt;", "<")
        .replace("&gt;", ">")
        .replace("&nbsp;", " ")
        .replace("&amp;", "&");
    text.split_whitespace().collect::<Vec<_>>().join(" ")
}

/// The first four-digit year in a date string such as `18 Apr, 2011`.
pub fn year_in(date: &str) -> Option<i32> {
    date.split(|c: char| !c.is_ascii_digit())
        .find(|part| part.len() == 4)
        .and_then(|part| part.parse().ok())
        .filter(|year| (1950..=2100).contains(year))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn strips_html_and_entities() {
        assert_eq!(
            strip_html("<p>The &quot;Perpetual&quot;<br/>Testing &amp; more</p>"),
            "The \"Perpetual\" Testing & more"
        );
    }

    #[test]
    fn finds_years() {
        assert_eq!(year_in("18 Apr, 2011"), Some(2011));
        assert_eq!(year_in("Coming soon"), None);
        assert_eq!(year_in("Q3 12345"), None);
    }
}
