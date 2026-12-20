//! Discover rows, the wishlist, the taste profile and the release calendar,
//! for the active profile (sections 8.3, 8.4, 8.10 and 8.11).

use std::collections::{BTreeMap, HashMap, HashSet};

use patina_core::platform::Platform;
use patina_recommend::{
    Adjustment, Completion, Feature, FeatureKind, GameFeatures, Match, PlayRecord, TasteEntry,
    TasteProfile, most_similar,
};
use serde::{Deserialize, Serialize};
use sqlx::SqlitePool;
use ts_rs::TS;

use crate::content::ContentFilter;
use crate::db::now_seconds;
use crate::error::{CommandError, CommandResult, ErrorCode};
use crate::library;

const SECONDS_PER_DAY: i64 = 86_400;
const ROW_LENGTH: usize = 20;
/// Rows with fewer items than this are left out: a row of two looks broken.
const MIN_ROW_LENGTH: usize = 3;
const BECAUSE_YOU_PLAYED_ROWS: usize = 2;
/// "Something different": well-rated games that fit the usual taste poorly.
const DIFFERENT_BELOW_PERCENT: u8 = 45;
const DIFFERENT_MIN_SCORE: i64 = 80;
const DIFFERENT_MIN_REVIEWS: i64 = 5_000;
/// Released games stay on the calendar for a month.
const CALENDAR_PAST_SECONDS: i64 = 30 * SECONDS_PER_DAY;
const SEED_CANDIDATES: i64 = 24;

#[derive(Debug, Clone, Serialize, TS)]
#[ts(export)]
pub struct Price {
    pub currency: String,
    #[ts(type = "number")]
    pub final_cents: i64,
    #[ts(type = "number")]
    pub original_cents: i64,
    #[ts(type = "number")]
    pub discount_percent: i64,
}

/// A game in a Discover row: a store game, an owned game, or both.
#[derive(Debug, Clone, Serialize, TS)]
#[ts(export)]
pub struct DiscoverItem {
    /// `steam:620`, `epic:<id>` or `game:<id>`.
    pub key: String,
    pub catalog_id: Option<String>,
    /// Set when the game is in the library.
    pub game_id: Option<String>,
    pub title: String,
    pub cover_path: Option<String>,
    pub header_path: Option<String>,
    pub platforms: Vec<Platform>,
    pub genres: Vec<String>,
    pub release_year: Option<i32>,
    #[ts(type = "number | null")]
    pub release_date: Option<i64>,
    pub is_coming_soon: bool,
    pub price: Option<Price>,
    pub is_free: bool,
    /// End of a giveaway, Unix seconds.
    #[ts(type = "number | null")]
    pub free_until: Option<i64>,
    pub store_url: Option<String>,
    pub is_wishlisted: bool,
    #[serde(rename = "match")]
    #[ts(rename = "match")]
    pub fit: Option<Match>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, TS)]
#[serde(rename_all = "snake_case")]
#[ts(export)]
pub enum RowKind {
    Recommended,
    FreeNow,
    BecauseYouPlayed,
    NewReleases,
    TopSellers,
    Upcoming,
    TopInGenre,
    OnSale,
    SomethingDifferent,
    TryNext,
}

#[derive(Debug, Clone, Serialize, TS)]
#[ts(export)]
pub struct DiscoverRow {
    pub kind: RowKind,
    /// The played game, for "Because you played"; the genre, for "Top in".
    pub subject: Option<String>,
    pub items: Vec<DiscoverItem>,
}

#[derive(Debug, Clone, Serialize, TS)]
#[ts(export)]
pub struct DiscoverFeed {
    pub rows: Vec<DiscoverRow>,
    /// False until the user plays something or picks favourites.
    pub has_taste: bool,
    /// False until the first store refresh has finished.
    pub has_catalog: bool,
}

#[derive(Debug, Clone, Serialize, TS)]
#[ts(export)]
pub struct CatalogGameDetail {
    pub item: DiscoverItem,
    pub hero_path: Option<String>,
    pub description: Option<String>,
    pub developer: Option<String>,
    pub tags: Vec<String>,
    pub score: Option<i32>,
    pub review_count: Option<i32>,
    pub age_rating: Option<i32>,
}

/// One store game as stored.
struct CatalogRow {
    id: String,
    title: String,
    platforms: Vec<Platform>,
    genres: Vec<String>,
    tags: Vec<String>,
    description: Option<String>,
    developer: Option<String>,
    release_year: Option<i32>,
    release_date: Option<i64>,
    is_coming_soon: bool,
    age_rating: Option<i64>,
    score: Option<i64>,
    review_count: Option<i64>,
    store_url: String,
    price: Option<Price>,
    is_free: bool,
    lists: Vec<String>,
    steam_app_id: Option<String>,
    cover_path: Option<String>,
    hero_path: Option<String>,
    header_path: Option<String>,
}

impl CatalogRow {
    fn features(&self) -> GameFeatures {
        GameFeatures {
            genres: self.genres.clone(),
            tags: self.tags.clone(),
            platforms: self.platforms.clone(),
            release_year: self.release_year,
        }
    }

