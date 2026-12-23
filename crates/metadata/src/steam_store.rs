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

/// The logo at 1280 pixels wide. Not every app has one.
pub fn large_logo_url(app_id: &str) -> String {
    format!("{STEAM_ASSETS}/{app_id}/logo_2x.png")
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
    /// False for DLC, soundtracks, demos, videos and hardware.
    pub is_game: bool,
}

/// Steam categories that say how a game is played, and so something about
/// taste. Every other category is a store service or an accessibility option
/// ("Steam Cloud", "Adjustable Text Size"); "Single-player" is left out too,
/// because nearly every game has it.
const PLAY_MODE_CATEGORIES: &[&str] = &[
    "Multi-player",
    "PvP",
    "Online PvP",
    "LAN PvP",
    "Shared/Split Screen PvP",
    "Co-op",
    "Online Co-op",
    "LAN Co-op",
    "Shared/Split Screen Co-op",
    "Shared/Split Screen",
    "Cross-Platform Multiplayer",
    "MMO",
    "VR Only",
    "VR Supported",
    "Includes level editor",
];

/// Steam categories that describe the store, not the game. Tags saved before
/// the parser dropped them are filtered with this list when read.
const SERVICE_CATEGORIES: &[&str] = &[
    "Single-player",
    "Steam Achievements",
    "Steam Cloud",
    "Steam Trading Cards",
    "Steam Workshop",
    "Steam Leaderboards",
    "Steam Timeline",
    "Steam Input API Support",
    "Stats",
    "Family Sharing",
    "In-App Purchases",
    "Downloadable Content",
    "Game demo",
    "Valve Anti-Cheat enabled",
    "HDR available",
    "Captions available",
    "Commentary available",
    "Remote Play Together",
    "Remote Play on TV",
    "Remote Play on Phone",
    "Remote Play on Tablet",
    "Full controller support",
    "Partial Controller Support",
    "Tracked Controller Support",
    "DualSense Controller Support",
    "DualShock Controller Support",
    "Gamepad Recommended",
    "Keyboard Only Option",
    "Mouse Only Option",
    "Touch Only Option",
    "Adjustable Difficulty",
    "Adjustable Text Size",
    "Camera Comfort",
    "Chat Speech-to-text",
    "Chat Text-to-speech",
    "Color Alternatives",
    "Custom Volume Controls",
    "Playable without Timed Input",
    "Save Anytime",
    "Stereo Sound",
    "Surround Sound",
    "Subtitle Options",
];

fn is_play_mode(category: &str) -> bool {
    PLAY_MODE_CATEGORIES
        .iter()
        .any(|mode| mode.eq_ignore_ascii_case(category))
}

/// True for a Steam store service or accessibility category, or one of
/// Steam's untranslated `#category_` keys.
pub fn is_service_category(tag: &str) -> bool {
    tag.starts_with("#category_")
        || SERVICE_CATEGORIES
            .iter()
            .any(|service| service.eq_ignore_ascii_case(tag))
}

#[derive(Debug, Deserialize)]
struct Envelope {
    success: bool,
    data: Option<Details>,
}

