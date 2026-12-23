//! Steam's whole store, without a key: its search page, its store query
//! service, item details in batches, tag names and the most played chart.
//!
//! What was checked against the live answers on 2026-12-23:
//! - `search/results?infinite=1` answers JSON with rows of HTML. `count` works
//!   up to 100 and `start` is a row number.
//! - `tags=`, `category2=` and `category3=` need every id given; none of them
//!   can ask for "one of these".
//! - `maxprice=` takes `free` or a multiple of 5 up to 60; anything else is
//!   ignored without a word.
//! - `sort_by=Discount_DESC` does not exist and is ignored.
//! - There is no filter for release years or review percent.
//! - `IStoreQueryService/Query` has all of those (years, a review score, a
//!   smallest discount, "one of these categories") but no text and no price
//!   sort. Its sort numbers are not documented: the ones used here give the
//!   same first games as the search page's sorts of the same name.
//! - The search page refuses the 31st call within a minute, for a minute.
//! - Release dates everywhere are the ones on Steam: Fallout came in 2015.

use std::collections::{HashMap, HashSet};

use serde::{Deserialize, Serialize};

use crate::dates::{civil_date, parse_store_date};
use crate::steam_store::{ADULT_DESCRIPTORS, ItemAssets, PRICE_COUNTRY, Price, is_play_mode};
use crate::{MetadataError, Result, check_status, strip_html};

const SEARCH_URL: &str = "https://store.steampowered.com/search/results/";
const SUGGEST_URL: &str = "https://store.steampowered.com/search/suggest";
const QUERY_URL: &str = "https://api.steampowered.com/IStoreQueryService/Query/v1/";
const ITEMS_URL: &str = "https://api.steampowered.com/IStoreBrowseService/GetItems/v1/";
const CHART_URL: &str = "https://api.steampowered.com/ISteamChartsService/GetMostPlayedGames/v1/";
/// Games only: DLC, soundtracks, demos and software have other ids.
const GAMES_CATEGORY: &str = "998";
/// Games per `GetItems` call; the request stays a short URL.
pub const ITEMS_BATCH: usize = 50;
/// `maxprice` takes steps of five dollars, up to sixty.
const PRICE_STEP_CENTS: i64 = 500;
const PRICE_STEP_MAX_CENTS: i64 = 6_000;
/// Prices are asked for in the United States, so they are in dollars.
const CURRENCY: &str = "USD";
const GAME_ITEM_TYPE: u8 = 0;
const TAGS_PER_GAME: u8 = 20;
/// The rest of the twenty tags are what a few people thought of.
const MAIN_TAGS: usize = 10;

/// Rating boards the catalog also reads. Steam's own guesses are left out.
const ESRB: u32 = 1;
const PEGI: u32 = 2;
const USK: u32 = 4;
/// Countries whose answers carry PEGI and USK ratings; the United States give ESRB.
pub const RATING_COUNTRIES: [&str; 2] = ["GB", "DE"];

/// Steam's genre tags, with the names its store pages use for the genres.
const GENRE_TAGS: &[(u32, &str)] = &[
    (19, "Action"),
    (21, "Adventure"),
    (122, "RPG"),
    (9, "Strategy"),
    (599, "Simulation"),
    (597, "Casual"),
    (492, "Indie"),
    (701, "Sports"),
    (699, "Racing"),
    (128, "Massively Multiplayer"),
    (493, "Early Access"),
    (113, "Free To Play"),
];
/// "Utilities" and "Software": an app that the store files as a game.
const SOFTWARE_TAGS: &[u32] = &[87, 8013];
/// Tags come most used first; a joke tag on a game sits further down.
const SOFTWARE_TAG_WITHIN: usize = 5;

/// Steam's player categories, with the names its store pages use.
const PLAYER_CATEGORIES: &[(u32, &str)] = &[
    (1, "Multi-player"),
    (9, "Co-op"),
    (20, "MMO"),
    (24, "Shared/Split Screen"),
    (27, "Cross-Platform Multiplayer"),
    (36, "Online PvP"),
    (37, "Shared/Split Screen PvP"),
    (38, "Online Co-op"),
    (39, "Shared/Split Screen Co-op"),
    (47, "LAN PvP"),
    (48, "LAN Co-op"),
    (49, "PvP"),
];
pub const FULL_CONTROLLER_CATEGORY: u32 = 28;
/// Steam Deck: 2 is playable, 3 is verified.
pub const DECK_READY: [u8; 2] = [2, 3];

/// A game as the store's lists describe it.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct StoreGame {
    pub app_id: u64,
    pub title: String,
    /// Most used first.
    pub tag_ids: Vec<u32>,
    pub descriptor_ids: Vec<u32>,
    pub category_ids: Vec<u32>,
    pub deck: Option<u8>,
    /// When it came to Steam.
    pub release_date: Option<i64>,
    /// When it first came out, where the store gives that apart.
    #[serde(default)]
    pub original_release_date: Option<i64>,
    pub is_coming_soon: bool,
    pub is_free: bool,
    pub price: Option<Price>,
    pub discount_ends_at: Option<i64>,
    pub percent_positive: Option<u8>,
    pub review_count: Option<u32>,
    /// The strictest of the ESRB, PEGI and USK ratings read so far, in years.
    pub age_rating: Option<u8>,
    /// Read from `GetItems` or the query service: the kind of app and its
    /// categories are known, not only what a search row shows.
    pub has_details: bool,
    pub cover_url: Option<String>,
}