    fn is_in(&self, list: &str) -> bool {
        self.lists.iter().any(|name| name == list)
    }
}

/// One owned game, with what the model needs.
struct OwnedGame {
    id: String,
    title: String,
    cover_path: Option<String>,
    header_path: Option<String>,
    platform: Platform,
    record: PlayRecord,
    steam_app_id: Option<String>,
}

fn json_list(text: &str) -> Vec<String> {
    serde_json::from_str(text).unwrap_or_default()
}

async fn load_catalog(pool: &SqlitePool, filter: &ContentFilter) -> CommandResult<Vec<CatalogRow>> {
    let rows = sqlx::query!(
        r#"SELECT id AS "id!", title, platforms, genres, tags, description, developer,
                  release_year AS "release_year: i32", release_date, is_coming_soon AS "is_coming_soon: bool",
                  is_adult AS "is_adult: bool", age_rating, score, review_count, store_url, currency,
                  price_cents, original_price_cents, discount_percent, is_free AS "is_free: bool",
                  lists, steam_app_id, cover_path, hero_path, header_path
           FROM catalog_games"#
    )
    .fetch_all(pool)
    .await?;
    Ok(rows
        .into_iter()
        .filter(|row| filter.allows_store_game(row.is_adult, row.age_rating))
        .map(|row| CatalogRow {
            price: match (row.currency, row.price_cents) {
                (Some(currency), Some(final_cents)) => Some(Price {
                    currency,
                    final_cents,
                    original_cents: row.original_price_cents.unwrap_or(final_cents),
                    discount_percent: row.discount_percent.unwrap_or(0),
                }),
                _ => None,
            },
            platforms: json_list(&row.platforms)
                .iter()
                .filter_map(|folder| Platform::from_folder(folder))
                .collect(),
            genres: json_list(&row.genres),
            tags: json_list(&row.tags),
            lists: json_list(&row.lists),
            id: row.id,
            title: row.title,
            description: row.description,
            developer: row.developer,
            release_year: row.release_year,
            release_date: row.release_date,
            is_coming_soon: row.is_coming_soon,
            age_rating: row.age_rating,
            score: row.score,
            review_count: row.review_count,
            store_url: row.store_url,
            is_free: row.is_free,
            steam_app_id: row.steam_app_id,
            cover_path: row.cover_path,
            hero_path: row.hero_path,
            header_path: row.header_path,
        })
        .collect())
}

fn parse_completion(status: &str) -> Option<Completion> {
    match status {
        "backlog" => Some(Completion::Backlog),
        "playing" => Some(Completion::Playing),
        "beaten" => Some(Completion::Beaten),
        "abandoned" => Some(Completion::Abandoned),
        _ => None,
    }
}

pub fn completion_name(completion: Completion) -> &'static str {
    match completion {
        Completion::Backlog => "backlog",
        Completion::Playing => "playing",
        Completion::Beaten => "beaten",
        Completion::Abandoned => "abandoned",
    }
}

async fn load_owned(pool: &SqlitePool, profile_id: &str) -> CommandResult<Vec<OwnedGame>> {
    let summaries = library::list_summaries(pool, profile_id).await?;
    let extra = sqlx::query!(
        r#"SELECT g.id AS "id!", g.tags,
                  (SELECT s.external_id FROM game_sources s WHERE s.game_id = g.id AND s.store = 'steam' LIMIT 1) AS steam_app_id,
                  (SELECT c.status FROM completion c WHERE c.game_id = g.id AND c.profile_id = ?1) AS status,
                  EXISTS (SELECT 1 FROM taste_seeds t WHERE t.game_id = g.id AND t.profile_id = ?1) AS "is_seed!: bool"
           FROM games g"#,
        profile_id
    )
    .fetch_all(pool)
    .await?;
    let mut extra: HashMap<String, _> =
        extra.into_iter().map(|row| (row.id.clone(), row)).collect();
    let now = now_seconds();
    Ok(summaries
        .into_iter()
        .filter_map(|summary| {
            let row = extra.remove(&summary.id)?;
            let days_since_played = summary
                .last_played
                .map(|at| u32::try_from((now - at).max(0) / SECONDS_PER_DAY).unwrap_or(u32::MAX));
            Some(OwnedGame {
                record: PlayRecord {
                    features: GameFeatures {
                        genres: summary.genres.clone(),
                        tags: json_list(&row.tags),
                        platforms: vec![summary.platform],
                        release_year: summary.release_year,
                    },
                    minutes: u32::try_from(summary.playtime_minutes).unwrap_or(0),
                    days_since_played,
                    is_seed: row.is_seed,
                    completion: row.status.as_deref().and_then(parse_completion),
                },
                id: summary.id,
                title: summary.title,
                cover_path: summary.cover_path,
                header_path: summary.header_path,
                platform: summary.platform,
                steam_app_id: row.steam_app_id,
            })
        })
        .collect())
}

