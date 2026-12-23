//! Discover rows, the wishlist, the taste profile and the release calendar,
//! for the active profile (sections 8.3, 8.4, 8.10 and 8.11).

use std::collections::{BTreeMap, HashMap, HashSet};

use patina_core::platform::Platform;
use patina_recommend::{
    Adjustment, Completion, Feature, FeatureKind, GameFeatures, Match, PlayRecord, TasteEntry,
    TasteProfile, most_similar,
    quality::{Points, Reception, Signals},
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
/// The best picks ordered for variety before Recommended is cut to length.
const DIVERSIFIED_PICKS: usize = 3 * ROW_LENGTH;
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

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "snake_case")]
#[ts(export)]
pub enum Feedback {
    Up,
    Down,
    /// Hidden from Discover, with no effect on the taste profile.
    NotInterested,
}

impl Feedback {
    fn name(self) -> &'static str {
        match self {
            Self::Up => "up",
            Self::Down => "down",
            Self::NotInterested => "not_interested",
        }
    }

    fn parse(name: &str) -> Option<Self> {
        match name {
            "up" => Some(Self::Up),
            "down" => Some(Self::Down),
            "not_interested" => Some(Self::NotInterested),
            _ => None,
        }
    }
}

/// The played game a recommendation is most like, to explain the match.
#[derive(Debug, Clone, Serialize, TS)]
#[ts(export)]
pub struct SimilarGame {
    pub title: String,
    pub minutes: u32,
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Deserialize, TS)]
#[serde(rename_all = "snake_case")]
#[ts(export)]
pub enum Ownership {
    #[default]
    All,
    Owned,
    NotOwned,
}

/// Discover filters (section 8.3). Empty fields filter nothing.
#[derive(Debug, Clone, Default, Deserialize, TS)]
#[ts(export)]
pub struct DiscoverFilters {
    pub platform: Option<Platform>,
    /// A genre as the store names it, compared without case.
    pub genre: Option<String>,
    /// A decade: `1990s`.
    pub era: Option<String>,
    /// 0 keeps free games only.
    #[ts(type = "number | null")]
    pub max_price_cents: Option<i64>,
    #[serde(default)]
    pub ownership: Ownership,
    /// A way to play together; games no source describes are left out.
    #[serde(default)]
    pub players: Option<patina_core::multiplayer::PlayMode>,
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
    /// Wide art for a large slot or a full screen.
    pub hero_path: Option<String>,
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
    pub similar_to: Option<SimilarGame>,
    pub feedback: Option<Feedback>,
    /// The score out of 100 and its parts, for store games.
    pub points: Option<Points>,
    pub reception: Option<Reception>,
    pub percent_positive: Option<u8>,
    pub review_count: Option<u32>,
    pub has_ai_content: bool,
    /// Negative reviews or too few points: shown only behind "More".
    #[serde(skip)]
    #[ts(skip)]
    pub is_held_back: bool,
    /// Too few reviews to judge: shown in New releases, else behind "More".
    #[serde(skip)]
    #[ts(skip)]
    pub is_unproven: bool,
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
    /// Poorly reviewed games and those with too few points, for "More".
    pub more: Vec<DiscoverItem>,
}

#[derive(Debug, Clone, Serialize, TS)]
#[ts(export)]
pub struct DiscoverFeed {
    pub rows: Vec<DiscoverRow>,
    /// False until the user plays something or picks favourites.
    pub has_taste: bool,
    /// False until the first store refresh has finished, or when this
    /// profile's limits hide every store game.
    pub has_catalog: bool,
    /// The store has been read, but this profile's age limit or content
    /// filter hides all of it.
    pub is_hidden_by_limits: bool,
    /// Genres and decades present in the catalog, for the filter menus.
    pub genres: Vec<String>,
    pub eras: Vec<String>,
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
    percent_positive: Option<i64>,
    user_review_count: Option<i64>,
    current_players: Option<i64>,
    popular_rank: Option<i64>,
    has_ai_content: bool,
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
    fn signals(&self, is_wishlisted: bool) -> Signals {
        Signals {
            percent_positive: self
                .percent_positive
                .and_then(|value| u8::try_from(value).ok()),
            review_count: self
                .user_review_count
                .and_then(|value| u32::try_from(value).ok()),
            current_players: self
                .current_players
                .and_then(|value| u32::try_from(value).ok()),
            popular_rank: self
                .popular_rank
                .and_then(|value| u32::try_from(value).ok()),
            has_ai_content: self.has_ai_content,
            discount_percent: self
                .price
                .as_ref()
                .and_then(|price| u8::try_from(price.discount_percent).ok())
                .unwrap_or(0),
            is_wishlisted,
        }
    }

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
    hero_path: Option<String>,
    header_path: Option<String>,
    platform: Platform,
    record: PlayRecord,
    steam_app_id: Option<String>,
    multiplayer: Option<patina_core::multiplayer::Multiplayer>,
}