impl StoreGame {
    pub fn is_adult(&self) -> bool {
        self.descriptor_ids
            .iter()
            .any(|id| ADULT_DESCRIPTORS.contains(id))
    }

    pub fn genres(&self) -> Vec<String> {
        self.tag_ids
            .iter()
            .take(MAIN_TAGS)
            .filter_map(|id| genre_name(*id))
            .map(str::to_owned)
            .collect()
    }

    /// The ways to play together, named as on a store page.
    pub fn play_modes(&self) -> Vec<String> {
        PLAYER_CATEGORIES
            .iter()
            .filter(|(id, name)| self.category_ids.contains(id) && is_play_mode(name))
            .map(|(_, name)| (*name).to_owned())
            .collect()
    }

    pub fn is_software(&self) -> bool {
        self.tag_ids
            .iter()
            .take(SOFTWARE_TAG_WITHIN)
            .any(|id| SOFTWARE_TAGS.contains(id))
    }

    pub fn release_year(&self) -> Option<i32> {
        year_of(self.release_date?)
    }

    /// The year the store says a game first came out, on any system.
    pub fn original_year(&self) -> Option<i32> {
        year_of(self.original_release_date?)
    }

    pub fn discount_percent(&self) -> i64 {
        self.price
            .as_ref()
            .map_or(0, |price| price.discount_percent)
    }

    /// What it costs now; `None` when the store gives no price.
    pub fn cents(&self) -> Option<i64> {
        if self.is_free {
            return Some(0);
        }
        self.price.as_ref().map(|price| price.final_cents)
    }
}

fn year_of(date: i64) -> Option<i32> {
    let (year, _, _) = civil_date(date);
    i32::try_from(year).ok()
}

pub fn genre_name(tag_id: u32) -> Option<&'static str> {
    GENRE_TAGS
        .iter()
        .find(|(id, _)| *id == tag_id)
        .map(|(_, name)| *name)
}

/// The search page's filters. Every tag and category given is required.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct SearchFilters {
    pub text: String,
    pub tags: Vec<u32>,
    pub is_on_sale: bool,
    /// `globaltopsellers`, `popularnew`, `popularcomingsoon` or `comingsoon`.
    pub list: Option<&'static str>,
    pub sort: Option<&'static str>,
    pub max_price_cents: Option<i64>,
    pub player_categories: Vec<u32>,
    pub has_controller: bool,
    pub is_deck_ready: bool,
}

impl SearchFilters {
    /// The query string without `start` and `count`; also names the search.
    pub fn query(&self) -> String {
        let join = |ids: &[u32]| {
            let ids: Vec<String> = ids.iter().map(u32::to_string).collect();
            ids.join(",")
        };
        let country = PRICE_COUNTRY.to_lowercase();
        let mut url = reqwest::Url::parse(SEARCH_URL).expect("a constant address");
        {
            let mut query = url.query_pairs_mut();
            query
                .append_pair("category1", GAMES_CATEGORY)
                .append_pair("infinite", "1")
                // Leaves out the account's own preferences; there is no account.
                .append_pair("ndl", "1")
                .append_pair("cc", &country)
                .append_pair("l", "english");
            if !self.text.is_empty() {
                query.append_pair("term", &self.text);
            }
            if !self.tags.is_empty() {
                query.append_pair("tags", &join(&self.tags));
            }
            if self.is_on_sale {
                query.append_pair("specials", "1");
            }
            if let Some(list) = self.list {
                query.append_pair("filter", list);
            }
            if let Some(sort) = self.sort {
                query.append_pair("sort_by", sort);
            }
            if let Some(price) = self.max_price_cents.and_then(price_step) {
                query.append_pair("maxprice", &price);
            }
            if self.has_controller {
                query.append_pair("category2", &FULL_CONTROLLER_CATEGORY.to_string());
            }
            if !self.player_categories.is_empty() {
                query.append_pair("category3", &join(&self.player_categories));
            }
            if self.is_deck_ready {
                query.append_pair("deck_compatibility", "2,3");
            }
        }
        url.query().unwrap_or_default().to_owned()
    }
}

/// The smallest price step that holds `cents`. `None` above the last step:
/// the caller then filters by itself, as it must between two steps.
fn price_step(cents: i64) -> Option<String> {
    if cents <= 0 {
        return Some("free".to_owned());
    }
    let stepped = (cents + PRICE_STEP_CENTS - 1) / PRICE_STEP_CENTS * PRICE_STEP_CENTS;
    (stepped <= PRICE_STEP_MAX_CENTS).then(|| (stepped / 100).to_string())
}

/// Whether the search page keeps to `cents` exactly.
pub fn is_price_step(cents: i64) -> bool {
    cents <= 0 || (cents % PRICE_STEP_CENTS == 0 && cents <= PRICE_STEP_MAX_CENTS)
}