async fn load_adjustments(pool: &SqlitePool, profile_id: &str) -> CommandResult<Vec<Adjustment>> {
    let rows = sqlx::query!(
        "SELECT kind, value, weight FROM taste_adjustments WHERE profile_id = ?",
        profile_id
    )
    .fetch_all(pool)
    .await?;
    Ok(rows
        .into_iter()
        .filter_map(|row| {
            let kind = parse_kind(&row.kind)?;
            Some(Adjustment {
                feature: Feature::new(kind, &row.value),
                weight: row.weight,
            })
        })
        .collect())
}

fn parse_kind(kind: &str) -> Option<FeatureKind> {
    match kind {
        "genre" => Some(FeatureKind::Genre),
        "tag" => Some(FeatureKind::Tag),
        "platform" => Some(FeatureKind::Platform),
        "era" => Some(FeatureKind::Era),
        _ => None,
    }
}

fn kind_name(kind: FeatureKind) -> &'static str {
    match kind {
        FeatureKind::Genre => "genre",
        FeatureKind::Tag => "tag",
        FeatureKind::Platform => "platform",
        FeatureKind::Era => "era",
    }
}

/// Everything the feed needs, loaded once.
struct Context {
    owned: Vec<OwnedGame>,
    catalog: Vec<CatalogRow>,
    taste: TasteProfile,
    wishlist: HashSet<String>,
    owned_steam: HashMap<String, String>,
}

async fn load_context(pool: &SqlitePool, profile_id: &str) -> CommandResult<Context> {
    let filter = ContentFilter::for_profile(pool, profile_id).await?;
    let owned = load_owned(pool, profile_id).await?;
    let catalog = load_catalog(pool, &filter).await?;
    let catalog_seeds: HashSet<String> = sqlx::query_scalar!(
        r#"SELECT catalog_id AS "catalog_id!" FROM taste_seeds WHERE profile_id = ? AND catalog_id IS NOT NULL"#,
        profile_id
    )
    .fetch_all(pool)
    .await?
    .into_iter()
    .collect();
    let mut records: Vec<PlayRecord> = owned.iter().map(|game| game.record.clone()).collect();
    records.extend(
        catalog
            .iter()
            .filter(|row| catalog_seeds.contains(&row.id))
            .map(|row| PlayRecord {
                features: row.features(),
                minutes: 0,
                days_since_played: None,
                is_seed: true,
                completion: None,
            }),
    );
    let taste = TasteProfile::build(&records, &load_adjustments(pool, profile_id).await?);
    // Muting a genre or tag hides its games from every row, not only ranked ones.
    let catalog: Vec<CatalogRow> = catalog
        .into_iter()
        .filter(|row| !taste.is_muted(&row.features()))
        .collect();
    let wishlist = sqlx::query_scalar!(
        "SELECT catalog_id FROM wishlist WHERE profile_id = ?",
        profile_id
    )
    .fetch_all(pool)
    .await?
    .into_iter()
    .collect();
    let owned_steam = owned
        .iter()
        .filter_map(|game| Some((game.steam_app_id.clone()?, game.id.clone())))
        .collect();
    Ok(Context {
        owned,
        catalog,
        taste,
        wishlist,
        owned_steam,
    })
}

impl Context {
    fn owned_id(&self, row: &CatalogRow) -> Option<String> {
        self.owned_steam.get(row.steam_app_id.as_ref()?).cloned()
    }

    fn item(&self, row: &CatalogRow) -> DiscoverItem {
        DiscoverItem {
            key: row.id.clone(),
            catalog_id: Some(row.id.clone()),
            game_id: self.owned_id(row),
            title: row.title.clone(),
            cover_path: row.cover_path.clone(),
            header_path: row.header_path.clone(),
            platforms: row.platforms.clone(),
            genres: row.genres.clone(),
            release_year: row.release_year,
            release_date: row.release_date,
            is_coming_soon: row.is_coming_soon,
            price: row.price.clone(),
            is_free: row.is_free,
            free_until: None,
            store_url: Some(row.store_url.clone()),
            is_wishlisted: self.wishlist.contains(&row.id),
            fit: self.taste.score(&row.features()),
        }
    }

    fn owned_item(&self, game: &OwnedGame) -> DiscoverItem {
        DiscoverItem {
            key: format!("game:{}", game.id),
            catalog_id: None,
            game_id: Some(game.id.clone()),
            title: game.title.clone(),
            cover_path: game.cover_path.clone(),
            header_path: game.header_path.clone(),
            platforms: vec![game.platform],
            genres: game.record.features.genres.clone(),
            release_year: game.record.features.release_year,
            release_date: None,
            is_coming_soon: false,
            price: None,
            is_free: false,
            free_until: None,
            store_url: None,
            is_wishlisted: false,
            fit: self.taste.score(&game.record.features),
        }
    }

    /// Store games not in the library and not muted, best match first.
    fn unowned_by_match(&self) -> Vec<DiscoverItem> {
        let mut items: Vec<DiscoverItem> = self
            .catalog
            .iter()
            .filter(|row| self.owned_id(row).is_none() && !row.is_coming_soon)
            .map(|row| self.item(row))
            .filter(|item| item.fit.is_some())
            .collect();
        items.sort_by_key(|item| std::cmp::Reverse(item.fit.as_ref().map_or(0, |fit| fit.percent)));
        items
    }

