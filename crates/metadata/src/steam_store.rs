//! Steam store details for Steam games, without a key:
//! `https://store.steampowered.com/api/appdetails?appids=<id>`.
//! Steam allows about 200 requests every five minutes; the launcher spaces them.

use serde::Deserialize;

use std::collections::HashMap;

use crate::dates::parse_store_date;
use crate::{FoundMetadata, Result, check_status, strip_html, year_in};

/// Steam content descriptor ids for adult content: 3 "adult only sexual
/// content", 4 "frequent nudity or sexual content".
const ADULT_DESCRIPTORS: &[u32] = &[3, 4];

/// Prices are in US dollars: the launcher has no store account to localize them.
const PRICE_COUNTRY: &str = "US";
/// Steam's public image host for store art.
const STEAM_ASSETS: &str = "https://shared.akamai.steamstatic.com/store_item_assets/steam/apps";

pub fn details_url(app_id: &str, language: &str) -> String {
    format!(
        "https://store.steampowered.com/api/appdetails?appids={app_id}&l={language}&cc={PRICE_COUNTRY}"
    )
}

pub fn featured_url() -> String {
    format!("https://store.steampowered.com/api/featuredcategories?cc={PRICE_COUNTRY}&l=english")
}

/// The portrait cover Steam serves for every app, owned or not.
pub fn cover_url(app_id: &str) -> String {
    format!("{STEAM_ASSETS}/{app_id}/library_600x900.jpg")
}

pub fn hero_url(app_id: &str) -> String {
    format!("{STEAM_ASSETS}/{app_id}/library_hero.jpg")
}

pub fn store_page_url(app_id: &str) -> String {
    format!("https://store.steampowered.com/app/{app_id}/")
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Price {
    pub currency: String,
    pub initial_cents: i64,
    pub final_cents: i64,
    pub discount_percent: i64,
}

/// Everything the store page says, for games the user does not own.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct StoreListing {
    pub title: String,
    pub metadata: FoundMetadata,
    pub header_url: Option<String>,
    pub price: Option<Price>,
    pub is_free: bool,
    pub is_coming_soon: bool,
    /// Metacritic score, 0 to 100.
    pub score: Option<u8>,
    pub review_count: Option<u32>,
}

#[derive(Debug, Deserialize)]
struct Envelope {
    success: bool,
    data: Option<Details>,
}

#[derive(Debug, Deserialize)]
struct Details {
    #[serde(default)]
    name: String,
    #[serde(default)]
    short_description: String,
    header_image: Option<String>,
    #[serde(default)]
    is_free: bool,
    price_overview: Option<PriceOverview>,
    metacritic: Option<Metacritic>,
    recommendations: Option<Recommendations>,
    #[serde(default)]
    ratings: HashMap<String, Rating>,
    /// A number or a numeric string, depending on the app.
    required_age: Option<serde_json::Value>,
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
    coming_soon: bool,
    #[serde(default)]
    date: String,
}

#[derive(Debug, Deserialize)]
struct PriceOverview {
    currency: String,
    initial: i64,
    #[serde(rename = "final")]
    final_price: i64,
    #[serde(default)]
    discount_percent: i64,
}

#[derive(Debug, Deserialize)]
struct Metacritic {
    score: u8,
}

#[derive(Debug, Deserialize)]
struct Recommendations {
    total: u32,
}

#[derive(Debug, Deserialize)]
struct Rating {
    rating: Option<String>,
}

/// Minimum age in years from the rating boards Steam lists, PEGI first.
fn age_from_ratings(
    ratings: &HashMap<String, Rating>,
    required_age: Option<&serde_json::Value>,
) -> Option<u8> {
    let board = |name: &str| ratings.get(name)?.rating.as_deref();
    let numeric = |text: &str| text.trim().parse::<u8>().ok();
    let from_boards = board("pegi")
        .and_then(numeric)
        .or_else(|| board("usk").and_then(numeric))
        .or_else(|| {
            Some(match board("esrb")? {
                "ec" => 3,
                "e" => 6,
                "e10" => 10,
                "t" => 13,
                "m" => 17,
                "ao" => 18,
                _ => return None,
            })
        });
    let required = required_age.and_then(|value| match value {
        serde_json::Value::Number(number) => number.as_u64().and_then(|age| u8::try_from(age).ok()),
        serde_json::Value::String(text) => numeric(text),
        _ => None,
    });
    match (from_boards, required.filter(|age| *age > 0)) {
        (Some(board), Some(required)) => Some(board.max(required)),
        (board, required) => board.or(required),
    }
}

