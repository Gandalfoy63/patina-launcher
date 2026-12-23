//! Discover rows, the wishlist, the taste profile and the release calendar,
//! for the active profile (sections 8.3, 8.4, 8.10 and 8.11).

use std::collections::{BTreeMap, HashMap, HashSet};

use patina_core::platform::Platform;
use patina_metadata::steam_search::StoreGame;
use patina_recommend::{
    Adjustment, Completion, Feature, FeatureKind, GameFeatures, Likeness, Match, PlayRecord,
    TasteEntry, TasteProfile,
    quality::{Points, Reception, Signals},
};
use serde::{Deserialize, Serialize};
use sqlx::SqlitePool;
use ts_rs::TS;

use crate::content::ContentFilter;
use crate::db::now_seconds;
use crate::error::{CommandError, CommandResult, ErrorCode};
use crate::library;
use crate::owned_index::OwnedIndex;

const SECONDS_PER_DAY: i64 = 86_400;
const ROW_LENGTH: usize = 40;
/// Rows with fewer items than this are left out: a row of two looks broken.
const MIN_ROW_LENGTH: usize = 3;
/// The best picks ordered for variety before Recommended is cut to length.
const DIVERSIFIED_PICKS: usize = 3 * ROW_LENGTH;
const BECAUSE_YOU_PLAYED_ROWS: usize = 3;
const GENRE_ROWS: usize = 5;
/// Of a game's twenty tags, the first ones say what it mainly is.
const MAIN_TAGS: usize = 6;
/// Up to this many points come and go with each reading of the store, so the
/// same strong games do not lead every row every day.
const MAX_CHANCE_POINTS: u64 = 14;
/// A game loses this many for each row above that already shows it.
const SHOWN_ABOVE_PENALTY: i64 = 10;
/// "Under this price", in cents.
pub(crate) const LOW_PRICE_CENTS: i64 = 1_000;
/// Hidden gems: loved by those who know them, and not many do.
const GEM_MIN_PERCENT: i64 = 93;
const GEM_REVIEWS: std::ops::RangeInclusive<i64> = 100..=8_000;
/// Lists of one tag in the catalog are named `genre:<tag>`.
pub(crate) const GENRE_LIST_PREFIX: &str = "genre:";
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

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Hash, Serialize, Deserialize, TS)]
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
    PopularNew,
    MostPlayed,
    TopRated,
    FreeToPlay,
    /// The subject is the price, such as `$10`.
    UnderPrice,
    HiddenGems,
}

#[derive(Debug, Clone, Serialize, TS)]
#[ts(export)]
pub struct DiscoverRow {
    pub kind: RowKind,
    /// The played game, for "Because you played"; the genre, for "Top in";
    /// the price, for "Under".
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
    /// When the store's lists were last read, Unix seconds.
    #[ts(type = "number | null")]
    pub updated_at: Option<i64>,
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
    /// When it came to Steam.
    release_year: Option<i32>,
    /// When it first came out, where the store gives that apart.
    original_year: Option<i32>,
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
    /// The store's own tags, by name. They do not weigh in the match, which
    /// compares with library games that have none, but a muted one counts.
    store_tags: Vec<String>,
    steam_app_id: Option<String>,
    cover_path: Option<String>,
    hero_path: Option<String>,
    header_path: Option<String>,
}

impl CatalogRow {
    fn is_muted(&self, taste: &TasteProfile) -> bool {
        let mut features = self.features();
        features.tags.extend(self.store_tags.iter().cloned());
        taste.is_muted(&features)
    }

    fn has_genre(&self, wanted: &str) -> bool {
        self.genres
            .iter()
            .chain(self.store_tags.iter().take(MAIN_TAGS))
            .any(|name| name.eq_ignore_ascii_case(wanted))
    }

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

    /// The library's copy of this game.
    fn owned_in<'a>(&self, library: &'a OwnedIndex) -> Option<&'a String> {
        library.find(
            self.steam_app_id.as_deref(),
            &self.title,
            self.original_year.or(self.release_year),
        )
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
}

fn json_list(text: &str) -> Vec<String> {
    serde_json::from_str(text).unwrap_or_default()
}