#[derive(Debug, Deserialize)]
struct Details {
    /// "game", "dlc", "music", "demo", "video", "hardware" and others.
    #[serde(rename = "type")]
    app_type: Option<String>,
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
        multiplayer: Some(
            patina_core::multiplayer::Multiplayer::from_steam_categories(
                details
                    .categories
                    .iter()
                    .map(|category| category.description.as_str()),
            ),
        )
        .filter(|modes| !modes.is_empty()),
        tags: details
            .categories
            .into_iter()
            .map(|category| category.description)
            .filter(|category| is_play_mode(category))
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
        // The store names no series or other releases.
        series: Vec::new(),
        related: Vec::new(),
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
        is_game: details
            .app_type
            .as_deref()
            .is_none_or(|kind| kind == "game"),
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

/// One line of a store page's requirements, such as `Memory`, `8 GB RAM`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RequirementLine {
    pub label: String,
    pub value: String,
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct StoreRequirements {
    pub minimum: Vec<RequirementLine>,
    pub recommended: Vec<RequirementLine>,
}

/// The `<li><strong>Label:</strong> value</li>` lines of one list.
fn requirement_lines(html: &str) -> Vec<RequirementLine> {
    html.split("<li>")
        .skip(1)
        .filter_map(|item| {
            let text = strip_html(item);
            let (label, value) = text.split_once(':')?;
            let (label, value) = (label.trim(), value.trim());
            (!label.is_empty() && !value.is_empty()).then(|| RequirementLine {
                label: label.to_owned(),
                value: value.to_owned(),
            })
        })
        .collect()
}

/// The Windows requirements of an `appdetails` answer, which Proton runs on
/// Linux too. `None` when the page lists none. Fetch the page in English so
/// labels read the same for every game.
pub fn parse_requirements(app_id: &str, body: &str) -> Result<Option<StoreRequirements>> {
    let envelopes: HashMap<String, serde_json::Value> = serde_json::from_str(body)
        .map_err(|error| crate::MetadataError::Format(error.to_string()))?;
    // Steam sends `[]` instead of an object when there are none.
    let Some(requirements) = envelopes
        .get(app_id)
        .and_then(|envelope| envelope.get("data"))
        .and_then(|data| data.get("pc_requirements"))
        .and_then(serde_json::Value::as_object)
    else {
        return Ok(None);
    };
    let list = |key: &str| {
        requirements
            .get(key)
            .and_then(serde_json::Value::as_str)
            .map(requirement_lines)
            .unwrap_or_default()
    };
    let parsed = StoreRequirements {
        minimum: list("minimum"),
        recommended: list("recommended"),
    };
    Ok((!parsed.minimum.is_empty() || !parsed.recommended.is_empty()).then_some(parsed))
}

/// Bytes in a size such as `8 GB RAM`, `8192 MB` or `1.5 GB`.
pub fn parse_size_bytes(text: &str) -> Option<u64> {
    const UNITS: [(&str, u64); 3] = [("TB", 1 << 40), ("GB", 1 << 30), ("MB", 1 << 20)];
    let upper = text.to_ascii_uppercase();
    let words: Vec<&str> = upper.split_whitespace().collect();
    for (index, word) in words.iter().enumerate() {
        let (number, unit) = match word.find(|character: char| character.is_ascii_alphabetic()) {
            Some(split) => (&word[..split], &word[split..]),
            None => (*word, words.get(index + 1).copied().unwrap_or_default()),
        };
        let Ok(number) = number.replace(',', ".").parse::<f64>() else {
            continue;
        };
        if let Some((_, scale)) = UNITS.iter().find(|(name, _)| unit.starts_with(name)) {
            return Some((number * *scale as f64) as u64);
        }
    }
    None
}

pub async fn fetch_featured(http: &reqwest::Client) -> Result<String> {
    let response = check_status(http.get(featured_url()).send().await?)?;
    Ok(response.text().await?)
}

pub async fn fetch_details(http: &reqwest::Client, app_id: &str, language: &str) -> Result<String> {
    let response = check_status(http.get(details_url(app_id, language)).send().await?)?;
    Ok(response.text().await?)
}

/// Steam's store image host; asset paths from `GetItems` are relative to it.
const ASSET_HOST: &str = "https://shared.akamai.steamstatic.com/store_item_assets";
const ITEMS_URL: &str = "https://api.steampowered.com/IStoreBrowseService/GetItems/v1/";
/// Apps per `GetItems` call; the request stays a short URL.
pub const ASSETS_BATCH: usize = 40;

/// Full URLs of an app's store art. Newer apps keep their art in hashed
/// folders, so the fixed paths of `cover_url` and `hero_url` 404 for them.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct StoreAssets {
    pub cover_url: Option<String>,
    pub hero_url: Option<String>,
    pub header_url: Option<String>,
    /// The same pictures at twice the size, for the apps that have them.
    pub large_cover_url: Option<String>,
    pub large_hero_url: Option<String>,
}

#[derive(Deserialize)]
struct ItemsBody {
    response: ItemsResponse,
}

