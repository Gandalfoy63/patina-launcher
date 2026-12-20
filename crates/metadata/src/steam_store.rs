//! Steam store details for Steam games, without a key:
//! `https://store.steampowered.com/api/appdetails?appids=<id>`.
//! Steam allows about 200 requests every five minutes; the launcher spaces them.

use serde::Deserialize;

use crate::{FoundMetadata, Result, check_status, strip_html, year_in};

/// Steam content descriptor ids for adult content: 3 "adult only sexual
/// content", 4 "frequent nudity or sexual content".
const ADULT_DESCRIPTORS: &[u32] = &[3, 4];

pub fn details_url(app_id: &str, language: &str) -> String {
    format!("https://store.steampowered.com/api/appdetails?appids={app_id}&l={language}")
}

#[derive(Debug, Deserialize)]
struct Envelope {
    success: bool,
    data: Option<Details>,
}

#[derive(Debug, Deserialize)]
struct Details {
    #[serde(default)]
    short_description: String,
    #[serde(default)]
    developers: Vec<String>,
    #[serde(default)]
    publishers: Vec<String>,
    #[serde(default)]
    genres: Vec<Named>,
    #[serde(default)]
    categories: Vec<Named>,
    release_date: Option<ReleaseDate>,
    content_descriptors: Option<ContentDescriptors>,
}

#[derive(Debug, Deserialize)]
struct Named {
    description: String,
}

#[derive(Debug, Deserialize)]
struct ReleaseDate {
    #[serde(default)]
    date: String,
}

#[derive(Debug, Deserialize)]
struct ContentDescriptors {
    #[serde(default)]
    ids: Vec<u32>,
}

/// Parses an `appdetails` answer. `None` when Steam has no page for the app.
pub fn parse_details(app_id: &str, body: &str) -> Result<Option<FoundMetadata>> {
    let mut envelopes: std::collections::HashMap<String, Envelope> = serde_json::from_str(body)
        .map_err(|error| crate::MetadataError::Format(error.to_string()))?;
    let Some(envelope) = envelopes.remove(app_id) else {
        return Ok(None);
    };
    let Some(details) = envelope.data.filter(|_| envelope.success) else {
        return Ok(None);
    };
    let description = strip_html(&details.short_description);
    Ok(Some(FoundMetadata {
        description: (!description.is_empty()).then_some(description),
        developer: details.developers.into_iter().next(),
        publisher: details.publishers.into_iter().next(),
        genres: details
            .genres
            .into_iter()
            .map(|genre| genre.description)
            .collect(),
        tags: details
            .categories
            .into_iter()
            .map(|category| category.description)
            .collect(),
        release_year: details
            .release_date
            .and_then(|release| year_in(&release.date)),
        is_adult: details.content_descriptors.is_some_and(|descriptors| {
            descriptors
                .ids
                .iter()
                .any(|id| ADULT_DESCRIPTORS.contains(id))
        }),
    }))
}

pub async fn fetch_details(http: &reqwest::Client, app_id: &str, language: &str) -> Result<String> {
    let response = check_status(http.get(details_url(app_id, language)).send().await?)?;
    Ok(response.text().await?)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_a_store_page() {
        let body = r#"{"620":{"success":true,"data":{"type":"game","name":"Portal 2","short_description":"The &quot;Perpetual Testing Initiative&quot; has been expanded.","developers":["Valve"],"publishers":["Valve"],"genres":[{"id":"1","description":"Action"},{"id":"25","description":"Adventure"}],"categories":[{"id":2,"description":"Single-player"}],"release_date":{"coming_soon":false,"date":"18 Apr, 2011"},"content_descriptors":{"ids":[],"notes":null}}}}"#;
        let found = parse_details("620", body).unwrap().unwrap();
        assert_eq!(
            found.description.as_deref(),
            Some("The \"Perpetual Testing Initiative\" has been expanded.")
        );
        assert_eq!(found.developer.as_deref(), Some("Valve"));
        assert_eq!(found.genres, ["Action", "Adventure"]);
        assert_eq!(found.tags, ["Single-player"]);
        assert_eq!(found.release_year, Some(2011));
        assert!(!found.is_adult);
    }

    #[test]
    fn flags_adult_games_and_handles_missing_pages() {
        let adult = r#"{"1":{"success":true,"data":{"content_descriptors":{"ids":[1,3]}}}}"#;
        assert!(parse_details("1", adult).unwrap().unwrap().is_adult);
        assert_eq!(
            parse_details("2", r#"{"2":{"success":false}}"#).unwrap(),
            None
        );
        assert!(parse_details("3", "<html>").is_err());
    }
}