/// One answer of a list. Rows that are not single games are `None`, so the
/// next `start` still counts them.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct StoreRows {
    pub total: u32,
    pub rows: Vec<Option<StoreGame>>,
}

pub async fn fetch_search_page(
    http: &reqwest::Client,
    query: &str,
    start: u32,
    count: u32,
) -> Result<String> {
    let url = format!("{SEARCH_URL}?query&start={start}&count={count}&{query}");
    let response = check_status(http.get(url).send().await?)?;
    Ok(response.text().await?)
}

#[derive(Deserialize)]
struct SearchBody {
    #[serde(default)]
    success: u8,
    #[serde(default)]
    results_html: String,
    #[serde(default)]
    total_count: u32,
}

/// The rows of a search page. `now` tells upcoming games by their date.
pub fn parse_search_page(body: &str, now: i64) -> Result<StoreRows> {
    let body: SearchBody =
        serde_json::from_str(body).map_err(|error| MetadataError::Format(error.to_string()))?;
    if body.success != 1 {
        return Err(MetadataError::Format(
            "the search did not succeed".to_owned(),
        ));
    }
    let rows = body
        .results_html
        .split("<a href=")
        .skip(1)
        .filter(|row| row.contains("search_result_row"))
        .map(|row| parse_search_row(row, now))
        .collect::<Vec<_>>();
    // Steam changed its page: an error is better than an empty store.
    if rows.is_empty() && body.results_html.contains("data-ds-") {
        return Err(MetadataError::Format(
            "no rows in the search page".to_owned(),
        ));
    }
    Ok(StoreRows {
        total: body.total_count,
        rows,
    })
}

fn between<'a>(text: &'a str, start: &str, end: &str) -> Option<&'a str> {
    let after = &text[text.find(start)? + start.len()..];
    Some(&after[..after.find(end)?])
}

fn id_list(text: Option<&str>) -> Vec<u32> {
    text.unwrap_or_default()
        .split(',')
        .filter_map(|id| id.trim().parse().ok())
        .collect()
}

fn parse_search_row(row: &str, now: i64) -> Option<StoreGame> {
    // Bundles and packages have a `Sub_` or `Bundle_` key, and packages list
    // several app ids.
    let key = between(row, "data-ds-itemkey=\"", "\"")?;
    let app_id: u64 = key.strip_prefix("App_")?.parse().ok()?;
    let title = strip_html(between(row, "<span class=\"title\">", "</span>")?);
    if title.is_empty() {
        return None;
    }
    let released = between(row, "search_released", "</div>")
        .and_then(|text| text.split_once('>'))
        .map(|(_, text)| text.trim())
        .unwrap_or_default();
    let release_date = parse_store_date(released);
    let is_free = row.contains("discount_final_price free");
    let (percent_positive, review_count) = between(row, "data-tooltip-html=\"", "\"")
        .map(parse_review_tooltip)
        .unwrap_or_default();
    Some(StoreGame {
        app_id,
        title,
        tag_ids: id_list(between(row, "data-ds-tagids=\"[", "]")),
        descriptor_ids: id_list(between(row, "data-ds-descids=\"[", "]")),
        release_date,
        is_coming_soon: release_date.is_none_or(|date| date > now),
        is_free,
        price: if is_free { None } else { parse_row_price(row) },
        percent_positive,
        review_count,
        ..StoreGame::default()
    })
}

/// The price block of a row. Free games keep the price of their paid extras
/// in `data-price-final`, so the caller asks about "free" first.
fn parse_row_price(row: &str) -> Option<Price> {
    let block = &row[row.find("search_discount_block")?..];
    let final_text = between(block, "discount_final_price\">", "<")?;
    let final_cents = parse_dollars(final_text)?;
    let original_cents = between(block, "discount_original_price\">", "<")
        .and_then(parse_dollars)
        .unwrap_or(final_cents);
    let discount_percent = between(block, "discount_pct\"", "</div>")
        .and_then(|text| text.rsplit('>').next())
        .and_then(|text| {
            text.trim_matches(|character: char| !character.is_ascii_digit())
                .parse()
                .ok()
        })
        .unwrap_or(0);
    Some(Price {
        currency: CURRENCY.to_owned(),
        initial_cents: original_cents.max(final_cents),
        final_cents,
        discount_percent,
    })
}

/// `$1,059.99` in cents.
fn parse_dollars(text: &str) -> Option<i64> {
    let text = text.trim().strip_prefix('$')?.replace(',', "");
    let (dollars, cents) = text.split_once('.').unwrap_or((&text, "0"));
    Some(dollars.parse::<i64>().ok()? * 100 + cents.parse::<i64>().ok()?)
}

/// `Very Positive&lt;br&gt;89% of the 410,108 user reviews ...`.
fn parse_review_tooltip(text: &str) -> (Option<u8>, Option<u32>) {
    let Some((before, after)) = text.split_once("% of the ") else {
        return (None, None);
    };
    let digits = before
        .rfind(|character: char| !character.is_ascii_digit())
        .map_or(before, |index| {
            // The character before the number may be longer than one byte.
            before[index..].trim_start_matches(|character: char| !character.is_ascii_digit())
        });
    let percent = digits.parse::<u8>().ok().filter(|percent| *percent <= 100);
    let count = after
        .split_whitespace()
        .next()
        .and_then(|count| count.replace(',', "").parse().ok());
    match (percent, count) {
        (Some(percent), Some(count)) => (Some(percent), Some(count)),
        _ => (None, None),
    }
}