#[derive(Deserialize)]
struct ItemsResponse {
    #[serde(default)]
    store_items: Vec<StoreItem>,
}

#[derive(Deserialize)]
struct StoreItem {
    appid: Option<u64>,
    assets: Option<ItemAssets>,
    reviews: Option<ItemReviews>,
}

#[derive(Deserialize)]
struct ItemReviews {
    summary_filtered: Option<ReviewSummaryBody>,
}

#[derive(Deserialize)]
struct ReviewSummaryBody {
    review_count: Option<u32>,
    percent_positive: Option<u8>,
}

/// Steam's user review totals for an app, all languages.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ReviewSummary {
    pub review_count: u32,
    pub percent_positive: Option<u8>,
}

#[derive(Deserialize)]
struct ItemAssets {
    asset_url_format: Option<String>,
    library_capsule: Option<String>,
    library_capsule_2x: Option<String>,
    library_hero: Option<String>,
    library_hero_2x: Option<String>,
    header: Option<String>,
}

impl ItemAssets {
    /// `asset_url_format` is `steam/apps/<id>/${FILENAME}?t=<version>`.
    fn url(&self, file: Option<&String>) -> Option<String> {
        let format = self.asset_url_format.as_ref()?;
        let file = file?;
        if file.is_empty() || file.contains("..") {
            return None;
        }
        Some(format!(
            "{ASSET_HOST}/{}",
            format.replace("${FILENAME}", file)
        ))
    }
}

/// Asset URLs by app id, from a `GetItems` answer.
pub fn parse_assets(body: &str) -> Result<HashMap<String, StoreAssets>> {
    let body: ItemsBody = serde_json::from_str(body)
        .map_err(|error| crate::MetadataError::Format(error.to_string()))?;
    Ok(body
        .response
        .store_items
        .into_iter()
        .filter_map(|item| {
            let app_id = item.appid?.to_string();
            let assets = item.assets?;
            Some((
                app_id,
                StoreAssets {
                    cover_url: assets.url(assets.library_capsule.as_ref()),
                    hero_url: assets.url(assets.library_hero.as_ref()),
                    header_url: assets.url(assets.header.as_ref()),
                    large_cover_url: assets.url(assets.library_capsule_2x.as_ref()),
                    large_hero_url: assets.url(assets.library_hero_2x.as_ref()),
                },
            ))
        })
        .collect())
}

/// Review totals by app id, from the same `GetItems` answer as the art.
/// An app without reviews yet is listed with a count of zero.
pub fn parse_reviews(body: &str) -> Result<HashMap<String, ReviewSummary>> {
    let body: ItemsBody = serde_json::from_str(body)
        .map_err(|error| crate::MetadataError::Format(error.to_string()))?;
    Ok(body
        .response
        .store_items
        .into_iter()
        .filter_map(|item| {
            let app_id = item.appid?.to_string();
            let summary = item.reviews.and_then(|reviews| reviews.summary_filtered);
            let review_count = summary
                .as_ref()
                .and_then(|summary| summary.review_count)
                .unwrap_or(0);
            let percent_positive = summary
                .and_then(|summary| summary.percent_positive)
                .filter(|percent| *percent <= 100 && review_count > 0);
            Some((
                app_id,
                ReviewSummary {
                    review_count,
                    percent_positive,
                },
            ))
        })
        .collect())
}

fn items_request(app_ids: &[&str]) -> String {
    let ids: Vec<serde_json::Value> = app_ids
        .iter()
        .filter_map(|id| id.parse::<u64>().ok())
        .map(|appid| serde_json::json!({ "appid": appid }))
        .collect();
    serde_json::json!({
        "ids": ids,
        "context": { "language": "english", "country_code": PRICE_COUNTRY },
        "data_request": { "include_assets": true, "include_reviews": true },
    })
    .to_string()
}

/// Store art paths for up to `ASSETS_BATCH` apps in one keyless call.
pub async fn fetch_assets(http: &reqwest::Client, app_ids: &[&str]) -> Result<String> {
    let url = reqwest::Url::parse_with_params(ITEMS_URL, &[("input_json", items_request(app_ids))])
        .map_err(|error| crate::MetadataError::Format(error.to_string()))?;
    let response = check_status(http.get(url).send().await?)?;
    Ok(response.text().await?)
}