fn json_list(text: &str) -> Vec<String> {
    serde_json::from_str(text).unwrap_or_default()
}

async fn load_catalog(pool: &SqlitePool, filter: &ContentFilter) -> CommandResult<Vec<CatalogRow>> {
    let is_sharp = crate::db::load_settings(pool).await?.sharp_pictures;
    let rows = sqlx::query!(
        r#"SELECT id AS "id!", title, platforms, genres, tags, description, developer,
                  release_year AS "release_year: i32", release_date, is_coming_soon AS "is_coming_soon: bool",
                  is_adult AS "is_adult: bool", age_rating, score, review_count, store_url, currency,
                  price_cents, original_price_cents, discount_percent, is_free AS "is_free: bool",
                  lists, steam_app_id, cover_path, sharp_cover_path, hero_path, header_path,
                  percent_positive, user_review_count, current_players, popular_rank,
                  has_ai_content AS "has_ai_content: bool"
           FROM catalog_games WHERE is_game = 1"#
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
            tags: library::parse_tags(&row.tags),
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
            percent_positive: row.percent_positive,
            user_review_count: row.user_review_count,
            current_players: row.current_players,
            popular_rank: row.popular_rank,
            has_ai_content: row.has_ai_content,
            store_url: row.store_url,
            is_free: row.is_free,
            steam_app_id: row.steam_app_id,
            cover_path: row.sharp_cover_path.filter(|_| is_sharp).or(row.cover_path),
            hero_path: row.hero_path,
            header_path: row.header_path,
        })
        .collect())
}

pub(crate) fn parse_completion(status: &str) -> Option<Completion> {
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
                        tags: library::parse_tags(&row.tags),
                        platforms: vec![summary.platform],
                        release_year: summary.release_year,
                    },
                    minutes: u32::try_from(summary.playtime_minutes).unwrap_or(0),
                    days_since_played,
                    is_seed: row.is_seed,
                    is_disliked: false,
                    completion: row.status.as_deref().and_then(parse_completion),
                },
                id: summary.id,
                title: summary.title,
                cover_path: summary.cover_path,
                hero_path: summary.large_hero_path.or(summary.hero_path),
                header_path: summary.header_path,
                multiplayer: summary.multiplayer,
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
    /// Store games the rows may show: allowed, not muted, not hidden, filtered.
    catalog: Vec<CatalogRow>,
    /// Allowed store games the rows leave out; still open on their own page.
    set_aside: Vec<CatalogRow>,
    taste: TasteProfile,
    wishlist: HashSet<String>,
    owned_steam: HashMap<String, String>,
    feedback: HashMap<String, Feedback>,
    /// Owned games by index, for "Because you played" and match explanations.
    played: Vec<(usize, PlayRecord)>,
    filters: DiscoverFilters,
}

async fn load_feedback(
    pool: &SqlitePool,
    profile_id: &str,
) -> CommandResult<HashMap<String, Feedback>> {
    let rows = sqlx::query!(
        "SELECT item_key, verdict FROM taste_feedback WHERE profile_id = ?",
        profile_id
    )
    .fetch_all(pool)
    .await?;
    Ok(rows
        .into_iter()
        .filter_map(|row| Some((row.item_key, Feedback::parse(&row.verdict)?)))
        .collect())
}

fn owned_key(game_id: &str) -> String {
    format!("game:{game_id}")
}

