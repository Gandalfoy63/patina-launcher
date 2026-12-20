//! Epic Games Store weekly free games, from its public promotions feed.

use serde::Deserialize;

use crate::dates::parse_iso8601_utc;
use crate::{MetadataError, Result, check_status};

const FREE_GAMES_URL: &str = "https://store-site-backend-static.ak.epicgames.com/freeGamesPromotions?locale=en-US&country=US&allowCountries=US";
const STORE_PAGE: &str = "https://store.epicgames.com/p";
/// Where to send people when a giveaway has no page yet (mystery games).
pub const FREE_GAMES_PAGE: &str = "https://store.epicgames.com/free-games";

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FreeGame {
    pub id: String,
    pub title: String,
    pub store_url: String,
    /// Portrait art, when Epic has it.
    pub cover_url: Option<String>,
    pub starts_at: i64,
    pub ends_at: i64,
}

#[derive(Debug, Deserialize)]
struct Feed {
    data: FeedData,
}

#[derive(Debug, Deserialize)]
struct FeedData {
    #[serde(rename = "Catalog")]
    catalog: Catalog,
}

#[derive(Debug, Deserialize)]
struct Catalog {
    #[serde(rename = "searchStore")]
    search_store: SearchStore,
}

#[derive(Debug, Deserialize)]
struct SearchStore {
    elements: Vec<Element>,
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
struct Element {
    id: String,
    title: String,
    product_slug: Option<String>,
    #[serde(default)]
    offer_mappings: Option<Vec<Mapping>>,
    #[serde(default)]
    key_images: Vec<KeyImage>,
    promotions: Option<Promotions>,
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
struct Mapping {
    page_slug: String,
}

#[derive(Debug, Deserialize)]
struct KeyImage {
    #[serde(rename = "type")]
    kind: String,
    url: String,
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
struct Promotions {
    #[serde(default)]
    promotional_offers: Vec<OfferGroup>,
    #[serde(default)]
    upcoming_promotional_offers: Vec<OfferGroup>,
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
struct OfferGroup {
    #[serde(default)]
    promotional_offers: Vec<Offer>,
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
struct Offer {
    start_date: String,
    end_date: String,
    discount_setting: DiscountSetting,
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
struct DiscountSetting {
    /// The price that is left, in percent: 0 means free.
    discount_percentage: u32,
}

fn page_slug(element: &Element) -> Option<String> {
    let product = element
        .product_slug
        .as_deref()
        .filter(|slug| !slug.is_empty() && *slug != "[]")
        .map(|slug| slug.trim_end_matches("/home").to_owned());
    product.or_else(|| {
        element
            .offer_mappings
            .as_ref()?
            .iter()
            .map(|mapping| mapping.page_slug.clone())
            .find(|slug| !slug.is_empty())
    })
}

/// Giveaways that are live now or announced: offers whose remaining price is 0 %.
pub fn parse_free_games(body: &str) -> Result<Vec<FreeGame>> {
    let feed: Feed =
        serde_json::from_str(body).map_err(|error| MetadataError::Format(error.to_string()))?;
    let mut games = Vec::new();
    for element in feed.data.catalog.search_store.elements {
        let Some(promotions) = &element.promotions else {
            continue;
        };
        let free_offer = promotions
            .promotional_offers
            .iter()
            .chain(&promotions.upcoming_promotional_offers)
            .flat_map(|group| &group.promotional_offers)
            .find(|offer| offer.discount_setting.discount_percentage == 0);
        let Some(offer) = free_offer else {
            continue;
        };
        let (Some(starts_at), Some(ends_at)) = (
            parse_iso8601_utc(&offer.start_date),
            parse_iso8601_utc(&offer.end_date),
        ) else {
            continue;
        };
        let store_url = page_slug(&element)
            .map(|slug| format!("{STORE_PAGE}/{slug}"))
            .unwrap_or_else(|| FREE_GAMES_PAGE.to_owned());
        let cover_url = ["OfferImageTall", "Thumbnail", "DieselStoreFrontTall"]
            .iter()
            .find_map(|kind| element.key_images.iter().find(|image| image.kind == *kind))
            .map(|image| image.url.clone());
        games.push(FreeGame {
            id: element.id,
            title: element.title,
            store_url,
            cover_url,
            starts_at,
            ends_at,
        });
    }
    Ok(games)
}

pub async fn fetch_free_games(http: &reqwest::Client) -> Result<String> {
    let response = check_status(http.get(FREE_GAMES_URL).send().await?)?;
    Ok(response.text().await?)
}

#[cfg(test)]
mod tests {
    use super::*;

    const FEED: &str = r#"{"data":{"Catalog":{"searchStore":{"elements":[
      {"id":"a","title":"Graveyard Keeper","productSlug":"graveyard-keeper-fa5116","offerMappings":[],
       "keyImages":[{"type":"OfferImageWide","url":"wide.jpg"},{"type":"OfferImageTall","url":"tall.jpg"}],
       "promotions":{"promotionalOffers":[{"promotionalOffers":[{"startDate":"2026-12-20T16:00:00.000Z","endDate":"2026-12-21T16:00:00.000Z","discountSetting":{"discountType":"PERCENTAGE","discountPercentage":0}}]}],"upcomingPromotionalOffers":[]}},
      {"id":"b","title":"Mystery Game","productSlug":"[]","keyImages":[],
       "promotions":{"promotionalOffers":[],"upcomingPromotionalOffers":[{"promotionalOffers":[{"startDate":"2026-12-21T16:00:00.000Z","endDate":"2026-12-22T16:00:00.000Z","discountSetting":{"discountType":"PERCENTAGE","discountPercentage":0}}]}]}},
      {"id":"c","title":"Half Price","productSlug":"half","keyImages":[],
       "promotions":{"promotionalOffers":[{"promotionalOffers":[{"startDate":"2026-12-20T16:00:00.000Z","endDate":"2026-12-21T16:00:00.000Z","discountSetting":{"discountType":"PERCENTAGE","discountPercentage":50}}]}],"upcomingPromotionalOffers":[]}},
      {"id":"d","title":"No Promotion","promotions":null}
    ]}}}}"#;

    #[test]
    fn keeps_current_and_upcoming_giveaways_only() {
        let games = parse_free_games(FEED).unwrap();
        assert_eq!(games.len(), 2);
        let current = &games[0];
        assert_eq!(
            current.store_url,
            "https://store.epicgames.com/p/graveyard-keeper-fa5116"
        );
        assert_eq!(current.cover_url.as_deref(), Some("tall.jpg"));
        assert_eq!(current.ends_at - current.starts_at, 86_400);
        assert_eq!(games[1].store_url, FREE_GAMES_PAGE);
    }

    #[test]
    fn rejects_a_page_that_is_not_the_feed() {
        assert!(parse_free_games("<html></html>").is_err());
    }
}