#[derive(Debug, Deserialize)]
struct ContentDescriptors {
    #[serde(default)]
    ids: Vec<u32>,
}

/// Parses an `appdetails` answer. `None` when Steam has no page for the app.
pub fn parse_details(app_id: &str, body: &str) -> Result<Option<FoundMetadata>> {
    Ok(parse_listing(app_id, body)?.map(|listing| listing.metadata))
}

pub fn parse_listing(app_id: &str, body: &str) -> Result<Option<StoreListing>> {
    let mut envelopes: HashMap<String, Envelope> = serde_json::from_str(body)
        .map_err(|error| crate::MetadataError::Format(error.to_string()))?;
    let Some(envelope) = envelopes.remove(app_id) else {
        return Ok(None);
    };
    let Some(details) = envelope.data.filter(|_| envelope.success) else {
        return Ok(None);
    };
    let description = strip_html(&details.short_description);
    let age_rating = age_from_ratings(&details.ratings, details.required_age.as_ref());
    let release_date = details
        .release_date
        .as_ref()
        .and_then(|release| parse_store_date(&release.date));
    let is_coming_soon = details
        .release_date
        .as_ref()
        .is_some_and(|release| release.coming_soon);
    let metadata = FoundMetadata {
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
            .as_ref()
            .and_then(|release| year_in(&release.date)),
        release_date,
        age_rating,
        is_adult: details.content_descriptors.is_some_and(|descriptors| {
            descriptors
                .ids
                .iter()
                .any(|id| ADULT_DESCRIPTORS.contains(id))
        }),
    };
    Ok(Some(StoreListing {
        title: details.name,
        metadata,
        header_url: details.header_image,
        price: details.price_overview.map(|price| Price {
            currency: price.currency,
            initial_cents: price.initial,
            final_cents: price.final_price,
            discount_percent: price.discount_percent,
        }),
        is_free: details.is_free,
        is_coming_soon,
        score: details.metacritic.map(|metacritic| metacritic.score),
        review_count: details
            .recommendations
            .map(|recommendations| recommendations.total),
    }))
}

/// Which store front list a featured game came from.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum FeaturedList {
    Specials,
    ComingSoon,
    TopSellers,
    NewReleases,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FeaturedGame {
    pub app_id: String,
    pub title: String,
    pub list: FeaturedList,
    pub header_url: Option<String>,
    pub price: Option<Price>,
    /// When a discount ends, Unix seconds.
    pub discount_ends_at: Option<i64>,
}

#[derive(Debug, Deserialize)]
struct FeaturedCategory {
    #[serde(default)]
    items: Vec<FeaturedItem>,
}

#[derive(Debug, Deserialize)]
struct FeaturedItem {
    id: u64,
    name: String,
    #[serde(rename = "type", default)]
    kind: u8,
    header_image: Option<String>,
    currency: Option<String>,
    original_price: Option<i64>,
    final_price: Option<i64>,
    #[serde(default)]
    discount_percent: i64,
    discount_expiration: Option<i64>,
}