impl DiscoverFilters {
    fn allows_catalog(&self, row: &CatalogRow, is_owned: bool) -> bool {
        if let Some(platform) = self.platform
            && !row.platforms.contains(&platform)
        {
            return false;
        }
        if let Some(genre) = &self.genre
            && !row
                .genres
                .iter()
                .any(|name| name.eq_ignore_ascii_case(genre))
        {
            return false;
        }
        if let Some(era) = &self.era
            && row.release_year.map(patina_recommend::era_of).as_ref() != Some(era)
        {
            return false;
        }
        if let Some(mode) = self.players {
            // The store's play mode categories are kept in the tags.
            let modes = patina_core::multiplayer::Multiplayer::from_steam_categories(
                row.tags.iter().map(String::as_str),
            );
            if !mode.matches(&modes) {
                return false;
            }
        }
        if let Some(max) = self.max_price_cents {
            let price = if row.is_free {
                Some(0)
            } else {
                row.price.as_ref().map(|price| price.final_cents)
            };
            if !price.is_some_and(|price| price <= max) {
                return false;
            }
        }
        match self.ownership {
            Ownership::All => true,
            Ownership::Owned => is_owned,
            Ownership::NotOwned => !is_owned,
        }
    }

    fn allows_owned(&self, game: &OwnedGame) -> bool {
        if self.ownership == Ownership::NotOwned || self.max_price_cents.is_some() {
            return false;
        }
        let features = &game.record.features;
        if self
            .platform
            .is_some_and(|platform| platform != game.platform)
        {
            return false;
        }
        if let Some(genre) = &self.genre
            && !features
                .genres
                .iter()
                .any(|name| name.eq_ignore_ascii_case(genre))
        {
            return false;
        }
        if let Some(era) = &self.era
            && features.release_year.map(patina_recommend::era_of).as_ref() != Some(era)
        {
            return false;
        }
        if let Some(mode) = self.players
            && !game
                .multiplayer
                .as_ref()
                .is_some_and(|modes| mode.matches(modes))
        {
            return false;
        }
        true
    }
}

async fn load_context(
    pool: &SqlitePool,
    profile_id: &str,
    filters: DiscoverFilters,
) -> CommandResult<Context> {
    let filter = ContentFilter::for_profile(pool, profile_id).await?;
    let feedback = load_feedback(pool, profile_id).await?;
    let mut owned = load_owned(pool, profile_id).await?;
    for game in &mut owned {
        match feedback.get(&owned_key(&game.id)) {
            Some(Feedback::Up) => game.record.is_seed = true,
            Some(Feedback::Down) => game.record.is_disliked = true,
            _ => {}
        }
    }
    let catalog = load_catalog(pool, &filter).await?;
    let catalog_seeds: HashSet<String> = sqlx::query_scalar!(
        r#"SELECT catalog_id AS "catalog_id!" FROM taste_seeds WHERE profile_id = ? AND catalog_id IS NOT NULL"#,
        profile_id
    )
    .fetch_all(pool)
    .await?
    .into_iter()
    .collect();
    // Apps such as Wallpaper Engine are not games: they never shape the taste.
    let mut records: Vec<PlayRecord> = owned
        .iter()
        .filter(|game| !patina_recommend::is_software(&game.record.features.genres))
        .map(|game| game.record.clone())
        .collect();
    records.extend(catalog.iter().filter_map(|row| {
        let verdict = feedback.get(&row.id);
        let is_seed = catalog_seeds.contains(&row.id) || verdict == Some(&Feedback::Up);
        let is_disliked = verdict == Some(&Feedback::Down);
        (is_seed || is_disliked).then(|| PlayRecord {
            features: row.features(),
            minutes: 0,
            days_since_played: None,
            is_seed,
            is_disliked,
            completion: None,
        })
    }));
    let taste = TasteProfile::build(&records, &load_adjustments(pool, profile_id).await?);
    let owned_steam: HashMap<String, String> = owned
        .iter()
        .filter_map(|game| Some((game.steam_app_id.clone()?, game.id.clone())))
        .collect();
    // Muting a genre or tag hides its games from every row, not only ranked
    // ones; so do a thumbs down, "Not interested" and the filters. The taste above still
    // learns from everything.
    let (catalog, set_aside): (Vec<CatalogRow>, Vec<CatalogRow>) =
        catalog.into_iter().partition(|row| {
            let is_owned = row
                .steam_app_id
                .as_ref()
                .is_some_and(|app_id| owned_steam.contains_key(app_id));
            !taste.is_muted(&row.features())
                && !patina_recommend::is_software(&row.genres)
                && !matches!(
                    feedback.get(&row.id),
                    Some(Feedback::NotInterested | Feedback::Down)
                )
                && filters.allows_catalog(row, is_owned)
        });
    let played = owned
        .iter()
        .enumerate()
        .filter(|(_, game)| !patina_recommend::is_software(&game.record.features.genres))
        .map(|(index, game)| (index, game.record.clone()))
        .collect();
    let wishlist = sqlx::query_scalar!(
        "SELECT catalog_id FROM wishlist WHERE profile_id = ?",
        profile_id
    )
    .fetch_all(pool)
    .await?
    .into_iter()
    .collect();
    Ok(Context {
        owned,
        catalog,
        set_aside,
        taste,
        wishlist,
        owned_steam,
        feedback,
        played,
        filters,
    })
}