/// Up to five store matches for the beginning of a title, which the search
/// page itself is poor at: `eld` finds nothing like ELDEN RING there.
pub async fn fetch_suggestions(http: &reqwest::Client, text: &str) -> Result<String> {
    let url = reqwest::Url::parse_with_params(
        SUGGEST_URL,
        &[
            ("term", text),
            ("f", "games"),
            ("cc", PRICE_COUNTRY),
            ("realm", "1"),
            ("l", "english"),
            ("use_store_query", "1"),
        ],
    )
    .map_err(|error| MetadataError::Format(error.to_string()))?;
    let response = check_status(http.get(url).send().await?)?;
    Ok(response.text().await?)
}

/// App ids and titles, in the store's order. DLC is among them.
pub fn parse_suggestions(html: &str) -> Vec<(u64, String)> {
    html.split("<a ")
        .skip(1)
        .filter(|row| row.contains("match_app"))
        .filter_map(|row| {
            let app_id = between(row, "data-ds-appid=\"", "\"")?.parse().ok()?;
            let title = strip_html(
                between(row, "<div class=\"match_name", "</div>")?
                    .split_once('>')?
                    .1,
            );
            (!title.is_empty()).then_some((app_id, title))
        })
        .collect()
}

/// An order of the store query service.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum QuerySort {
    Name = 1,
    TopSellers = 10,
    GlobalTopSellers = 11,
    Reviews = 21,
    MostPlayed = 30,
    Released = 40,
}

/// The store query service's filters.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct QueryFilters {
    pub sort: QuerySort,
    pub tags: Vec<u32>,
    /// A game needs one category of each group.
    pub categories: Vec<Vec<u32>>,
    pub is_free: bool,
    pub min_discount: Option<u8>,
    pub min_positive: Option<u8>,
    /// Unix seconds.
    pub released_after: Option<i64>,
    pub released_before: Option<i64>,
    pub is_released: bool,
    pub is_coming_soon: bool,
    pub is_deck_ready: bool,
}

impl QueryFilters {
    pub fn new(sort: QuerySort) -> Self {
        Self {
            sort,
            tags: Vec::new(),
            categories: Vec::new(),
            is_free: false,
            min_discount: None,
            min_positive: None,
            released_after: None,
            released_before: None,
            is_released: false,
            is_coming_soon: false,
            is_deck_ready: false,
        }
    }

    /// The request as JSON; with `start` at 0 it also names the query.
    pub fn request(&self, start: u32, count: u32) -> String {
        let mut filters = serde_json::json!({ "type_filters": { "include_games": true } });
        let mut set = |name: &str, value: serde_json::Value| filters[name] = value;
        if self.is_released {
            set("released_only", true.into());
        }
        if self.is_coming_soon {
            set("coming_soon_only", true.into());
        }
        if !self.tags.is_empty() {
            let groups: Vec<_> = self
                .tags
                .iter()
                .map(|tag| serde_json::json!({ "tagids": [tag] }))
                .collect();
            set("tagids_must_match", groups.into());
        }
        if !self.categories.is_empty() {
            let groups: Vec<_> = self
                .categories
                .iter()
                .map(|ids| serde_json::json!({ "categoryids": ids }))
                .collect();
            set("categoryids_must_match", groups.into());
        }
        if self.is_free {
            set(
                "price_filters",
                serde_json::json!({ "only_free_items": true }),
            );
        } else if let Some(percent) = self.min_discount {
            set(
                "price_filters",
                serde_json::json!({ "min_discount_percent": percent }),
            );
        }
        if let Some(score) = self.min_positive.and_then(review_score) {
            set(
                "review_score_filter",
                serde_json::json!({ "min_score": score }),
            );
        }
        if self.released_after.is_some() || self.released_before.is_some() {
            // Type 1 is the release date; the service reads 32 bit seconds.
            let clamp = |date: i64| date.clamp(0, i64::from(i32::MAX));
            set(
                "release_date_filter",
                serde_json::json!({
                    "release_date_type": 1,
                    "start_date": clamp(self.released_after.unwrap_or(0)),
                    "end_date": clamp(self.released_before.unwrap_or(i64::MAX)),
                }),
            );
        }
        if self.is_deck_ready {
            set(
                "compatibility_filter",
                serde_json::json!({ "device": 1, "categories": DECK_READY }),
            );
        }
        serde_json::json!({
            "query": { "start": start, "count": count, "sort": self.sort as i32, "filters": filters },
            "context": { "language": "english", "country_code": PRICE_COUNTRY },
            "data_request": item_details_request(),
        })
        .to_string()
    }
}

/// Steam's nine review scores: 5 is mixed (40 % and up), 6 mostly positive
/// (70 %), 7 positive and 8 very positive (80 %). The nearest one below, as
/// the exact percent is checked afterwards.
fn review_score(percent: u8) -> Option<u8> {
    match percent {
        80.. => Some(7),
        70.. => Some(6),
        40.. => Some(5),
        _ => None,
    }
}