    fn list_row(&self, list: &str) -> Vec<DiscoverItem> {
        self.catalog
            .iter()
            .filter(|row| row.is_in(list))
            .filter(|row| self.taste.is_empty() || self.taste.score(&row.features()).is_some())
            .map(|row| self.item(row))
            .take(ROW_LENGTH)
            .collect()
    }
}

fn row(kind: RowKind, subject: Option<String>, items: Vec<DiscoverItem>) -> Option<DiscoverRow> {
    (items.len() >= MIN_ROW_LENGTH).then_some(DiscoverRow {
        kind,
        subject,
        items,
    })
}

pub async fn feed(pool: &SqlitePool, profile_id: &str) -> CommandResult<DiscoverFeed> {
    let context = load_context(pool, profile_id).await?;
    let free_now = free_now(pool, &context).await?;
    let mut rows: Vec<Option<DiscoverRow>> = Vec::new();

    if !context.taste.is_empty() {
        let recommended: Vec<DiscoverItem> = context
            .unowned_by_match()
            .into_iter()
            .take(ROW_LENGTH)
            .collect();
        rows.push(row(RowKind::Recommended, None, recommended));
    }
    rows.push(row(RowKind::FreeNow, None, free_now));
    rows.extend(because_you_played(&context));
    rows.push(row(
        RowKind::NewReleases,
        None,
        context.list_row("new_releases"),
    ));
    rows.push(row(
        RowKind::TopSellers,
        None,
        context.list_row("top_sellers"),
    ));
    rows.push(row(RowKind::Upcoming, None, upcoming(&context)));
    rows.push(top_in_genre(&context));
    rows.push(row(RowKind::OnSale, None, on_sale(&context)));
    if !context.taste.is_empty() {
        rows.push(row(
            RowKind::SomethingDifferent,
            None,
            something_different(&context),
        ));
        rows.push(row(RowKind::TryNext, None, try_next(&context)));
    }

    Ok(DiscoverFeed {
        rows: rows.into_iter().flatten().collect(),
        has_taste: !context.taste.is_empty(),
        has_catalog: !context.catalog.is_empty(),
    })
}

/// Giveaways live now, and Steam games discounted to nothing.
async fn free_now(pool: &SqlitePool, context: &Context) -> CommandResult<Vec<DiscoverItem>> {
    let now = now_seconds();
    let giveaways = sqlx::query!(
        "SELECT id, title, store_url, cover_path, ends_at FROM free_games WHERE starts_at <= ? AND ends_at > ? ORDER BY ends_at",
        now,
        now
    )
    .fetch_all(pool)
    .await?;
    let mut items: Vec<DiscoverItem> = giveaways
        .into_iter()
        .map(|game| DiscoverItem {
            key: game.id,
            catalog_id: None,
            game_id: None,
            title: game.title,
            cover_path: game.cover_path,
            header_path: None,
            platforms: vec![Platform::Pc],
            genres: Vec::new(),
            release_year: None,
            release_date: None,
            is_coming_soon: false,
            price: None,
            is_free: true,
            free_until: Some(game.ends_at),
            store_url: Some(game.store_url),
            is_wishlisted: false,
            fit: None,
        })
        .collect();
    items.extend(
        context
            .catalog
            .iter()
            .filter(|row| {
                row.price
                    .as_ref()
                    .is_some_and(|price| price.final_cents == 0 && price.original_cents > 0)
            })
            .map(|row| context.item(row)),
    );
    Ok(items)
}

fn because_you_played(context: &Context) -> Vec<Option<DiscoverRow>> {
    let played: Vec<(usize, PlayRecord)> = context
        .owned
        .iter()
        .enumerate()
        .map(|(index, game)| (index, game.record.clone()))
        .collect();
    let mut groups: BTreeMap<usize, Vec<DiscoverItem>> = BTreeMap::new();
    for item in context.unowned_by_match() {
        let Some(row) = context
            .catalog
            .iter()
            .find(|row| Some(&row.id) == item.catalog_id.as_ref())
        else {
            continue;
        };
        if let Some(index) = most_similar(&row.features(), &played) {
            groups.entry(*index).or_default().push(item);
        }
    }
    // The games that explain the most recommendations make the best rows.
    let mut ranked: Vec<(usize, Vec<DiscoverItem>)> = groups.into_iter().collect();
    ranked.sort_by_key(|(_, items)| std::cmp::Reverse(items.len()));
    ranked
        .into_iter()
        .take(BECAUSE_YOU_PLAYED_ROWS)
        .map(|(index, items)| {
            let title = context.owned.get(index).map(|game| game.title.clone());
            row(
                RowKind::BecauseYouPlayed,
                title,
                items.into_iter().take(ROW_LENGTH).collect(),
            )
        })
        .collect()
}

fn upcoming(context: &Context) -> Vec<DiscoverItem> {
    let mut rows: Vec<&CatalogRow> = context
        .catalog
        .iter()
        .filter(|row| row.is_coming_soon)
        .collect();
    // Dated releases first, soonest first; vague dates after.
    rows.sort_by_key(|row| row.release_date.unwrap_or(i64::MAX));
    rows.into_iter()
        .take(ROW_LENGTH)
        .map(|row| context.item(row))
        .collect()
}