impl Context {
    fn owned_id(&self, row: &CatalogRow) -> Option<String> {
        self.owned_steam.get(row.steam_app_id.as_ref()?).cloned()
    }

    fn similar_to(&self, features: &GameFeatures) -> Option<SimilarGame> {
        let index = most_similar(features, &self.played)?;
        let game = self.owned.get(*index)?;
        Some(SimilarGame {
            title: game.title.clone(),
            minutes: game.record.minutes,
        })
    }

    /// Any allowed store game, shown in rows or not.
    fn find_catalog(&self, id: &str) -> Option<&CatalogRow> {
        self.catalog
            .iter()
            .chain(&self.set_aside)
            .find(|row| row.id == id)
    }

    fn item(&self, row: &CatalogRow) -> DiscoverItem {
        let features = row.features();
        let fit = self.taste.score(&features);
        let is_wishlisted = self.wishlist.contains(&row.id);
        let signals = row.signals(is_wishlisted);
        let points = signals.points(fit.as_ref().map(|fit| fit.percent));
        DiscoverItem {
            points: Some(points),
            reception: Some(signals.reception()),
            percent_positive: signals.percent_positive,
            review_count: signals.review_count,
            has_ai_content: signals.has_ai_content,
            is_held_back: signals.is_held_back(&points),
            is_unproven: signals.is_unproven(),
            key: row.id.clone(),
            catalog_id: Some(row.id.clone()),
            game_id: self.owned_id(row),
            title: row.title.clone(),
            cover_path: row.cover_path.clone(),
            hero_path: row.hero_path.clone(),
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
            is_wishlisted,
            similar_to: fit.as_ref().and_then(|_| self.similar_to(&features)),
            fit,
            feedback: self.feedback.get(&row.id).copied(),
        }
    }