fn item_details_request() -> serde_json::Value {
    serde_json::json!({
        "include_assets": true,
        "include_reviews": true,
        "include_release": true,
        "include_platforms": true,
        "include_ratings": true,
        "include_tag_count": TAGS_PER_GAME,
    })
}

async fn fetch_service(http: &reqwest::Client, url: &str, request: String) -> Result<String> {
    let url = reqwest::Url::parse_with_params(url, &[("input_json", request)])
        .map_err(|error| MetadataError::Format(error.to_string()))?;
    let response = check_status(http.get(url).send().await?)?;
    Ok(response.text().await?)
}

pub async fn fetch_query(
    http: &reqwest::Client,
    filters: &QueryFilters,
    start: u32,
    count: u32,
) -> Result<String> {
    fetch_service(http, QUERY_URL, filters.request(start, count)).await
}

/// Details of up to `ITEMS_BATCH` apps. Ratings are the ones of `country`.
pub async fn fetch_items(http: &reqwest::Client, app_ids: &[u64], country: &str) -> Result<String> {
    let ids: Vec<_> = app_ids
        .iter()
        .map(|id| serde_json::json!({ "appid": id }))
        .collect();
    let request = serde_json::json!({
        "ids": ids,
        "context": { "language": "english", "country_code": country },
        "data_request": item_details_request(),
    });
    fetch_service(http, ITEMS_URL, request.to_string()).await
}

#[derive(Deserialize)]
struct ServiceBody {
    response: ServiceResponse,
}

#[derive(Deserialize)]
struct ServiceResponse {
    metadata: Option<ServiceMetadata>,
    #[serde(default)]
    store_items: Vec<serde_json::Value>,
}

#[derive(Deserialize)]
struct ServiceMetadata {
    #[serde(default)]
    total_matching_records: u32,
}

#[derive(Deserialize)]
struct Item {
    appid: Option<u64>,
    #[serde(default)]
    name: String,
    #[serde(rename = "type")]
    kind: Option<u8>,
    #[serde(default)]
    visible: bool,
    #[serde(default)]
    is_free: bool,
    #[serde(default)]
    is_coming_soon: bool,
    #[serde(default)]
    tagids: Vec<u32>,
    #[serde(default)]
    content_descriptorids: Vec<u32>,
    categories: Option<ItemCategories>,
    reviews: Option<ItemReviews>,
    release: Option<ItemRelease>,
    platforms: Option<ItemPlatforms>,
    game_rating: Option<ItemRating>,
    best_purchase_option: Option<ItemPurchase>,
    assets: Option<ItemAssets>,
}

#[derive(Deserialize)]
struct ItemCategories {
    #[serde(default)]
    supported_player_categoryids: Vec<u32>,
    #[serde(default)]
    controller_categoryids: Vec<u32>,
}

#[derive(Deserialize)]
struct ItemReviews {
    summary_filtered: Option<ItemReviewSummary>,
}

#[derive(Deserialize)]
struct ItemReviewSummary {
    #[serde(default)]
    review_count: u32,
    percent_positive: Option<u8>,
}

#[derive(Deserialize)]
struct ItemRelease {
    steam_release_date: Option<i64>,
    original_release_date: Option<i64>,
    #[serde(default)]
    is_coming_soon: bool,
}

#[derive(Deserialize)]
struct ItemPlatforms {
    steam_deck_compat_category: Option<u8>,
}

#[derive(Deserialize)]
struct ItemRating {
    #[serde(default)]
    rating: String,
    agency: Option<u32>,
    #[serde(default)]
    required_age: u8,
}

#[derive(Deserialize)]
struct ItemPurchase {
    /// Amounts are strings.
    final_price_in_cents: Option<String>,
    original_price_in_cents: Option<String>,
    #[serde(default)]
    discount_pct: i64,
    #[serde(default)]
    active_discounts: Vec<ItemDiscount>,
}

#[derive(Deserialize)]
struct ItemDiscount {
    discount_end_date: Option<i64>,
}

impl ItemRating {
    /// Minimum age in years, from the boards the catalog also trusts.
    fn age(&self) -> Option<u8> {
        let rating = self.rating.trim().to_lowercase();
        let from_board = match self.agency {
            Some(PEGI | USK) => rating.parse().ok(),
            Some(ESRB) => crate::steam_store::esrb_age(&rating),
            _ => None,
        };
        from_board.max(Some(self.required_age).filter(|age| *age > 0))
    }
}