/// Steam's store front lists. Only apps (type 0) are kept: bundles and
/// packages have no app page.
pub fn parse_featured(body: &str) -> Result<Vec<FeaturedGame>> {
    let categories: HashMap<String, serde_json::Value> = serde_json::from_str(body)
        .map_err(|error| crate::MetadataError::Format(error.to_string()))?;
    let lists = [
        ("specials", FeaturedList::Specials),
        ("coming_soon", FeaturedList::ComingSoon),
        ("top_sellers", FeaturedList::TopSellers),
        ("new_releases", FeaturedList::NewReleases),
    ];
    let mut games = Vec::new();
    for (key, list) in lists {
        let Some(value) = categories.get(key) else {
            continue;
        };
        let Ok(category) = serde_json::from_value::<FeaturedCategory>(value.clone()) else {
            continue;
        };
        for item in category.items.into_iter().filter(|item| item.kind == 0) {
            let price = match (item.currency, item.original_price, item.final_price) {
                (Some(currency), Some(initial), Some(final_cents)) => Some(Price {
                    currency,
                    initial_cents: initial.max(final_cents),
                    final_cents,
                    discount_percent: item.discount_percent,
                }),
                _ => None,
            };
            games.push(FeaturedGame {
                app_id: item.id.to_string(),
                title: item.name,
                list,
                header_url: item.header_image,
                price,
                discount_ends_at: item.discount_expiration,
            });
        }
    }
    Ok(games)
}

pub async fn fetch_featured(http: &reqwest::Client) -> Result<String> {
    let response = check_status(http.get(featured_url()).send().await?)?;
    Ok(response.text().await?)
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

    #[test]
    fn reads_price_age_and_score_from_a_listing() {
        let body = r#"{"1145360":{"success":true,"data":{"name":"Hades","short_description":"Defy the god of the dead.","header_image":"https://example.invalid/header.jpg","is_free":false,"required_age":0,"price_overview":{"currency":"USD","initial":2499,"final":624,"discount_percent":75},"metacritic":{"score":93},"recommendations":{"total":289363},"ratings":{"pegi":{"rating":"12"},"esrb":{"rating":"t"}},"release_date":{"coming_soon":false,"date":"Sep 17, 2020"},"genres":[{"id":"1","description":"Action"}]}}}"#;
        let listing = parse_listing("1145360", body).unwrap().unwrap();
        assert_eq!(listing.title, "Hades");
        assert_eq!(listing.metadata.age_rating, Some(12));
        assert_eq!(listing.metadata.release_date, Some(1_600_300_800));
        assert_eq!(listing.score, Some(93));
        assert_eq!(listing.review_count, Some(289_363));
        let price = listing.price.unwrap();
        assert_eq!((price.final_cents, price.discount_percent), (624, 75));
        assert!(!listing.is_coming_soon);
    }

    #[test]
    fn age_falls_back_from_pegi_to_esrb_and_required_age() {
        let ratings = |json: &str| serde_json::from_str::<HashMap<String, Rating>>(json).unwrap();
        assert_eq!(
            age_from_ratings(&ratings(r#"{"esrb":{"rating":"m"}}"#), None),
            Some(17)
        );
        assert_eq!(
            age_from_ratings(&ratings("{}"), Some(&serde_json::json!("18"))),
            Some(18)
        );
        assert_eq!(
            age_from_ratings(&ratings("{}"), Some(&serde_json::json!(0))),
            None
        );
        assert_eq!(
            age_from_ratings(
                &ratings(r#"{"pegi":{"rating":"7"}}"#),
                Some(&serde_json::json!(16))
            ),
            Some(16)
        );
    }

    #[test]
    fn keeps_only_apps_from_the_store_front() {
        let body = r#"{"specials":{"id":"cat_specials","items":[{"id":10,"type":0,"name":"Sale Game","currency":"USD","original_price":1999,"final_price":999,"discount_percent":50,"discount_expiration":1800000000,"header_image":"h.jpg"},{"id":11,"type":1,"name":"A Bundle"}]},"coming_soon":{"items":[{"id":12,"type":0,"name":"Soon"}]},"status":1}"#;
        let games = parse_featured(body).unwrap();
        assert_eq!(games.len(), 2);
        let sale = &games[0];
        assert_eq!(
            (sale.app_id.as_str(), sale.list),
            ("10", FeaturedList::Specials)
        );
        assert_eq!(sale.discount_ends_at, Some(1_800_000_000));
        assert_eq!(
            sale.price.as_ref().map(|price| price.final_cents),
            Some(999)
        );
        assert_eq!(games[1].list, FeaturedList::ComingSoon);
        assert!(games[1].price.is_none());
    }
}