fn top_in_genre(context: &Context) -> Option<DiscoverRow> {
    let genre = context
        .taste
        .entries()
        .into_iter()
        .find(|entry| entry.feature.kind == FeatureKind::Genre && entry.weight > 0.0)?
        .feature
        .value;
    let mut rows: Vec<&CatalogRow> = context
        .catalog
        .iter()
        .filter(|row| !row.is_coming_soon)
        .filter(|row| row.genres.iter().any(|name| name.to_lowercase() == genre))
        .collect();
    rows.sort_by_key(|row| {
        std::cmp::Reverse((row.score.unwrap_or(0), row.review_count.unwrap_or(0)))
    });
    let display = rows
        .first()
        .and_then(|row| {
            row.genres
                .iter()
                .find(|name| name.to_lowercase() == genre)
                .cloned()
        })
        .unwrap_or(genre);
    let items = rows
        .into_iter()
        .take(ROW_LENGTH)
        .map(|row| context.item(row))
        .collect();
    row(RowKind::TopInGenre, Some(display), items)
}

fn on_sale(context: &Context) -> Vec<DiscoverItem> {
    let mut items: Vec<DiscoverItem> = context
        .catalog
        .iter()
        .filter(|row| {
            row.price
                .as_ref()
                .is_some_and(|price| price.discount_percent > 0 && price.final_cents > 0)
        })
        .map(|row| context.item(row))
        .collect();
    items.sort_by_key(|item| {
        std::cmp::Reverse((
            item.fit.as_ref().map_or(0, |fit| fit.percent),
            item.price
                .as_ref()
                .map_or(0, |price| price.discount_percent),
        ))
    });
    items.into_iter().take(ROW_LENGTH).collect()
}

fn something_different(context: &Context) -> Vec<DiscoverItem> {
    let mut rows: Vec<&CatalogRow> = context
        .catalog
        .iter()
        .filter(|row| context.owned_id(row).is_none() && !row.is_coming_soon)
        .filter(|row| {
            row.score.unwrap_or(0) >= DIFFERENT_MIN_SCORE
                || row.review_count.unwrap_or(0) >= DIFFERENT_MIN_REVIEWS
        })
        .filter(|row| {
            context
                .taste
                .score(&row.features())
                .is_some_and(|fit| fit.percent < DIFFERENT_BELOW_PERCENT)
        })
        .collect();
    rows.sort_by_key(|row| {
        std::cmp::Reverse((row.score.unwrap_or(0), row.review_count.unwrap_or(0)))
    });
    rows.into_iter()
        .take(ROW_LENGTH)
        .map(|row| context.item(row))
        .collect()
}

/// Owned games barely touched, best match first: the backlog, ranked.
fn try_next(context: &Context) -> Vec<DiscoverItem> {
    let mut items: Vec<DiscoverItem> = context
        .owned
        .iter()
        .filter(|game| game.record.minutes < 60)
        .filter(|game| {
            !matches!(
                game.record.completion,
                Some(Completion::Beaten | Completion::Abandoned)
            )
        })
        .map(|game| context.owned_item(game))
        .filter(|item| item.fit.is_some())
        .collect();
    items.sort_by_key(|item| std::cmp::Reverse(item.fit.as_ref().map_or(0, |fit| fit.percent)));
    items.into_iter().take(ROW_LENGTH).collect()
}

pub async fn catalog_game(
    pool: &SqlitePool,
    profile_id: &str,
    catalog_id: &str,
) -> CommandResult<CatalogGameDetail> {
    let context = load_context(pool, profile_id).await?;
    let row = context
        .catalog
        .iter()
        .find(|row| row.id == catalog_id)
        .ok_or_else(|| CommandError::not_found("store game"))?;
    let to_i32 = |value: Option<i64>| value.and_then(|value| i32::try_from(value).ok());
    Ok(CatalogGameDetail {
        item: context.item(row),
        hero_path: row.hero_path.clone(),
        description: row.description.clone(),
        developer: row.developer.clone(),
        tags: row.tags.clone(),
        score: to_i32(row.score),
        review_count: to_i32(row.review_count),
        age_rating: to_i32(row.age_rating),
    })
}

pub async fn set_wishlisted(
    pool: &SqlitePool,
    profile_id: &str,
    catalog_id: &str,
    is_wishlisted: bool,
) -> CommandResult<()> {
    if is_wishlisted {
        let now = now_seconds();
        sqlx::query!(
            "INSERT INTO wishlist (profile_id, catalog_id, added_at) VALUES (?, ?, ?) ON CONFLICT DO NOTHING",
            profile_id,
            catalog_id,
            now
        )
        .execute(pool)
        .await?;
    } else {
        sqlx::query!(
            "DELETE FROM wishlist WHERE profile_id = ? AND catalog_id = ?",
            profile_id,
            catalog_id
        )
        .execute(pool)
        .await?;
    }
    Ok(())
}