impl Item {
    fn into_game(self) -> Option<StoreGame> {
        let app_id = self.appid.filter(|id| *id > 0)?;
        if !self.visible || self.kind != Some(GAME_ITEM_TYPE) || self.name.trim().is_empty() {
            return None;
        }
        let release = self.release.as_ref();
        let release_date = release
            .and_then(|release| {
                release
                    .steam_release_date
                    .filter(|date| *date > 0)
                    .or(release.original_release_date)
            })
            .filter(|date| *date > 0);
        let original_release_date = release
            .and_then(|release| release.original_release_date)
            .filter(|date| *date > 0);
        let summary = self.reviews.and_then(|reviews| reviews.summary_filtered);
        let review_count = summary.as_ref().map_or(0, |summary| summary.review_count);
        let categories = self.categories.map_or_else(Vec::new, |categories| {
            let mut ids = categories.supported_player_categoryids;
            ids.extend(categories.controller_categoryids);
            ids
        });
        let cents = |text: &Option<String>| text.as_deref().and_then(|text| text.parse().ok());
        let discount_ends_at = self.best_purchase_option.as_ref().and_then(|option| {
            option
                .active_discounts
                .iter()
                .find_map(|discount| discount.discount_end_date)
        });
        let price = self.best_purchase_option.as_ref().and_then(|option| {
            let final_cents: i64 = cents(&option.final_price_in_cents)?;
            Some(Price {
                currency: CURRENCY.to_owned(),
                initial_cents: cents(&option.original_price_in_cents)
                    .unwrap_or(final_cents)
                    .max(final_cents),
                final_cents,
                discount_percent: option.discount_pct,
            })
        });
        Some(StoreGame {
            app_id,
            title: self.name.trim().to_owned(),
            tag_ids: self.tagids,
            descriptor_ids: self.content_descriptorids,
            category_ids: categories,
            deck: self
                .platforms
                .and_then(|platforms| platforms.steam_deck_compat_category),
            release_date,
            original_release_date,
            is_coming_soon: self.is_coming_soon
                || release.is_some_and(|release| release.is_coming_soon),
            // An upcoming page often says "free" only because it has no price yet.
            is_free: self.is_free && !self.is_coming_soon,
            price,
            discount_ends_at,
            percent_positive: summary
                .and_then(|summary| summary.percent_positive)
                .filter(|percent| *percent <= 100 && review_count > 0),
            review_count: Some(review_count),
            age_rating: self.game_rating.and_then(|rating| rating.age()),
            has_details: true,
            cover_url: self.assets.and_then(|assets| assets.cover_url()),
        })
    }
}

fn parse_service(body: &str) -> Result<ServiceResponse> {
    let body: ServiceBody =
        serde_json::from_str(body).map_err(|error| MetadataError::Format(error.to_string()))?;
    Ok(body.response)
}

/// One odd item only costs itself.
fn read_item(value: serde_json::Value) -> Option<StoreGame> {
    serde_json::from_value::<Item>(value).ok()?.into_game()
}

pub fn parse_query(body: &str) -> Result<StoreRows> {
    let response = parse_service(body)?;
    let metadata = response
        .metadata
        .ok_or_else(|| MetadataError::Format("no totals in the store query".to_owned()))?;
    Ok(StoreRows {
        total: metadata.total_matching_records,
        rows: response.store_items.into_iter().map(read_item).collect(),
    })
}

/// Games by app id. DLC, demos, soundtracks, software and hidden pages are
/// left out, so an id that was asked for and is missing is not a game.
pub fn parse_items(body: &str) -> Result<HashMap<u64, StoreGame>> {
    Ok(parse_service(body)?
        .store_items
        .into_iter()
        .filter_map(read_item)
        .map(|game| (game.app_id, game))
        .collect())
}

/// A store tag, named in the language it was asked for.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
pub struct PopularTag {
    pub tagid: u32,
    pub name: String,
}

/// `language` is Steam's name for it, such as `english` or `french`.
pub fn popular_tags_url(language: &str) -> String {
    format!("https://store.steampowered.com/tagdata/populartags/{language}")
}

/// Most used first.
pub fn parse_popular_tags(body: &str) -> Result<Vec<PopularTag>> {
    let mut tags: Vec<PopularTag> =
        serde_json::from_str(body).map_err(|error| MetadataError::Format(error.to_string()))?;
    let mut seen = HashSet::new();
    for tag in &mut tags {
        tag.name = tag.name.trim().to_owned();
    }
    tags.retain(|tag| !tag.name.is_empty() && seen.insert(tag.tagid));
    Ok(tags)
}

/// Steam's hundred most played games of the week.
pub async fn fetch_most_played(http: &reqwest::Client) -> Result<String> {
    let response = check_status(http.get(CHART_URL).send().await?)?;
    Ok(response.text().await?)
}

#[derive(Deserialize)]
struct ChartBody {
    response: ChartResponse,
}

#[derive(Deserialize)]
struct ChartResponse {
    #[serde(default)]
    ranks: Vec<ChartRank>,
}

#[derive(Deserialize)]
struct ChartRank {
    appid: u64,
}

pub fn parse_most_played(body: &str) -> Result<Vec<u64>> {
    let body: ChartBody =
        serde_json::from_str(body).map_err(|error| MetadataError::Format(error.to_string()))?;
    Ok(body.response.ranks.iter().map(|rank| rank.appid).collect())
}

#[cfg(test)]
mod tests {
    use super::*;

    const NOW: i64 = 1_798_000_000;