/// The English store page, which is where Steam shows a developer's AI
/// disclosure; no API carries it.
pub async fn fetch_store_page(http: &reqwest::Client, app_id: &str) -> Result<String> {
    if !app_id.bytes().all(|byte| byte.is_ascii_digit()) {
        return Err(crate::MetadataError::Format("not an app id".to_owned()));
    }
    let url = format!("https://store.steampowered.com/app/{app_id}/?l=english&cc={PRICE_COUNTRY}");
    let response = check_status(http.get(url).send().await?)?;
    Ok(response.text().await?)
}

const AI_SECTION: &str = r#"id="game_area_content_descriptors""#;
const AI_HEADING: &str = "<h2>AI Generated Content Disclosure</h2>";
/// The heading sits right after the section's opening tag.
const AI_HEADING_WITHIN: usize = 400;

/// Whether the page has Steam's AI disclosure section. The heading must be
/// at the start of that section, so a description quoting it does not count.
pub fn has_ai_disclosure(page: &str) -> bool {
    page.match_indices(AI_SECTION).any(|(start, _)| {
        let end = (start + AI_HEADING_WITHIN).min(page.len());
        page.get(start..end)
            .is_some_and(|section| section.contains(AI_HEADING))
    })
}

/// Steam's trailer host; microtrailer paths from `GetItems` are relative to it.
const TRAILER_HOST: &str = "https://video.fastly.steamstatic.com/store_trailers";
/// Screenshots for a store front: 4, as on Steam's carousel.
pub const MEDIA_SCREENSHOTS: usize = 4;

/// Sharp art for a large slot: the library hero (1920 x 620), the logo,
/// screenshots in two sizes and a short silent preview trailer.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct StoreMedia {
    pub hero_url: Option<String>,
    pub logo_url: Option<String>,
    /// 600 x 338, for thumbnails and hover cards.
    pub screenshot_urls: Vec<String>,
    /// 1920 x 1080, for the large slot.
    pub screenshot_full_urls: Vec<String>,
    /// Eight seconds, 854 x 480, WebM.
    pub microtrailer_url: Option<String>,
}

#[derive(Deserialize)]
struct MediaBody {
    response: MediaResponse,
}

#[derive(Deserialize)]
struct MediaResponse {
    #[serde(default)]
    store_items: Vec<MediaItem>,
}

#[derive(Deserialize)]
struct MediaItem {
    appid: Option<u64>,
    assets: Option<ItemAssets>,
    screenshots: Option<MediaScreenshots>,
    trailers: Option<MediaTrailers>,
}

#[derive(Deserialize)]
struct MediaScreenshots {
    #[serde(default)]
    all_ages_screenshots: Vec<MediaScreenshot>,
}

#[derive(Deserialize)]
struct MediaScreenshot {
    filename: String,
    #[serde(default)]
    ordinal: u32,
}

#[derive(Deserialize)]
struct MediaTrailers {
    #[serde(default)]
    highlights: Vec<MediaTrailer>,
}

#[derive(Deserialize)]
struct MediaTrailer {
    #[serde(default)]
    microtrailer: Vec<MediaFile>,
}

#[derive(Deserialize)]
struct MediaFile {
    filename: String,
    #[serde(rename = "type")]
    mime: Option<String>,
}

/// A relative CDN path is used only when it stays plain: no `..`, no
/// scheme, no query tricks beyond Steam's `?t=` version.
fn is_plain_path(path: &str) -> bool {
    !path.is_empty()
        && !path.contains("..")
        && !path.contains("://")
        && !path.starts_with('/')
        && path
            .bytes()
            .all(|byte| byte.is_ascii_alphanumeric() || b"/_-.?=".contains(&byte))
}