async fn load_catalog(pool: &SqlitePool, filter: &ContentFilter) -> CommandResult<Vec<CatalogRow>> {
    let now = now_seconds();
    let tag_names = crate::browse::english_tag_names(pool).await?;
    let is_sharp = crate::db::load_settings(pool).await?.sharp_pictures;
    let rows = sqlx::query!(
        r#"SELECT id AS "id!", title, platforms, genres, tags, description, developer,
                  release_year AS "release_year: i32", release_date, is_coming_soon AS "is_coming_soon: bool",
                  is_adult AS "is_adult: bool", age_rating, score, review_count, store_url, currency,
                  price_cents, original_price_cents, discount_percent, is_free AS "is_free: bool",
                  lists, steam_app_id, cover_path, sharp_cover_path, hero_path, header_path,
                  percent_positive, user_review_count, current_players, popular_rank,
                  has_ai_content AS "has_ai_content: bool", store_tags, discount_ends_at,
                  original_year AS "original_year: i32", has_ratings AS "has_ratings: bool"
           FROM catalog_games WHERE is_game = 1"#
    )
    .fetch_all(pool)
    .await?;
    Ok(rows
        .into_iter()
        .filter(|row| {
            // A rating nobody asked about yet could be above the limit.
            (row.has_ratings || !filter.has_age_limit())
                && filter.allows_store_game(row.is_adult, row.age_rating)
        })
        .map(|row| CatalogRow {
            price: match (row.currency, row.price_cents) {
                (Some(currency), Some(final_cents)) => {
                    let original_cents = row.original_price_cents.unwrap_or(final_cents);
                    // The sale ended since the store was read.
                    let is_over = row.discount_ends_at.is_some_and(|ends_at| ends_at <= now);
                    Some(Price {
                        currency,
                        final_cents: if is_over { original_cents } else { final_cents },
                        original_cents,
                        discount_percent: if is_over {
                            0
                        } else {
                            row.discount_percent.unwrap_or(0)
                        },
                    })
                }
                _ => None,
            },
            platforms: json_list(&row.platforms)
                .iter()
                .filter_map(|folder| Platform::from_folder(folder))
                .collect(),
            genres: json_list(&row.genres),
            tags: library::parse_tags(&row.tags),
            lists: json_list(&row.lists),
            store_tags: serde_json::from_str::<Vec<u32>>(&row.store_tags)
                .unwrap_or_default()
                .iter()
                .filter_map(|id| tag_names.get(id).cloned())
                .collect(),
            id: row.id,
            title: row.title,
            description: row.description,
            developer: row.developer,
            release_year: row.release_year,
            original_year: row.original_year,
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
    library: OwnedIndex,
    feedback: HashMap<String, Feedback>,
    /// Owned games by index, for "Because you played" and match explanations.
    played: Likeness<usize>,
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
            && !row.has_genre(genre)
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
    let library = owned_index(pool, &owned).await?;
    // Muting a genre or tag hides its games from every row, not only ranked
    // ones; so do a thumbs down, "Not interested" and the filters. The taste above still
    // learns from everything.
    let (catalog, set_aside): (Vec<CatalogRow>, Vec<CatalogRow>) =
        catalog.into_iter().partition(|row| {
            let is_owned = row.owned_in(&library).is_some();
            !row.is_muted(&taste)
                && !patina_recommend::is_software(&row.genres)
                && !matches!(
                    feedback.get(&row.id),
                    Some(Feedback::NotInterested | Feedback::Down)
                )
                && filters.allows_catalog(row, is_owned)
        });
    let played: Vec<(usize, PlayRecord)> = owned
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
        library,
        feedback,
        played: Likeness::new(&played),
        filters,
    })
}

/// Every game of the library: installed, downloaded, on the Depot or only
/// bought.
async fn owned_index(pool: &SqlitePool, owned: &[OwnedGame]) -> CommandResult<OwnedIndex> {
    let visible: HashSet<&str> = owned.iter().map(|game| game.id.as_str()).collect();
    let steam_copies =
        sqlx::query!("SELECT external_id, game_id FROM game_sources WHERE store = 'steam'")
            .fetch_all(pool)
            .await?;
    let mut index = OwnedIndex::default();
    for row in steam_copies {
        if visible.contains(row.game_id.as_str()) {
            index.add_steam(row.external_id, row.game_id);
        }
    }
    // A console game of the same name is another game to buy.
    for game in owned.iter().filter(|game| game.platform == Platform::Pc) {
        index.add_title(
            &game.title,
            game.record.features.release_year,
            game.steam_app_id.is_some(),
            game.id.clone(),
        );
    }
    Ok(index)
}

impl Context {
    fn owned_id(&self, row: &CatalogRow) -> Option<String> {
        row.owned_in(&self.library).cloned()
    }

    fn similar_to(&self, features: &GameFeatures) -> Option<SimilarGame> {
        let index = self.played.most_similar(features)?;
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
}

/// Builds the feed's rows. What leads a row changes with `seed`, which is
/// when the store was last read: between two readings the feed stays as it
/// is, so nothing reorders under someone who is reading.
struct RowBuilder<'a> {
    context: &'a Context,
    /// Every store game a row may show, with its catalog row.
    games: Vec<(&'a CatalogRow, DiscoverItem)>,
    seed: i64,
    /// How many rows show a game so far.
    shown: HashMap<String, i64>,
}

impl<'a> RowBuilder<'a> {
    /// Owned games are left out here, once for every row.
    fn new(context: &'a Context, seed: i64) -> Self {
        let games = context
            .catalog
            .iter()
            .filter(|row| context.owned_id(row).is_none())
            .map(|row| (row, context.item(row)))
            .collect();
        Self {
            context,
            games,
            seed,
            shown: HashMap::new(),
        }
    }

    /// A few points that depend on the seed, the row and the game only.
    fn chance(&self, kind: RowKind, key: &str) -> i64 {
        use std::hash::{DefaultHasher, Hash, Hasher};
        if self.seed == 0 {
            return 0;
        }
        let mut hasher = DefaultHasher::new();
        (self.seed, kind as u8, key).hash(&mut hasher);
        i64::try_from(hasher.finish() % (MAX_CHANCE_POINTS + 1)).unwrap_or(0)
    }

    fn rank(&self, kind: RowKind, item: &DiscoverItem) -> i64 {
        let points = item.points.map_or(0, |points| i64::from(points.total));
        let shown = self.shown.get(&item.key).copied().unwrap_or(0);
        points + self.chance(kind, &item.key) - shown * SHOWN_ABOVE_PENALTY
    }

    /// The games `is_wanted` picks, best first; ties keep the store's order.
    fn ranked(
        &self,
        kind: RowKind,
        is_wanted: impl Fn(&CatalogRow, &DiscoverItem) -> bool,
    ) -> Vec<DiscoverItem> {
        let mut found: Vec<(i64, &DiscoverItem)> = self
            .games
            .iter()
            .filter(|(row, item)| is_wanted(row, item))
            .map(|(_, item)| (self.rank(kind, item), item))
            .collect();
        found.sort_by_key(|(rank, _)| std::cmp::Reverse(*rank));
        found.into_iter().map(|(_, item)| item.clone()).collect()
    }

    fn row(
        &mut self,
        kind: RowKind,
        subject: Option<String>,
        items: Vec<DiscoverItem>,
    ) -> Option<DiscoverRow> {
        let row = row(kind, subject, items)?;
        for item in &row.items {
            *self.shown.entry(item.key.clone()).or_default() += 1;
        }
        Some(row)
    }

    fn list(&mut self, kind: RowKind, list: &str) -> Option<DiscoverRow> {
        let items = self.ranked(kind, |row, _| row.is_in(list));
        self.row(kind, None, items)
    }

    fn recommended(&mut self) -> Option<DiscoverRow> {
        let kind = RowKind::Recommended;
        // Variety only matters near the top; ordering the whole store
        // this way would cost a pass over every pick for every game.
        let mut ranked = self.ranked(kind, |row, item| item.fit.is_some() && !row.is_coming_soon);
        let rest = ranked.split_off(ranked.len().min(DIVERSIFIED_PICKS));
        let mut items = patina_recommend::quality::diversify(
            ranked,
            |item| self.rank(kind, item) as f64,
            |item| &item.genres,
        );
        items.extend(rest);
        self.row(kind, None, items)
    }

    fn because_you_played(&mut self) -> Vec<Option<DiscoverRow>> {
        let kind = RowKind::BecauseYouPlayed;
        let mut groups: BTreeMap<usize, Vec<(i64, DiscoverItem)>> = BTreeMap::new();
        for (row, item) in &self.games {
            if item.fit.is_none() || row.is_coming_soon {
                continue;
            }
            if let Some(index) = self.context.played.most_similar(&row.features()) {
                let ranked = (self.rank(kind, item), item.clone());
                groups.entry(*index).or_default().push(ranked);
            }
        }
        // The games that explain the most recommendations make the best
        // rows; twice as many as fit take turns.
        let mut groups: Vec<(usize, Vec<(i64, DiscoverItem)>)> = groups.into_iter().collect();
        groups.sort_by_key(|(_, items)| std::cmp::Reverse(items.len()));
        groups.truncate(2 * BECAUSE_YOU_PLAYED_ROWS);
        groups.sort_by_key(|(index, _)| std::cmp::Reverse(self.chance(kind, &index.to_string())));
        groups
            .into_iter()
            .take(BECAUSE_YOU_PLAYED_ROWS)
            .map(|(index, mut items)| {
                items.sort_by_key(|(rank, _)| std::cmp::Reverse(*rank));
                let title = self.context.owned.get(index).map(|game| game.title.clone());
                self.row(
                    kind,
                    title,
                    items.into_iter().map(|(_, item)| item).collect(),
                )
            })
            .collect()
    }

    /// Games people are waiting for: Steam's most anticipated and the user's
    /// wishlist, best score first. Every other upcoming page waits in "More".
    fn upcoming(&mut self) -> Option<DiscoverRow> {
        let mut items = self.ranked(RowKind::Upcoming, |row, _| row.is_coming_soon);
        let known: HashSet<&str> = self
            .context
            .catalog
            .iter()
            .filter(|row| row.popular_rank.is_some())
            .map(|row| row.id.as_str())
            .collect();
        for item in &mut items {
            let is_known = known.contains(item.key.as_str()) || item.is_wishlisted;
            item.is_held_back = item.is_held_back || !is_known;
        }
        self.row(RowKind::Upcoming, None, items)
    }

    /// The genres and tags to show, best liked first: those the store was
    /// just asked about, and the favourites of the taste profile.
    fn genres(&self) -> Vec<String> {
        let taste: Vec<String> = self
            .context
            .taste
            .entries()
            .into_iter()
            .filter(|entry| entry.feature.kind == FeatureKind::Genre && entry.weight > 0.0)
            .map(|entry| entry.feature.value)
            .collect();
        let mut names: Vec<String> = self
            .games
            .iter()
            .flat_map(|(row, _)| &row.lists)
            .filter_map(|list| list.strip_prefix(GENRE_LIST_PREFIX))
            .map(str::to_owned)
            .collect();
        names.sort();
        names.dedup();
        let place = |name: &String| {
            taste
                .iter()
                .position(|liked| liked.eq_ignore_ascii_case(name))
                .unwrap_or(usize::MAX)
        };
        names.sort_by_key(place);
        // The store spells a genre as on its pages, the profile in lowercase.
        let missing = taste.iter().filter_map(|liked| {
            (!names.iter().any(|name| name.eq_ignore_ascii_case(liked)))
                .then(|| {
                    self.games
                        .iter()
                        .flat_map(|(row, _)| &row.genres)
                        .find(|name| name.eq_ignore_ascii_case(liked))
                        .cloned()
                })
                .flatten()
        });
        let missing: Vec<String> = missing.take(1).collect();
        let mut chosen = missing;
        chosen.extend(names);
        chosen.truncate(GENRE_ROWS);
        chosen
    }

    fn genre(&mut self, name: &str) -> Option<DiscoverRow> {
        let list = format!("{GENRE_LIST_PREFIX}{name}");
        let items = self.ranked(RowKind::TopInGenre, |row, _| {
            !row.is_coming_soon && (row.is_in(&list) || row.has_genre(name))
        });
        self.row(RowKind::TopInGenre, Some(name.to_owned()), items)
    }

    fn on_sale(&mut self) -> Option<DiscoverRow> {
        let items = self.ranked(RowKind::OnSale, |row, _| {
            row.price
                .as_ref()
                .is_some_and(|price| price.discount_percent > 0 && price.final_cents > 0)
        });
        self.row(RowKind::OnSale, None, items)
    }

    fn under_price(&mut self) -> Option<DiscoverRow> {
        let items = self.ranked(RowKind::UnderPrice, |row, _| {
            !row.is_coming_soon
                && row.price.as_ref().is_some_and(|price| {
                    price.final_cents > 0 && price.final_cents <= LOW_PRICE_CENTS
                })
        });
        let price = format!("${}", LOW_PRICE_CENTS / 100);
        self.row(RowKind::UnderPrice, Some(price), items)
    }

    fn free_to_play(&mut self) -> Option<DiscoverRow> {
        let items = self.ranked(RowKind::FreeToPlay, |row, _| {
            row.is_free && !row.is_coming_soon
        });
        self.row(RowKind::FreeToPlay, None, items)
    }

    fn hidden_gems(&mut self) -> Option<DiscoverRow> {
        let items = self.ranked(RowKind::HiddenGems, |row, _| {
            !row.is_coming_soon
                && row.percent_positive >= Some(GEM_MIN_PERCENT)
                && row
                    .user_review_count
                    .is_some_and(|count| GEM_REVIEWS.contains(&count))
        });
        self.row(RowKind::HiddenGems, None, items)
    }

    fn something_different(&mut self) -> Option<DiscoverRow> {
        let items = self.ranked(RowKind::SomethingDifferent, |row, item| {
            !row.is_coming_soon
                && (row.score.unwrap_or(0) >= DIFFERENT_MIN_SCORE
                    || row.review_count.max(row.user_review_count).unwrap_or(0)
                        >= DIFFERENT_MIN_REVIEWS)
                && item
                    .fit
                    .as_ref()
                    .is_some_and(|fit| fit.percent < DIFFERENT_BELOW_PERCENT)
        });
        self.row(RowKind::SomethingDifferent, None, items)
    }
}

/// A row of at most `ROW_LENGTH` games; held-back games move to "More".
fn row(kind: RowKind, subject: Option<String>, items: Vec<DiscoverItem>) -> Option<DiscoverRow> {
    let shows_unproven = matches!(kind, RowKind::NewReleases | RowKind::PopularNew);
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

/// The front page. It never shows a game that is in the library.
pub async fn feed(
    pool: &SqlitePool,
    profile_id: &str,
    filters: DiscoverFilters,
) -> CommandResult<DiscoverFeed> {
    let context = load_context(pool, profile_id, filters).await?;
    let seed = crate::catalog::store_read_at(pool).await?.unwrap_or(0);
    let free_now = free_now(pool, &context).await?;
    let mut builder = RowBuilder::new(&context, seed);
    let has_taste = !context.taste.is_empty();
    let mut rows: Vec<Option<DiscoverRow>> = Vec::new();

    if has_taste {
        rows.push(builder.recommended());
    }
    rows.push(builder.row(RowKind::FreeNow, None, free_now));
    rows.push(builder.on_sale());
    rows.push(builder.list(RowKind::PopularNew, "popular_new"));
    rows.extend(builder.because_you_played());
    rows.push(builder.list(RowKind::MostPlayed, "most_played"));
    let mut genres = builder.genres().into_iter();
    for genre in genres.by_ref().take(2) {
        rows.push(builder.genre(&genre));
    }
    rows.push(builder.list(RowKind::TopSellers, "top_sellers"));
    rows.push(builder.hidden_gems());
    rows.push(builder.under_price());
    rows.push(builder.list(RowKind::NewReleases, "new_releases"));
    for genre in genres {
        rows.push(builder.genre(&genre));
    }
    rows.push(builder.upcoming());
    rows.push(builder.list(RowKind::TopRated, "top_rated"));
    rows.push(builder.free_to_play());
    if has_taste {
        rows.push(builder.something_different());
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
        has_taste,
        has_catalog,
        is_hidden_by_limits,
        genres,
        eras,
        updated_at: crate::catalog::store_read_at(pool).await?,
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
            shows_giveaways
                && context.feedback.get(&game.id) != Some(&Feedback::NotInterested)
                && context.library.find(None, &game.title, None).is_none()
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
                    && context.owned_id(row).is_none()
            })
            .map(|row| context.item(row)),
    );
    Ok(items)
}

/// What a profile's browsing needs: its filter, library, taste and verdicts.
pub(crate) struct Shelf {
    context: Context,
    filter: ContentFilter,
    /// What the catalog knows, by catalog id.
    known: HashMap<String, KnownGame>,
}

/// What the catalog says about a game's content.
struct KnownGame {
    is_game: bool,
    is_adult: bool,
    age_rating: Option<i64>,
    has_ai_content: bool,
    /// The store page was read, so "no rating" means that it has none.
    is_read: bool,
}

impl Shelf {
    pub(crate) async fn load(pool: &SqlitePool, profile_id: &str) -> CommandResult<Self> {
        let known = sqlx::query!(
            r#"SELECT id AS "id!", is_game AS "is_game: bool", is_adult AS "is_adult: bool", age_rating,
                      has_ai_content AS "has_ai_content: bool", details_at
               FROM catalog_games"#
        )
        .fetch_all(pool)
        .await?
        .into_iter()
        .map(|row| {
            let game = KnownGame {
                is_game: row.is_game,
                is_adult: row.is_adult,
                age_rating: row.age_rating,
                has_ai_content: row.has_ai_content,
                is_read: row.details_at.is_some(),
            };
            (row.id, game)
        })
        .collect();
        Ok(Self {
            context: load_context(pool, profile_id, DiscoverFilters::default()).await?,
            filter: ContentFilter::for_profile(pool, profile_id).await?,
            known,
        })
    }

    /// Ratings of every board must be read before a game may be shown.
    pub(crate) fn needs_ratings(&self) -> bool {
        self.filter.has_age_limit()
    }

    /// Steam app ids of the library's games, in the library's order.
    pub(crate) fn owned_app_ids(&self) -> Vec<u64> {
        self.context
            .owned
            .iter()
            .filter_map(|game| game.steam_app_id.as_ref()?.parse().ok())
            .collect()
    }

    /// The same rules as for the catalog, held against what the store says
    /// and against what the catalog knows: a game must pass both.
    fn allows_content(&self, game: &StoreGame, known: Option<&KnownGame>) -> bool {
        // Without details nobody knows whether the game has a rating.
        if self.needs_ratings() && !game.has_details {
            return false;
        }
        let rating = game.age_rating.map(i64::from);
        if !self.filter.allows_store_game(game.is_adult(), rating) {
            return false;
        }
        known.is_none_or(|known| {
            let is_allowed = if known.is_read || known.age_rating.is_some() {
                self.filter
                    .allows_store_game(known.is_adult, known.age_rating)
            } else {
                self.filter.allows_owned(known.is_adult, None)
            };
            known.is_game && is_allowed
        })
    }

    /// The game as this profile sees it, or `None` when it may not or does
    /// not want to.
    pub(crate) fn item(
        &self,
        game: &StoreGame,
        query: &crate::browse::StoreQuery,
        tag_names: &HashMap<u32, String>,
    ) -> Option<DiscoverItem> {
        let id = crate::catalog::steam_id(&game.app_id.to_string());
        let known = self.known.get(&id);
        let is_unwanted = matches!(
            self.context.feedback.get(&id),
            Some(Feedback::NotInterested | Feedback::Down)
        );
        let has_ai_content = known.is_some_and(|known| known.has_ai_content);
        if is_unwanted || !self.allows_content(game, known) || (query.hides_ai && has_ai_content) {
            return None;
        }
        let row = self.catalog_row(id, game, has_ai_content, tag_names);
        // Someone who types a name wants that game, muted genre or not.
        if query.text.is_empty() && row.is_muted(&self.context.taste) {
            return None;
        }
        let mut item = self.context.item(&row);
        let is_owned = item.game_id.is_some();
        match query.ownership {
            Ownership::NotOwned if is_owned => return None,
            Ownership::Owned if !is_owned => return None,
            _ => {}
        }
        let owned = self
            .context
            .owned
            .iter()
            .find(|owned| Some(&owned.id) == item.game_id.as_ref());
        if let Some(owned) = owned {
            item.cover_path = owned.cover_path.clone().or(item.cover_path);
            item.header_path = item.header_path.or(owned.header_path.clone());
            item.hero_path = item.hero_path.or(owned.hero_path.clone());
        }
        Some(item)
    }

    /// A store game in the catalog's shape, with what the catalog adds.
    fn catalog_row(
        &self,
        id: String,
        game: &StoreGame,
        has_ai_content: bool,
        tag_names: &HashMap<u32, String>,
    ) -> CatalogRow {
        let known = self.context.find_catalog(&id);
        let genres = known.map(|row| row.genres.clone()).unwrap_or_default();
        let tags = known.map(|row| row.tags.clone()).unwrap_or_default();
        let app_id = game.app_id.to_string();
        CatalogRow {
            title: game.title.clone(),
            platforms: vec![Platform::Pc],
            genres: if genres.is_empty() {
                game.genres()
            } else {
                genres
            },
            tags: if tags.is_empty() {
                game.play_modes()
            } else {
                tags
            },
            description: None,
            developer: None,
            release_year: game.release_year(),
            original_year: game.original_year(),
            release_date: game.release_date,
            is_coming_soon: game.is_coming_soon,
            age_rating: game.age_rating.map(i64::from),
            score: known.and_then(|row| row.score),
            review_count: known.and_then(|row| row.review_count),
            percent_positive: game.percent_positive.map(i64::from),
            user_review_count: game.review_count.map(i64::from),
            current_players: known.and_then(|row| row.current_players),
            popular_rank: known.and_then(|row| row.popular_rank),
            has_ai_content,
            store_url: patina_metadata::steam_store::store_page_url(&app_id),
            price: game.price.as_ref().map(|price| Price {
                currency: price.currency.clone(),
                final_cents: price.final_cents,
                original_cents: price.initial_cents,
                discount_percent: price.discount_percent,
            }),
            is_free: game.is_free,
            lists: Vec::new(),
            store_tags: game
                .tag_ids
                .iter()
                .filter_map(|id| tag_names.get(id).cloned())
                .collect(),
            steam_app_id: Some(app_id),
            cover_path: known.and_then(|row| row.cover_path.clone()),
            hero_path: known.and_then(|row| row.hero_path.clone()),
            header_path: known.and_then(|row| row.header_path.clone()),
            id,
        }
    }
}

/// The genres and tags a profile likes, best first, for what to ask the
/// store about.
pub(crate) async fn liked_features(
    pool: &SqlitePool,
    profile_id: &str,
) -> CommandResult<Vec<String>> {
    let context = load_context(pool, profile_id, DiscoverFilters::default()).await?;
    Ok(context
        .taste
        .entries()
        .into_iter()
        .filter(|entry| {
            entry.weight > 0.0
                && matches!(entry.feature.kind, FeatureKind::Genre | FeatureKind::Tag)
        })
        .map(|entry| entry.feature.value)
        .collect())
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

        assert!(
            feed.rows
                .iter()
                .flat_map(|row| keys(row))
                .all(|key| key != "steam:620"),
            "no row shows an owned game"
        );
    }

    #[tokio::test]
    async fn a_copy_from_another_store_is_owned_too() {
        let pool = test_pool().await;
        let profile = ensure_active_profile(&pool).await.expect("profile");
        for app_id in ["1", "2", "3", "4"] {
            add_catalog(&pool, app_id, r#"["Action"]"#, false, false).await;
        }
        let copy = ImportedGame::pc(Store::Gog, "gog-4", "GAME 4 (GOG)");
        merge_scan(&pool, Store::Gog, crate::library::Scope::Store, &[copy])
            .await
            .expect("scan");
        sqlx::query(
            "INSERT INTO free_games (id, store, title, store_url, starts_at, ends_at, seen_at)
             VALUES ('epic:4', 'epic', 'Game 4', 'https://example.invalid', 0, 9999999999, 0)",
        )
        .execute(&pool)
        .await
        .expect("giveaway");
        let feed = feed(&pool, &profile, DiscoverFilters::default())
            .await
            .expect("feed");
        let shown: Vec<&str> = feed.rows.iter().flat_map(|row| keys(row)).collect();
        assert!(shown.contains(&"steam:1"));
        assert!(!shown.contains(&"steam:4") && !shown.contains(&"epic:4"));
    }

    #[tokio::test]
    async fn rows_change_with_each_reading_of_the_store_and_not_between() {
        let pool = test_pool().await;
        let profile = ensure_active_profile(&pool).await.expect("profile");
        for app_id in 1..=60 {
            add_catalog(&pool, &app_id.to_string(), r#"["Action"]"#, false, false).await;
        }
        let read_at = |at: i64| {
            let pool = pool.clone();
            let profile = profile.clone();
            async move {
                sqlx::query("INSERT INTO settings (key, value) VALUES ('catalog_search_checked_at', ?1) ON CONFLICT (key) DO UPDATE SET value = ?1")
                    .bind(at.to_string())
                    .execute(&pool)
                    .await
                    .expect("date");
                let feed = feed(&pool, &profile, DiscoverFilters::default())
                    .await
                    .expect("feed");
                let row = feed
                    .rows
                    .into_iter()
                    .find(|row| row.kind == RowKind::TopSellers)
                    .expect("top sellers");
                row.items
                    .into_iter()
                    .map(|item| item.key)
                    .collect::<Vec<_>>()
            }
        };
        let morning = read_at(1_000).await;
        assert_eq!(morning.len(), ROW_LENGTH);
        assert_eq!(morning, read_at(1_000).await, "the same until read again");
        assert_ne!(morning, read_at(3_000).await);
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