    /// Captured on 2026-12-23 and shortened: a discounted game, a free one,
    /// an upcoming one, and a package.
    fn search_body() -> String {
        let html = r#"
<a href="https://store.steampowered.com/app/1091500/Cyberpunk_2077/?snr=1"
 data-ds-appid="1091500" data-ds-itemkey="App_1091500" data-ds-tagids="[4115,1695,122]" data-ds-descids="[1,2,5]" class="search_result_row ds_collapse_flag ">
 <span class="title">Cyberpunk 2077 &amp; more</span>
 <div class="search_released responsive_secondrow">
                    Dec 9, 2020                </div>
 <span class="search_review_summary positive" data-tooltip-html="Very Positive&lt;br&gt;89% of the 410,108 user reviews for this game are positive."></span>
 <div class="search_price_discount_combined responsive_secondrow" data-price-final="1799">
 <div class="discount_block search_discount_block" data-price-final="1799" data-bundlediscount="0" data-discount="70"><div class="discount_pct" aria-hidden="true" data-tooltip-text="Limited-time discount">-70%</div><div class="discount_prices" aria-hidden="true"><div class="discount_original_price">$59.99</div><div class="discount_final_price">$17.99</div></div></div></div></a>
<a href="https://store.steampowered.com/app/730/CounterStrike_2/" data-ds-appid="730" data-ds-itemkey="App_730" data-ds-tagids="[1663]" class="search_result_row">
 <span class="title">Counter-Strike 2</span><div class="search_released responsive_secondrow">Aug 21, 2012</div>
 <div class="search_price_discount_combined" data-price-final="1499"><div class="discount_block no_discount search_discount_block"><div class="discount_final_price free">Free</div></div></div></a>
<a href="https://store.steampowered.com/app/5/Soon/" data-ds-appid="5" data-ds-itemkey="App_5" class="search_result_row">
 <span class="title">Soon</span><div class="search_released responsive_secondrow">To be announced</div>
 <div class="search_price_discount_combined" data-price-final="0"><div class="search_discount_block discount_block"></div></div></a>
<a href="https://store.steampowered.com/sub/320795/" data-ds-packageid="320795" data-ds-appid="1,2,3" data-ds-itemkey="Sub_320795" class="search_result_row">
 <span class="title">A collection</span></a>"#;
        serde_json::json!({ "success": 1, "results_html": html, "total_count": 68278, "start": 0 })
            .to_string()
    }

    #[test]
    fn reads_search_rows_and_keeps_the_place_of_packages() {
        let page = parse_search_page(&search_body(), NOW).unwrap();
        assert_eq!(page.total, 68_278);
        assert_eq!(page.rows.len(), 4);
        assert_eq!(page.rows[3], None, "a package is not one game");
        let sale = page.rows[0].as_ref().unwrap();
        assert_eq!(sale.title, "Cyberpunk 2077 & more");
        assert_eq!(sale.tag_ids, [4115, 1695, 122]);
        assert_eq!(sale.descriptor_ids, [1, 2, 5]);
        assert!(!sale.is_adult() && !sale.is_coming_soon);
        assert_eq!(sale.release_year(), Some(2020));
        assert_eq!(
            (sale.percent_positive, sale.review_count),
            (Some(89), Some(410_108))
        );
        let price = sale.price.as_ref().unwrap();
        assert_eq!(
            (
                price.final_cents,
                price.initial_cents,
                price.discount_percent
            ),
            (1_799, 5_999, 70)
        );
        let free = page.rows[1].as_ref().unwrap();
        assert!(free.is_free && free.price.is_none());
        assert_eq!(free.cents(), Some(0));
        let soon = page.rows[2].as_ref().unwrap();
        assert!(soon.is_coming_soon && soon.price.is_none() && !soon.is_free);
        assert_eq!(soon.cents(), None);
    }