/// `ss_<hash>.jpg?t=1` becomes `ss_<hash>.600x338.jpg?t=1`.
fn sized_screenshot(path: &str, size: &str) -> Option<String> {
    let (file, query) = path.split_once('?').unwrap_or((path, ""));
    let stem = file.strip_suffix(".jpg")?;
    let query = if query.is_empty() {
        String::new()
    } else {
        format!("?{query}")
    };
    Some(format!("{ASSET_HOST}/{stem}.{size}.jpg{query}"))
}

/// Media for one app from a `GetItems` answer, or `None` when Steam has
/// no such app.
pub fn parse_media(app_id: &str, body: &str) -> Result<Option<StoreMedia>> {
    let body: MediaBody = serde_json::from_str(body)
        .map_err(|error| crate::MetadataError::Format(error.to_string()))?;
    let Some(item) = body
        .response
        .store_items
        .into_iter()
        .find(|item| item.appid.map(|id| id.to_string()).as_deref() == Some(app_id))
    else {
        return Ok(None);
    };
    let hero_url = item
        .assets
        .as_ref()
        .and_then(|assets| assets.url(assets.library_hero.as_ref()));
    let mut shots = item
        .screenshots
        .map(|shots| shots.all_ages_screenshots)
        .unwrap_or_default();
    shots.sort_by_key(|shot| shot.ordinal);
    let plain: Vec<&str> = shots
        .iter()
        .map(|shot| shot.filename.as_str())
        .filter(|path| is_plain_path(path) && path.starts_with("steam/apps/"))
        .take(MEDIA_SCREENSHOTS)
        .collect();
    let microtrailer_url = item
        .trailers
        .into_iter()
        .flat_map(|trailers| trailers.highlights)
        .flat_map(|trailer| trailer.microtrailer)
        .find(|file| file.mime.as_deref() == Some("video/webm") && is_plain_path(&file.filename))
        .map(|file| format!("{TRAILER_HOST}/{}", file.filename));
    Ok(Some(StoreMedia {
        hero_url,
        logo_url: Some(format!("{ASSET_HOST}/steam/apps/{app_id}/logo.png")),
        screenshot_urls: plain
            .iter()
            .filter_map(|path| sized_screenshot(path, "600x338"))
            .collect(),
        screenshot_full_urls: plain
            .iter()
            .filter_map(|path| sized_screenshot(path, "1920x1080"))
            .collect(),
        microtrailer_url,
    }))
}

/// Art, screenshots and trailers for one app, in one keyless call.
pub async fn fetch_media(http: &reqwest::Client, app_id: &str) -> Result<String> {
    let appid: u64 = app_id
        .parse()
        .map_err(|_| crate::MetadataError::Format("not an app id".to_owned()))?;
    let request = serde_json::json!({
        "ids": [{ "appid": appid }],
        "context": { "language": "english", "country_code": PRICE_COUNTRY },
        "data_request": { "include_assets": true, "include_screenshots": true, "include_trailers": true },
    })
    .to_string();
    let url = reqwest::Url::parse_with_params(ITEMS_URL, &[("input_json", request)])
        .map_err(|error| crate::MetadataError::Format(error.to_string()))?;
    let response = check_status(http.get(url).send().await?)?;
    Ok(response.text().await?)
}

const PLAYERS_URL: &str =
    "https://api.steampowered.com/ISteamUserStats/GetNumberOfCurrentPlayers/v1/";

/// How many people play an app right now, in one keyless call.
pub async fn fetch_current_players(http: &reqwest::Client, app_id: &str) -> Result<String> {
    let url = reqwest::Url::parse_with_params(PLAYERS_URL, &[("appid", app_id)])
        .map_err(|error| crate::MetadataError::Format(error.to_string()))?;
    let response = check_status(http.get(url).send().await?)?;
    Ok(response.text().await?)
}

#[derive(Deserialize)]
struct PlayersBody {
    response: PlayersResponse,
}

#[derive(Deserialize)]
struct PlayersResponse {
    player_count: Option<u32>,
    result: Option<u8>,
}

/// The player count, or `None` when Steam has none for the app.
pub fn parse_current_players(body: &str) -> Result<Option<u32>> {
    let body: PlayersBody = serde_json::from_str(body)
        .map_err(|error| crate::MetadataError::Format(error.to_string()))?;
    Ok(body
        .response
        .player_count
        .filter(|_| body.response.result == Some(1)))
}