pub async fn wishlist(pool: &SqlitePool, profile_id: &str) -> CommandResult<Vec<DiscoverItem>> {
    let context = load_context(pool, profile_id).await?;
    let mut items: Vec<DiscoverItem> = context
        .catalog
        .iter()
        .filter(|row| context.wishlist.contains(&row.id))
        .map(|row| context.item(row))
        .collect();
    items.sort_by_key(|item| item.title.to_lowercase());
    Ok(items)
}

#[derive(Debug, Clone, Copy, Serialize, TS)]
#[serde(rename_all = "snake_case")]
#[ts(export)]
pub enum CalendarKind {
    Release,
    FreeUntil,
}

#[derive(Debug, Clone, Serialize, TS)]
#[ts(export)]
pub struct CalendarEntry {
    #[ts(type = "number")]
    pub date: i64,
    pub kind: CalendarKind,
    pub item: DiscoverItem,
}

/// Release dates of wishlisted and upcoming games, and when giveaways end.
pub async fn calendar(pool: &SqlitePool, profile_id: &str) -> CommandResult<Vec<CalendarEntry>> {
    let context = load_context(pool, profile_id).await?;
    let since = now_seconds() - CALENDAR_PAST_SECONDS;
    let mut entries: Vec<CalendarEntry> = context
        .catalog
        .iter()
        .filter(|row| row.is_coming_soon || context.wishlist.contains(&row.id))
        .filter_map(|row| {
            let date = row.release_date.filter(|date| *date >= since)?;
            Some(CalendarEntry {
                date,
                kind: CalendarKind::Release,
                item: context.item(row),
            })
        })
        .collect();
    entries.extend(
        free_now(pool, &context)
            .await?
            .into_iter()
            .filter_map(|item| {
                Some(CalendarEntry {
                    date: item.free_until?,
                    kind: CalendarKind::FreeUntil,
                    item,
                })
            }),
    );
    entries.sort_by_key(|entry| entry.date);
    Ok(entries)
}

#[derive(Debug, Clone, Serialize, TS)]
#[ts(export)]
pub struct TasteView {
    pub entries: Vec<TasteEntry>,
    pub favourites: Vec<DiscoverItem>,
}

pub async fn taste(pool: &SqlitePool, profile_id: &str) -> CommandResult<TasteView> {
    let context = load_context(pool, profile_id).await?;
    let catalog_seeds: HashSet<String> = sqlx::query_scalar!(
        r#"SELECT catalog_id AS "catalog_id!" FROM taste_seeds WHERE profile_id = ? AND catalog_id IS NOT NULL"#,
        profile_id
    )
    .fetch_all(pool)
    .await?
    .into_iter()
    .collect();
    let mut favourites: Vec<DiscoverItem> = context
        .owned
        .iter()
        .filter(|game| game.record.is_seed)
        .map(|game| context.owned_item(game))
        .collect();
    favourites.extend(
        context
            .catalog
            .iter()
            .filter(|row| catalog_seeds.contains(&row.id))
            .map(|row| context.item(row)),
    );
    Ok(TasteView {
        entries: context.taste.entries(),
        favourites,
    })
}

/// `None` removes the user's weight and goes back to the learned one.
pub async fn set_adjustment(
    pool: &SqlitePool,
    profile_id: &str,
    feature: &Feature,
    weight: Option<f64>,
) -> CommandResult<()> {
    let kind = kind_name(feature.kind);
    let value = feature.value.trim().to_lowercase();
    if value.is_empty() {
        return Err(CommandError::new(ErrorCode::InvalidInput, "empty feature"));
    }
    match weight {
        Some(weight) => {
            if !(-1.0..=1.0).contains(&weight) {
                return Err(CommandError::new(
                    ErrorCode::InvalidInput,
                    "weights go from -1 to 1",
                ));
            }
            sqlx::query!(
                "INSERT INTO taste_adjustments (profile_id, kind, value, weight) VALUES (?, ?, ?, ?)
                 ON CONFLICT (profile_id, kind, value) DO UPDATE SET weight = excluded.weight",
                profile_id,
                kind,
                value,
                weight
            )
            .execute(pool)
            .await?;
        }
        None => {
            sqlx::query!(
                "DELETE FROM taste_adjustments WHERE profile_id = ? AND kind = ? AND value = ?",
                profile_id,
                kind,
                value
            )
            .execute(pool)
            .await?;
        }
    }
    Ok(())
}

/// A favourite is `game:<id>` for an owned game or a catalog id.
#[derive(Debug, Clone, Deserialize, TS)]
#[ts(export)]
pub struct FavouriteChange {
    pub key: String,
    pub is_favourite: bool,
}