    fn owned_item(&self, game: &OwnedGame) -> DiscoverItem {
        DiscoverItem {
            key: format!("game:{}", game.id),
            catalog_id: None,
            game_id: Some(game.id.clone()),
            title: game.title.clone(),
            cover_path: game.cover_path.clone(),
            hero_path: game.hero_path.clone(),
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
            similar_to: None,
            feedback: self.feedback.get(&owned_key(&game.id)).copied(),
            points: None,
            reception: None,
            percent_positive: None,
            review_count: None,
            has_ai_content: false,
            is_held_back: false,
            is_unproven: false,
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
        sort_by_points(&mut items);
        items
    }

    fn list_row(&self, list: &str) -> Vec<DiscoverItem> {
        let mut items: Vec<DiscoverItem> = self
            .catalog
            .iter()
            .filter(|row| row.is_in(list))
            .map(|row| self.item(row))
            .collect();
        sort_by_points(&mut items);
        items
    }
}

/// Highest score first; the sort is stable, so ties keep the store's order.
fn sort_by_points(items: &mut [DiscoverItem]) {
    items.sort_by_key(|item| std::cmp::Reverse(item.points.map_or(0, |points| points.total)));
}

/// A row of at most `ROW_LENGTH` games; held-back games move to "More".
fn row(kind: RowKind, subject: Option<String>, items: Vec<DiscoverItem>) -> Option<DiscoverRow> {
    let shows_unproven = kind == RowKind::NewReleases;
    let (more, shown): (Vec<DiscoverItem>, Vec<DiscoverItem>) = items
        .into_iter()
        .partition(|item| item.is_held_back || (item.is_unproven && !shows_unproven));
    let items: Vec<DiscoverItem> = shown.into_iter().take(ROW_LENGTH).collect();
    (items.len() >= MIN_ROW_LENGTH).then(|| DiscoverRow {
        kind,
        subject,
        items,
        more: more.into_iter().take(ROW_LENGTH).collect(),
    })
}

pub async fn feed(
    pool: &SqlitePool,
    profile_id: &str,
    filters: DiscoverFilters,
) -> CommandResult<DiscoverFeed> {
    let context = load_context(pool, profile_id, filters).await?;
    let free_now = free_now(pool, &context).await?;
    let mut rows: Vec<Option<DiscoverRow>> = Vec::new();

    if !context.taste.is_empty() {
        // Variety only matters near the top; ordering the whole store
        // this way would cost a pass over every pick for every game.
        let mut ranked = context.unowned_by_match();
        let rest = ranked.split_off(ranked.len().min(DIVERSIFIED_PICKS));
        let mut recommended = patina_recommend::quality::diversify(
            ranked,
            |item| f64::from(item.points.map_or(0, |points| points.total)),
            |item| &item.genres,
        );
        recommended.extend(rest);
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

    let all_catalog = context.catalog.iter().chain(&context.set_aside);
    let mut genres: Vec<String> = all_catalog
        .clone()
        .flat_map(|row| row.genres.iter().cloned())
        .collect();
    genres.sort_by_key(|genre| genre.to_lowercase());
    genres.dedup_by(|left, right| left.eq_ignore_ascii_case(right));
    let mut eras: Vec<String> = all_catalog
        .clone()
        .filter_map(|row| row.release_year.map(patina_recommend::era_of))
        .collect();
    eras.sort();
    eras.dedup();
    eras.reverse();
    let has_catalog = all_catalog.clone().next().is_some();
    let is_hidden_by_limits = !has_catalog && is_catalog_stored(pool).await?;
    Ok(DiscoverFeed {
        rows: rows.into_iter().flatten().collect(),
        has_taste: !context.taste.is_empty(),
        has_catalog,
        is_hidden_by_limits,
        genres,
        eras,
    })
}

/// Whether any store game has been read, before profile limits apply.
async fn is_catalog_stored(pool: &SqlitePool) -> CommandResult<bool> {
    Ok(sqlx::query_scalar!(
        r#"SELECT EXISTS(SELECT 1 FROM catalog_games WHERE is_game = 1) AS "is_stored!: bool""#
    )
    .fetch_one(pool)
    .await?)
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
    let filters = &context.filters;
    // Giveaways carry no genre, year or platform beyond PC, so any of those
    // filters leaves them out.
    let shows_giveaways = filters.genre.is_none()
        && filters.era.is_none()
        && filters.players.is_none()
        && filters
            .platform
            .is_none_or(|platform| platform == Platform::Pc)
        && filters.ownership != Ownership::Owned;
    let mut items: Vec<DiscoverItem> = giveaways
        .into_iter()
        .filter(|game| {
            shows_giveaways && context.feedback.get(&game.id) != Some(&Feedback::NotInterested)
        })
        .map(|game| DiscoverItem {
            feedback: context.feedback.get(&game.id).copied(),
            key: game.id,
            catalog_id: None,
            game_id: None,
            title: game.title,
            cover_path: game.cover_path,
            hero_path: None,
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
            similar_to: None,
            points: None,
            reception: None,
            percent_positive: None,
            review_count: None,
            has_ai_content: false,
            is_held_back: false,
            is_unproven: false,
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
    let mut groups: BTreeMap<usize, Vec<DiscoverItem>> = BTreeMap::new();
    for item in context.unowned_by_match() {
        let Some(row) = context
            .catalog
            .iter()
            .find(|row| Some(&row.id) == item.catalog_id.as_ref())
        else {
            continue;
        };
        if let Some(index) = most_similar(&row.features(), &context.played) {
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
            row(RowKind::BecauseYouPlayed, title, items)
        })
        .collect()
}

/// Games people are waiting for: Steam's most anticipated and the user's
/// wishlist, best score first. Every other upcoming page waits in "More".
fn upcoming(context: &Context) -> Vec<DiscoverItem> {
    let mut items: Vec<DiscoverItem> = context
        .catalog
        .iter()
        .filter(|row| row.is_coming_soon)
        .map(|row| {
            let mut item = context.item(row);
            let is_known = row.popular_rank.is_some() || item.is_wishlisted;
            item.is_held_back = item.is_held_back || !is_known;
            item
        })
        .collect();
    sort_by_points(&mut items);
    items
}

fn top_in_genre(context: &Context) -> Option<DiscoverRow> {
    let genre = context
        .taste
        .entries()
        .into_iter()
        .find(|entry| entry.feature.kind == FeatureKind::Genre && entry.weight > 0.0)?
        .feature
        .value;
    let rows: Vec<&CatalogRow> = context
        .catalog
        .iter()
        .filter(|row| !row.is_coming_soon)
        .filter(|row| row.genres.iter().any(|name| name.to_lowercase() == genre))
        .collect();
    let display = rows
        .first()
        .and_then(|row| {
            row.genres
                .iter()
                .find(|name| name.to_lowercase() == genre)
                .cloned()
        })
        .unwrap_or(genre);
    let mut items: Vec<DiscoverItem> = rows.into_iter().map(|row| context.item(row)).collect();
    sort_by_points(&mut items);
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
    sort_by_points(&mut items);
    items
}

fn something_different(context: &Context) -> Vec<DiscoverItem> {
    let rows: Vec<&CatalogRow> = context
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
    let mut items: Vec<DiscoverItem> = rows.into_iter().map(|row| context.item(row)).collect();
    sort_by_points(&mut items);
    items
}

/// Owned games barely touched, best match first: the backlog, ranked.
fn try_next(context: &Context) -> Vec<DiscoverItem> {
    let mut items: Vec<DiscoverItem> = context
        .owned
        .iter()
        .filter(|game| game.record.minutes < 60)
        .filter(|game| !patina_recommend::is_software(&game.record.features.genres))
        .filter(|game| context.filters.allows_owned(game))
        .filter(|game| context.feedback.get(&owned_key(&game.id)) != Some(&Feedback::NotInterested))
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
    let context = load_context(pool, profile_id, DiscoverFilters::default()).await?;
    let row = context
        .find_catalog(catalog_id)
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
    let context = load_context(pool, profile_id, DiscoverFilters::default()).await?;
    let mut items: Vec<DiscoverItem> = context
        .catalog
        .iter()
        .chain(&context.set_aside)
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
    let context = load_context(pool, profile_id, DiscoverFilters::default()).await?;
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
    let context = load_context(pool, profile_id, DiscoverFilters::default()).await?;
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
    let context = load_context(pool, profile_id, DiscoverFilters::default()).await?;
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

/// `None` clears the verdict.
pub async fn set_feedback(
    pool: &SqlitePool,
    profile_id: &str,
    item_key: &str,
    feedback: Option<Feedback>,
) -> CommandResult<()> {
    if item_key.trim().is_empty() {
        return Err(CommandError::new(ErrorCode::InvalidInput, "empty game key"));
    }
    match feedback {
        Some(feedback) => {
            let verdict = feedback.name();
            let now = now_seconds();
            sqlx::query!(
                "INSERT INTO taste_feedback (profile_id, item_key, verdict, updated_at) VALUES (?, ?, ?, ?)
                 ON CONFLICT (profile_id, item_key) DO UPDATE SET verdict = excluded.verdict, updated_at = excluded.updated_at",
                profile_id,
                item_key,
                verdict,
                now
            )
            .execute(pool)
            .await?;
        }
        None => {
            sqlx::query!(
                "DELETE FROM taste_feedback WHERE profile_id = ? AND item_key = ?",
                profile_id,
                item_key
            )
            .execute(pool)
            .await?;
        }
    }
    Ok(())
}

/// The verdict on an owned game, for its game page.
pub async fn feedback_of(
    pool: &SqlitePool,
    profile_id: &str,
    item_key: &str,
) -> CommandResult<Option<Feedback>> {
    Ok(sqlx::query_scalar!(
        "SELECT verdict FROM taste_feedback WHERE profile_id = ? AND item_key = ?",
        profile_id,
        item_key
    )
    .fetch_optional(pool)
    .await?
    .as_deref()
    .and_then(Feedback::parse))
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
                 age_rating, lists, steam_app_id, seen_at, percent_positive, user_review_count)
             VALUES (?, ?, '[\"pc\"]', ?, 'https://example.invalid', ?, ?, 12, '[\"top_sellers\"]', ?, 1, 90, 20000)",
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
        merge_scan(pool, Store::Steam, crate::library::Scope::Store, &[game])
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

        let feed = feed(&pool, &profile, DiscoverFilters::default())
            .await
            .expect("feed");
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
        // Variety may lift the one Sports game above a third Action game,
        // but never above the best match.
        assert_ne!(
            recommended.first(),
            Some(&"steam:4"),
            "the worst match never leads"
        );
        let sports = recommended.iter().position(|key| *key == "steam:4");
        assert_eq!(sports, Some(1), "variety breaks up a run of one genre");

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
    async fn says_when_profile_limits_hide_the_whole_store() {
        let pool = test_pool().await;
        let profile = ensure_active_profile(&pool).await.expect("profile");
        let empty = feed(&pool, &profile, DiscoverFilters::default())
            .await
            .expect("feed");
        assert!(!empty.has_catalog);
        assert!(!empty.is_hidden_by_limits, "an unread store is not a limit");

        // Every catalog game here is rated 12, above this profile's limit of 7.
        add_catalog(&pool, "1", r#"["Action"]"#, false, false).await;
        sqlx::query("UPDATE profiles SET age_limit = 7, is_child = 1 WHERE id = ?")
            .bind(&profile)
            .execute(&pool)
            .await
            .expect("limits");
        let limited = feed(&pool, &profile, DiscoverFilters::default())
            .await
            .expect("feed");
        assert!(!limited.has_catalog);
        assert!(limited.is_hidden_by_limits);
    }

    #[tokio::test]
    async fn favourites_build_a_taste_without_playtime() {
        let pool = test_pool().await;
        let profile = ensure_active_profile(&pool).await.expect("profile");
        add_catalog(&pool, "1", r#"["Strategy"]"#, false, false).await;
        assert!(
            !feed(&pool, &profile, DiscoverFilters::default())
                .await
                .expect("feed")
                .has_taste
        );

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
        let feed = feed(&pool, &profile, DiscoverFilters::default())
            .await
            .expect("feed");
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

    #[tokio::test]
    async fn not_interested_hides_and_thumbs_shape_the_taste() {
        let pool = test_pool().await;
        let profile = ensure_active_profile(&pool).await.expect("profile");
        for app_id in ["1", "2", "3", "4"] {
            add_catalog(&pool, app_id, r#"["Puzzle"]"#, false, false).await;
        }
        add_catalog(&pool, "9", r#"["Racing"]"#, false, false).await;

        set_feedback(&pool, &profile, "steam:1", Some(Feedback::Up))
            .await
            .expect("up");
        set_feedback(&pool, &profile, "steam:2", Some(Feedback::NotInterested))
            .await
            .expect("hide");
        set_feedback(&pool, &profile, "steam:9", Some(Feedback::Down))
            .await
            .expect("down");
        let feed = feed(&pool, &profile, DiscoverFilters::default())
            .await
            .expect("feed");
        assert!(feed.has_taste, "a thumbs up is enough to start");
        let shown: Vec<&str> = feed.rows.iter().flat_map(|row| keys(row)).collect();
        assert!(!shown.contains(&"steam:2"), "not interested hides the game");
        assert!(!shown.contains(&"steam:9"), "a thumbs down hides the game");
        let detail = catalog_game(&pool, &profile, "steam:2")
            .await
            .expect("still opens");
        assert_eq!(detail.item.feedback, Some(Feedback::NotInterested));

        set_feedback(&pool, &profile, "steam:2", None)
            .await
            .expect("clear");
        assert_eq!(
            feedback_of(&pool, &profile, "steam:2").await.expect("get"),
            None
        );
    }

    #[tokio::test]
    async fn unknown_ai_games_wait_behind_more_and_fame_beats_tags() {
        let pool = test_pool().await;
        let profile = library_with_played_action_game(&pool).await;
        for app_id in ["1", "2", "3"] {
            add_catalog(&pool, app_id, r#"["Action"]"#, false, false).await;
        }
        add_catalog(&pool, "8", r#"["Action"]"#, false, false).await;
        add_catalog(&pool, "9", r#"["Sports"]"#, false, false).await;
        // Game 8 fits the taste perfectly but nobody reviewed it and it
        // discloses AI content; game 9 is off-taste but famous and loved.
        sqlx::query(
            "UPDATE catalog_games SET percent_positive = NULL, user_review_count = 1, has_ai_content = 1
             WHERE id = 'steam:8'",
        )
        .execute(&pool)
        .await
        .expect("unknown game");
        sqlx::query(
            "UPDATE catalog_games SET percent_positive = 97, user_review_count = 500000, current_players = 90000
             WHERE id = 'steam:9'",
        )
        .execute(&pool)
        .await
        .expect("famous game");

        let feed = feed(&pool, &profile, DiscoverFilters::default())
            .await
            .expect("feed");
        let top_sellers = feed
            .rows
            .iter()
            .find(|row| row.kind == RowKind::TopSellers)
            .expect("top sellers");
        assert!(!keys(top_sellers).contains(&"steam:8"));
        assert!(top_sellers.more.iter().any(|item| item.key == "steam:8"));
        assert_eq!(keys(top_sellers).first(), Some(&"steam:9"));
        let famous = &top_sellers.items[0];
        assert!(famous.points.expect("points").total > 60);
    }

    #[tokio::test]
    async fn filters_narrow_every_row() {
        let pool = test_pool().await;
        let profile = library_with_played_action_game(&pool).await;
        for app_id in ["1", "2", "3"] {
            add_catalog(&pool, app_id, r#"["Action"]"#, false, false).await;
        }
        for app_id in ["4", "5", "6"] {
            add_catalog(&pool, app_id, r#"["Puzzle"]"#, false, false).await;
        }
        add_catalog(&pool, "620", r#"["Action"]"#, false, false).await;
        sqlx::query(
            "UPDATE catalog_games SET is_free = 1 WHERE id IN ('steam:4', 'steam:5', 'steam:6')",
        )
        .execute(&pool)
        .await
        .expect("free");

        let puzzle = DiscoverFilters {
            genre: Some("puzzle".to_owned()),
            ..DiscoverFilters::default()
        };
        let feed_puzzle = feed(&pool, &profile, puzzle).await.expect("feed");
        let shown: Vec<&str> = feed_puzzle.rows.iter().flat_map(|row| keys(row)).collect();
        assert!(!shown.is_empty());
        assert!(
            shown
                .iter()
                .all(|key| ["steam:4", "steam:5", "steam:6"].contains(key))
        );
        assert!(
            feed_puzzle.genres.iter().any(|genre| genre == "Action"),
            "menus list every genre"
        );

        let free = DiscoverFilters {
            max_price_cents: Some(0),
            ..DiscoverFilters::default()
        };
        let feed_free = feed(&pool, &profile, free).await.expect("feed");
        assert!(
            feed_free
                .rows
                .iter()
                .flat_map(|row| keys(row))
                .all(|key| ["steam:4", "steam:5", "steam:6"].contains(&key))
        );

        let not_owned = DiscoverFilters {
            ownership: Ownership::NotOwned,
            ..DiscoverFilters::default()
        };
        let feed_not_owned = feed(&pool, &profile, not_owned).await.expect("feed");
        assert!(
            feed_not_owned
                .rows
                .iter()
                .flat_map(|row| keys(row))
                .all(|key| key != "steam:620")
        );
    }
}