/// Lists from Steam's store search, games only (`category1=998`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SearchList {
    /// Sorted by how many people wishlist and follow each game.
    PopularUpcoming,
    /// Best sellers worldwide.
    TopSellers,
    /// Best reviewed.
    TopRated,
}

impl SearchList {
    fn query(self) -> &'static str {
        match self {
            Self::PopularUpcoming => "filter=popularcomingsoon&count=50",
            Self::TopSellers => "filter=globaltopsellers&count=100",
            Self::TopRated => "sort_by=Reviews_DESC&count=100",
        }
    }
}

/// One search list, in Steam's order.
pub async fn fetch_search(http: &reqwest::Client, list: SearchList) -> Result<String> {
    let url = format!(
        "https://store.steampowered.com/search/results/?{}&category1=998&json=1&l=english&cc={PRICE_COUNTRY}",
        list.query()
    );
    let response = check_status(http.get(url).send().await?)?;
    Ok(response.text().await?)
}

#[derive(Deserialize)]
struct SearchBody {
    #[serde(default)]
    items: Vec<SearchItem>,
}

#[derive(Deserialize)]
struct SearchItem {
    name: String,
    logo: Option<String>,
}

/// `(app id, title)` pairs in the search's order. The answer carries no
/// app id, only the capsule URL, whose path holds it: `/apps/<id>/`.
pub fn parse_search_results(body: &str) -> Result<Vec<(String, String)>> {
    let body: SearchBody = serde_json::from_str(body)
        .map_err(|error| crate::MetadataError::Format(error.to_string()))?;
    let mut seen = std::collections::HashSet::new();
    Ok(body
        .items
        .into_iter()
        .filter_map(|item| {
            let logo = item.logo?;
            let after = logo.split("/apps/").nth(1)?;
            let app_id = after.split('/').next()?;
            if app_id.is_empty() || !app_id.bytes().all(|byte| byte.is_ascii_digit()) {
                return None;
            }
            seen.insert(app_id.to_owned())
                .then(|| (app_id.to_owned(), item.name))
        })
        .collect())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reads_review_totals_from_store_items() {
        let body = r#"{"response":{"store_items":[
            {"appid":620,"reviews":{"summary_filtered":{"review_count":394119,"percent_positive":98,"review_score":9}}},
            {"appid":5628110},
            {"appid":7,"reviews":{"summary_filtered":{"review_count":0,"percent_positive":0}}}]}}"#;
        let reviews = parse_reviews(body).unwrap();
        assert_eq!(
            reviews["620"],
            ReviewSummary {
                review_count: 394_119,
                percent_positive: Some(98)
            }
        );
        assert_eq!(reviews["5628110"].review_count, 0);
        assert_eq!(reviews["7"].percent_positive, None);
    }

    #[test]
    fn finds_the_ai_disclosure_section_only() {
        let disclosed = r#"<div class="game_page_autocollapse">
		<div id="game_area_content_descriptors" class="game_area_description">
			<h2>AI Generated Content Disclosure</h2><p>The developers describe"#;
        assert!(has_ai_disclosure(disclosed));
        let quoted = r#"<div id="game_area_description"><h2>AI Generated Content Disclosure</h2></div>
            <div id="game_area_content_descriptors"><h2>Mature Content Description</h2></div>"#;
        assert!(!has_ai_disclosure(quoted));
        assert!(!has_ai_disclosure("<html>Portal 2</html>"));
    }

    #[test]
    fn reads_media_and_refuses_odd_paths() {
        let body = r#"{"response":{"store_items":[{"appid":1145360,
            "assets":{"asset_url_format":"steam/apps/1145360/${FILENAME}?t=1","library_hero":"library_hero.jpg"},
            "screenshots":{"all_ages_screenshots":[
                {"filename":"steam/apps/1145360/ss_b.jpg?t=1","ordinal":2},
                {"filename":"steam/apps/1145360/ss_a.jpg?t=1","ordinal":1},
                {"filename":"../../etc/passwd.jpg","ordinal":3}]},
            "trailers":{"highlights":[{"microtrailer":[
                {"filename":"1145360/312686/abc/1/microtrailer.webm","type":"video/webm"},
                {"filename":"1145360/312686/abc/1/microtrailer.mp4","type":"video/mp4"}]}]}}]}}"#;
        let media = parse_media("1145360", body).unwrap().unwrap();
        assert_eq!(
            media.hero_url.as_deref(),
            Some(
                "https://shared.akamai.steamstatic.com/store_item_assets/steam/apps/1145360/library_hero.jpg?t=1"
            )
        );
        assert_eq!(
            media.screenshot_urls,
            [
                "https://shared.akamai.steamstatic.com/store_item_assets/steam/apps/1145360/ss_a.600x338.jpg?t=1",
                "https://shared.akamai.steamstatic.com/store_item_assets/steam/apps/1145360/ss_b.600x338.jpg?t=1",
            ]
        );
        assert!(media.screenshot_full_urls[0].ends_with("ss_a.1920x1080.jpg?t=1"));
        assert_eq!(
            media.microtrailer_url.as_deref(),
            Some(
                "https://video.fastly.steamstatic.com/store_trailers/1145360/312686/abc/1/microtrailer.webm"
            )
        );
        assert_eq!(parse_media("7", body).unwrap(), None);
    }

    #[test]
    fn reads_current_players() {
        let found = r#"{"response":{"player_count":2355,"result":1}}"#;
        assert_eq!(parse_current_players(found).unwrap(), Some(2355));
        let missing = r#"{"response":{"result":42}}"#;
        assert_eq!(parse_current_players(missing).unwrap(), None);
        assert!(parse_current_players("<html>").is_err());
    }

    #[test]
    fn reads_app_ids_from_search_capsules() {
        let body = r#"{"desc":"","items":[
            {"name":"ANANTA","logo":"https://shared.fastly.steamstatic.com/store_item_assets/steam/apps/4814120/2dd5/capsule_sm_120.jpg?t=1"},
            {"name":"Bundle","logo":"https://shared.fastly.steamstatic.com/store_item_assets/steam/bundles/55/x.jpg"},
            {"name":"ANANTA again","logo":"https://x.invalid/steam/apps/4814120/y.jpg"},
            {"name":"No logo"}]}"#;
        assert_eq!(
            parse_search_results(body).unwrap(),
            [("4814120".to_owned(), "ANANTA".to_owned())]
        );
    }

    #[test]
    fn reads_the_requirements_lists() {
        let body = r#"{"220":{"success":true,"data":{"pc_requirements":{"minimum":"<strong>Minimum:</strong><br><ul class=\"bb_ul\"><li><strong>OS:</strong> Windows 10<br></li><li><strong>Processor:</strong> Intel Core i5-4460<br></li><li><strong>Memory:</strong> 8 GB RAM<br></li><li><strong>Storage:</strong> 50 GB available space</li></ul>","recommended":"<strong>Recommended:</strong><br><ul class=\"bb_ul\"><li><strong>Memory:</strong> 16 GB RAM</li></ul>"}}}}"#;
        let requirements = parse_requirements("220", body).unwrap().unwrap();
        assert_eq!(requirements.minimum.len(), 4);
        assert_eq!(
            requirements.minimum[2],
            RequirementLine {
                label: "Memory".to_owned(),
                value: "8 GB RAM".to_owned()
            }
        );
        assert_eq!(requirements.recommended[0].value, "16 GB RAM");
        let none = r#"{"220":{"success":true,"data":{"pc_requirements":[]}}}"#;
        assert_eq!(parse_requirements("220", none).unwrap(), None);
    }

    #[test]
    fn reads_sizes() {
        assert_eq!(parse_size_bytes("8 GB RAM"), Some(8 << 30));
        assert_eq!(parse_size_bytes("8192 MB RAM"), Some(8 << 30));
        assert_eq!(parse_size_bytes("1.5GB"), Some(3 << 29));
        assert_eq!(parse_size_bytes("Version 11"), None);
    }

    #[test]
    fn parses_a_store_page() {
        let body = r#"{"620":{"success":true,"data":{"type":"game","name":"Portal 2","short_description":"The &quot;Perpetual Testing Initiative&quot; has been expanded.","developers":["Valve"],"publishers":["Valve"],"genres":[{"id":"1","description":"Action"},{"id":"25","description":"Adventure"}],"categories":[{"id":2,"description":"Single-player"},{"id":9,"description":"Co-op"}],"release_date":{"coming_soon":false,"date":"18 Apr, 2011"},"content_descriptors":{"ids":[],"notes":null}}}}"#;
        let found = parse_details("620", body).unwrap().unwrap();
        assert_eq!(
            found.description.as_deref(),
            Some("The \"Perpetual Testing Initiative\" has been expanded.")
        );
        assert_eq!(found.developer.as_deref(), Some("Valve"));
        assert_eq!(found.genres, ["Action", "Adventure"]);
        // Single-player is on nearly every game, so it says nothing about taste.
        assert_eq!(found.tags, ["Co-op"]);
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

    #[test]
    fn reads_hashed_and_plain_asset_paths() {
        let body = r#"{"response":{"store_items":[
            {"appid":3764200,"assets":{"asset_url_format":"steam/apps/3764200/${FILENAME}?t=1797557257",
              "library_capsule":"ed3b/library_capsule.jpg","library_capsule_2x":"ed3b/library_capsule_2x.jpg","library_hero":"90d7/library_hero.jpg","header":"ce54/header.jpg"}},
            {"appid":620,"assets":{"asset_url_format":"steam/apps/620/${FILENAME}?t=1",
              "library_capsule":"library_600x900.jpg"}},
            {"appid":7,"assets":{"asset_url_format":"steam/apps/7/${FILENAME}","library_capsule":"../../evil.jpg"}},
            {"appid":8}
        ]}}"#;
        let assets = parse_assets(body).expect("parses");
        let requiem = &assets["3764200"];
        assert_eq!(
            requiem.cover_url.as_deref(),
            Some(
                "https://shared.akamai.steamstatic.com/store_item_assets/steam/apps/3764200/ed3b/library_capsule.jpg?t=1797557257"
            )
        );
        assert!(
            requiem
                .hero_url
                .as_deref()
                .is_some_and(|url| url.contains("90d7/library_hero.jpg"))
        );
        assert!(
            requiem
                .large_cover_url
                .as_deref()
                .is_some_and(|url| url.contains("ed3b/library_capsule_2x.jpg"))
        );
        assert_eq!(requiem.large_hero_url, None, "not every app has one");
        assert_eq!(assets["620"].hero_url, None);
        assert_eq!(
            assets["7"].cover_url, None,
            "paths that climb out are refused"
        );
        assert!(!assets.contains_key("8"));
        assert!(items_request(&["620", "not a number"]).contains(r#""ids":[{"appid":620}]"#));
    }

    #[test]
    fn keeps_play_modes_and_drops_store_services() {
        let body = r#"{"10":{"success":true,"data":{"type":"game","name":"Co-op game",
            "categories":[{"id":2,"description":"Single-player"},{"id":9,"description":"Co-op"},
                          {"id":29,"description":"Steam Trading Cards"},{"id":1,"description":"Multi-player"}]}}}"#;
        let listing = parse_listing("10", body).expect("parses").expect("listing");
        assert_eq!(listing.metadata.tags, vec!["Co-op", "Multi-player"]);
        assert!(listing.is_game);
        assert!(is_service_category("Steam Cloud"));
        assert!(is_service_category("#category_playable_at_your_own_pace"));
        assert!(
            !is_service_category("Roguelike"),
            "tags from other sources stay"
        );
    }

    #[test]
    fn marks_soundtracks_and_hardware_as_not_games() {
        for kind in ["music", "hardware", "dlc", "demo"] {
            let body = format!(
                r#"{{"11":{{"success":true,"data":{{"type":"{kind}","name":"Not a game"}}}}}}"#
            );
            let listing = parse_listing("11", &body)
                .expect("parses")
                .expect("listing");
            assert!(!listing.is_game, "{kind}");
        }
    }
}