pub async fn set_favourite(
    pool: &SqlitePool,
    profile_id: &str,
    change: &FavouriteChange,
) -> CommandResult<()> {
    let (game_id, catalog_id) = match change.key.strip_prefix("game:") {
        Some(game_id) => (Some(game_id.to_owned()), None),
        None => (None, Some(change.key.clone())),
    };
    if change.is_favourite {
        let now = now_seconds();
        sqlx::query!(
            "INSERT INTO taste_seeds (profile_id, game_id, catalog_id, added_at) VALUES (?, ?, ?, ?) ON CONFLICT DO NOTHING",
            profile_id,
            game_id,
            catalog_id,
            now
        )
        .execute(pool)
        .await
        .map_err(|error| match &error {
            sqlx::Error::Database(database) if database.is_foreign_key_violation() => {
                CommandError::not_found("game")
            }
            _ => CommandError::from(error),
        })?;
    } else {
        sqlx::query!(
            "DELETE FROM taste_seeds WHERE profile_id = ? AND (game_id = ? OR catalog_id = ?)",
            profile_id,
            game_id,
            catalog_id
        )
        .execute(pool)
        .await?;
    }
    Ok(())
}

/// Games to pick favourites from: the most played owned games, then the
/// store's top sellers.
pub async fn favourite_candidates(
    pool: &SqlitePool,
    profile_id: &str,
) -> CommandResult<Vec<DiscoverItem>> {
    let context = load_context(pool, profile_id).await?;
    let limit = usize::try_from(SEED_CANDIDATES).unwrap_or(ROW_LENGTH);
    let mut owned: Vec<&OwnedGame> = context.owned.iter().collect();
    owned.sort_by_key(|game| std::cmp::Reverse(game.record.minutes));
    let mut items: Vec<DiscoverItem> = owned
        .into_iter()
        .take(limit)
        .map(|game| context.owned_item(game))
        .collect();
    items.extend(
        context
            .catalog
            .iter()
            .filter(|row| row.is_in("top_sellers") && context.owned_id(row).is_none())
            .take(limit)
            .map(|row| context.item(row)),
    );
    Ok(items)
}

pub async fn set_completion(
    pool: &SqlitePool,
    profile_id: &str,
    game_id: &str,
    completion: Option<Completion>,
) -> CommandResult<()> {
    match completion {
        Some(completion) => {
            let status = completion_name(completion);
            let now = now_seconds();
            sqlx::query!(
                "INSERT INTO completion (profile_id, game_id, status, updated_at) VALUES (?, ?, ?, ?)
                 ON CONFLICT (profile_id, game_id) DO UPDATE SET status = excluded.status, updated_at = excluded.updated_at",
                profile_id,
                game_id,
                status,
                now
            )
            .execute(pool)
            .await?;
        }
        None => {
            sqlx::query!(
                "DELETE FROM completion WHERE profile_id = ? AND game_id = ?",
                profile_id,
                game_id
            )
            .execute(pool)
            .await?;
        }
    }
    Ok(())
}

pub async fn completion_of(
    pool: &SqlitePool,
    profile_id: &str,
    game_id: &str,
) -> CommandResult<Option<Completion>> {
    Ok(sqlx::query_scalar!(
        "SELECT status FROM completion WHERE profile_id = ? AND game_id = ?",
        profile_id,
        game_id
    )
    .fetch_optional(pool)
    .await?
    .as_deref()
    .and_then(parse_completion))
}

#[cfg(test)]
mod tests {
    use std::path::PathBuf;

    use patina_core::game::Store;
    use patina_importers::{Artwork, ImportedGame, LaunchTarget};

    use super::*;
    use crate::db::{ensure_active_profile, test_pool};
    use crate::library::merge_scan;