    #[test]
    fn a_changed_or_refused_search_page_is_an_error() {
        assert!(parse_search_page("<html>", NOW).is_err());
        assert!(parse_search_page(r#"{"success":2}"#, NOW).is_err());
        let changed = r#"{"success":1,"results_html":"<div data-ds-appid=\"1\">","total_count":9}"#;
        assert!(parse_search_page(changed, NOW).is_err());
        let none = r#"{"success":1,"results_html":"<!-- List Items -->","total_count":0}"#;
        assert_eq!(parse_search_page(none, NOW).unwrap(), StoreRows::default());
    }

    #[test]
    fn asks_only_for_what_steam_understands() {
        let filters = SearchFilters {
            text: "a & b".to_owned(),
            tags: vec![1742, 19],
            is_on_sale: true,
            max_price_cents: Some(700),
            has_controller: true,
            ..SearchFilters::default()
        };
        let query = filters.query();
        for part in [
            "term=a+%26+b",
            "tags=1742%2C19",
            "specials=1",
            "maxprice=10",
            "category2=28",
            "category1=998",
        ] {
            assert!(query.contains(part), "{part} in {query}");
        }
        assert_eq!(price_step(0).as_deref(), Some("free"));
        assert_eq!(price_step(500).as_deref(), Some("5"));
        assert_eq!(price_step(6_500), None, "no such step: filtered afterwards");
    }

    #[test]
    fn reads_suggestions() {
        let html = r#"<a class="match match_app  match_category_top" data-ds-appid="1245620" href="x"><div class="match_name ">ELDEN RING</div></a><a class="match match_bundle" data-ds-bundleid="3"><div class="match_name ">A bundle</div></a>"#;
        assert_eq!(
            parse_suggestions(html),
            [(1_245_620, "ELDEN RING".to_owned())]
        );
        assert!(parse_suggestions("").is_empty());
    }

    const ITEMS: &str = r#"{"response":{"metadata":{"total_matching_records":4003,"start":0,"count":4},"store_items":[
        {"appid":1245620,"success":1,"visible":true,"name":"ELDEN RING","type":0,"content_descriptorids":[2,5],"tagids":[29482,122],
         "categories":{"supported_player_categoryids":[2,1,38],"controller_categoryids":[28]},
         "reviews":{"summary_filtered":{"review_count":844791,"percent_positive":93}},
         "release":{"steam_release_date":1645744078},"platforms":{"steam_deck_compat_category":3},
         "game_rating":{"rating":"m","agency":1,"required_age":17},
         "assets":{"asset_url_format":"steam/apps/1245620/${FILENAME}?t=1","library_capsule":"library_600x900.jpg"},
         "best_purchase_option":{"final_price_in_cents":"3899","original_price_in_cents":"5999","discount_pct":35,"active_discounts":[{"discount_end_date":1799085600}]}},
        {"appid":2778580,"success":1,"visible":true,"name":"Shadow of the Erdtree","type":4},
        {"appid":0,"success":15,"visible":false,"name":""},
        {"appid":4814120,"success":1,"visible":true,"name":"ANANTA","type":0,"is_free":true,"is_coming_soon":true,"release":{"steam_release_date":1799978400,"is_coming_soon":true}}]}}"#;

    #[test]
    fn reads_item_details_and_leaves_out_what_is_not_a_game() {
        let games = parse_items(ITEMS).unwrap();
        assert_eq!(games.len(), 2, "no DLC, no hidden page");
        let game = &games[&1_245_620];
        assert_eq!(game.age_rating, Some(17));
        assert_eq!(game.genres(), ["RPG"]);
        assert_eq!(game.play_modes(), ["Multi-player", "Online Co-op"]);
        assert_eq!(game.discount_percent(), 35);
        assert_eq!(game.discount_ends_at, Some(1_799_085_600));
        assert!(game.cover_url.as_deref().unwrap().contains("600x900"));
        let soon = &games[&4_814_120];
        assert!(
            soon.is_coming_soon && !soon.is_free,
            "no price yet, not free"
        );

        let page = parse_query(ITEMS).unwrap();
        assert_eq!((page.total, page.rows.len()), (4_003, 4));
        assert!(page.rows[1].is_none());
        assert!(parse_query(r#"{"response":{}}"#).is_err());
    }

    #[test]
    fn trusts_the_same_rating_boards_as_the_catalog() {
        let rating = |agency, text: &str, required_age| ItemRating {
            rating: text.to_owned(),
            agency,
            required_age,
        };
        assert_eq!(rating(Some(PEGI), "16", 0).age(), Some(16));
        assert_eq!(rating(Some(USK), "18", 0).age(), Some(18));
        assert_eq!(rating(Some(ESRB), "t", 0).age(), Some(13));
        assert_eq!(rating(Some(ESRB), "e", 18).age(), Some(18));
        assert_eq!(rating(Some(17), "12", 0).age(), None, "Steam's own guess");
        assert_eq!(rating(None, "", 0).age(), None);
    }

    #[test]
    fn builds_a_store_query() {
        let filters = QueryFilters {
            tags: vec![1742, 19],
            categories: vec![vec![24, 37, 39]],
            min_positive: Some(95),
            released_after: Some(100),
            ..QueryFilters::new(QuerySort::Reviews)
        };
        let request: serde_json::Value = serde_json::from_str(&filters.request(50, 25)).unwrap();
        let query = &request["query"];
        assert_eq!(query["sort"], 21);
        assert_eq!(query["start"], 50);
        assert_eq!(query["filters"]["tagids_must_match"][1]["tagids"][0], 19);
        assert_eq!(
            query["filters"]["categoryids_must_match"][0]["categoryids"][2],
            39
        );
        assert_eq!(query["filters"]["review_score_filter"]["min_score"], 7);
        let dates = &query["filters"]["release_date_filter"];
        assert_eq!(dates["end_date"], i32::MAX);
    }

    #[test]
    fn reads_tags_and_the_most_played() {
        let tags = r#"[{"tagid":492,"name":"Indie"},{"tagid":5030,"name":"Dystopian "},{"tagid":492,"name":"Again"}]"#;
        let tags = parse_popular_tags(tags).unwrap();
        assert_eq!(tags.len(), 2);
        assert_eq!(tags[1].name, "Dystopian");
        let chart = r#"{"response":{"rollup_date":1,"ranks":[{"rank":1,"appid":730,"peak_in_game":9},{"rank":2,"appid":570}]}}"#;
        assert_eq!(parse_most_played(chart).unwrap(), [730, 570]);
    }

    #[test]
    fn an_app_filed_as_a_game_is_software() {
        let vr = StoreGame {
            tag_ids: vec![21_978, 8_013, 599, 87],
            ..StoreGame::default()
        };
        assert!(vr.is_software());
        let joke = StoreGame {
            tag_ids: vec![19, 21, 122, 9, 599, 87],
            ..StoreGame::default()
        };
        assert!(!joke.is_software());
    }
}