    async fn add_catalog(
        pool: &SqlitePool,
        app_id: &str,
        genres: &str,
        is_adult: bool,
        is_coming_soon: bool,
    ) {
        let id = format!("steam:{app_id}");
        sqlx::query(
            "INSERT INTO catalog_games (id, title, platforms, genres, store_url, is_adult, is_coming_soon,
                 age_rating, lists, steam_app_id, seen_at)
             VALUES (?, ?, '[\"pc\"]', ?, 'https://example.invalid', ?, ?, 12, '[\"top_sellers\"]', ?, 1)",
        )
        .bind(&id)
        .bind(format!("Game {app_id}"))
        .bind(genres)
        .bind(is_adult)
        .bind(is_coming_soon)
        .bind(app_id)
        .execute(pool)
        .await
        .expect("catalog game");
    }

    /// One owned Steam game, app 620, played for ten hours, tagged Action.
    async fn library_with_played_action_game(pool: &SqlitePool) -> String {
        let game = ImportedGame {
            store: Store::Steam,
            external_id: "620".to_owned(),
            title: "Portal 2".to_owned(),
            platform: Platform::Pc,
            is_installed: true,
            install_path: Some(PathBuf::from("/games/620")),
            size_bytes: None,
            playtime_minutes: 600,
            last_played: Some(now_seconds() - SECONDS_PER_DAY),
            launch: Some(LaunchTarget::Uri("steam://rungameid/620".to_owned())),
            artwork: Artwork::default(),
            metadata: Default::default(),
            version: None,
            file_format: None,
            serial: None,
        };
        merge_scan(pool, Store::Steam, None, &[game])
            .await
            .expect("scan");
        sqlx::query("UPDATE games SET genres = '[\"Action\"]'")
            .execute(pool)
            .await
            .expect("genres");
        ensure_active_profile(pool).await.expect("profile")
    }

    fn keys(row: &DiscoverRow) -> Vec<&str> {
        row.items.iter().map(|item| item.key.as_str()).collect()
    }

    #[tokio::test]
    async fn recommends_unowned_matches_and_hides_adult_games() {
        let pool = test_pool().await;
        let profile = library_with_played_action_game(&pool).await;
        for app_id in ["1", "2", "3"] {
            add_catalog(&pool, app_id, r#"["Action"]"#, false, false).await;
        }
        add_catalog(&pool, "4", r#"["Sports"]"#, false, false).await;
        add_catalog(&pool, "5", r#"["Action"]"#, true, false).await;
        add_catalog(&pool, "620", r#"["Action"]"#, false, false).await;

        let feed = feed(&pool, &profile).await.expect("feed");
        assert!(feed.has_taste);
        let recommended = feed
            .rows
            .iter()
            .find(|row| row.kind == RowKind::Recommended)
            .expect("recommended row");
        let recommended = keys(recommended);
        assert!(
            !recommended.contains(&"steam:620"),
            "owned games are not recommended"
        );
        assert!(
            !recommended.contains(&"steam:5"),
            "adult games are hidden by default"
        );
        assert_eq!(
            recommended.last(),
            Some(&"steam:4"),
            "the worst match comes last"
        );

        let top_sellers = feed
            .rows
            .iter()
            .find(|row| row.kind == RowKind::TopSellers)
            .expect("top sellers");
        let owned = top_sellers
            .items
            .iter()
            .find(|item| item.key == "steam:620")
            .expect("owned in list");
        assert!(owned.game_id.is_some(), "store rows link to the owned copy");
    }

    #[tokio::test]
    async fn favourites_build_a_taste_without_playtime() {
        let pool = test_pool().await;
        let profile = ensure_active_profile(&pool).await.expect("profile");
        add_catalog(&pool, "1", r#"["Strategy"]"#, false, false).await;
        assert!(!feed(&pool, &profile).await.expect("feed").has_taste);

        let change = FavouriteChange {
            key: "steam:1".to_owned(),
            is_favourite: true,
        };
        set_favourite(&pool, &profile, &change)
            .await
            .expect("favourite");
        set_favourite(&pool, &profile, &change)
            .await
            .expect("a second add is a no-op");
        let view = taste(&pool, &profile).await.expect("taste");
        assert_eq!(view.favourites.len(), 1);
        assert!(
            view.entries
                .iter()
                .any(|entry| entry.feature.value == "strategy")
        );

        let missing = FavouriteChange {
            key: "game:nope".to_owned(),
            is_favourite: true,
        };
        let error = set_favourite(&pool, &profile, &missing)
            .await
            .expect_err("unknown game");
        assert_eq!(error.code, ErrorCode::NotFound);
    }

    #[tokio::test]
    async fn wishlist_and_completion_round_trip() {
        let pool = test_pool().await;
        let profile = library_with_played_action_game(&pool).await;
        add_catalog(&pool, "1", r#"["Action"]"#, false, false).await;

        set_wishlisted(&pool, &profile, "steam:1", true)
            .await
            .expect("add");
        let list = wishlist(&pool, &profile).await.expect("wishlist");
        assert_eq!(list.len(), 1);
        assert!(list[0].is_wishlisted);
        set_wishlisted(&pool, &profile, "steam:1", false)
            .await
            .expect("remove");
        assert!(
            wishlist(&pool, &profile)
                .await
                .expect("wishlist")
                .is_empty()
        );

        let game_id: String = sqlx::query_scalar("SELECT id FROM games")
            .fetch_one(&pool)
            .await
            .expect("game");
        set_completion(&pool, &profile, &game_id, Some(Completion::Beaten))
            .await
            .expect("set");
        assert_eq!(
            completion_of(&pool, &profile, &game_id).await.expect("get"),
            Some(Completion::Beaten)
        );
        set_completion(&pool, &profile, &game_id, None)
            .await
            .expect("clear");
        assert_eq!(
            completion_of(&pool, &profile, &game_id).await.expect("get"),
            None
        );
    }

    #[tokio::test]
    async fn a_muted_genre_leaves_every_row() {
        let pool = test_pool().await;
        let profile = library_with_played_action_game(&pool).await;
        for app_id in ["1", "2", "3"] {
            add_catalog(&pool, app_id, r#"["Action", "Horror"]"#, false, false).await;
        }
        set_adjustment(
            &pool,
            &profile,
            &Feature::new(FeatureKind::Genre, "Horror"),
            Some(-1.0),
        )
        .await
        .expect("mute");
        let feed = feed(&pool, &profile).await.expect("feed");
        assert!(
            feed.rows
                .iter()
                .all(|row| row.items.iter().all(|item| !item.key.starts_with("steam:")))
        );
        let error = set_adjustment(
            &pool,
            &profile,
            &Feature::new(FeatureKind::Genre, "x"),
            Some(2.0),
        )
        .await
        .expect_err("out of range");
        assert_eq!(error.code, ErrorCode::InvalidInput);
    }
}
