//! A store game's score out of 100, as points: every good sign adds some.
//! What players say and how many play count for more than genres and tags,
//! which a developer picks freely. Games disclosing AI-generated content
//! lose points but can still rank on their reviews. Poorly reviewed games,
//! and those with too few points, go behind a row's "More" button.

use serde::{Deserialize, Serialize};
use ts_rs::TS;

/// Under this many reviews the percentage says little.
pub const MIN_REVIEWS_TO_JUDGE: u32 = 30;
/// Steam calls 70 % and up positive, 40 to 69 % mixed, under 40 % negative.
const POSITIVE_FROM_PERCENT: u8 = 70;
const MIXED_FROM_PERCENT: u8 = 40;
/// Variety: a game sharing every genre with one already picked loses this
/// many points when the row is ordered (maximal marginal relevance).
const SAME_GENRES_PENALTY: f64 = 15.0;

const REVIEW_POINTS: f64 = 30.0;
const FAME_POINTS: f64 = 20.0;
const PLAYER_POINTS: f64 = 15.0;
const TASTE_POINTS: f64 = 25.0;
const WISHLIST_POINTS: u8 = 5;
const DEAL_POINTS: f64 = 5.0;
const AI_CONTENT_PENALTY: u8 = 15;
/// Full fame at this many reviews, on a log scale.
const FAMOUS_AT_REVIEWS: f64 = 100_000.0;
/// Full player points at this many players now, on a log scale.
const BUSY_AT_PLAYERS: f64 = 100_000.0;
/// Steam's popular upcoming list holds this many; first place is full fame.
const POPULAR_LIST_LENGTH: f64 = 50.0;
/// A released game under this total goes behind "More".
pub const MIN_POINTS_SHOWN: u8 = 20;

/// What a store says about a game.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct Signals {
    pub percent_positive: Option<u8>,
    pub review_count: Option<u32>,
    pub current_players: Option<u32>,
    /// Place in the store's most anticipated list, 0 first.
    pub popular_rank: Option<u32>,
    pub has_ai_content: bool,
    pub discount_percent: u8,
    pub is_wishlisted: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize, TS)]
#[serde(rename_all = "snake_case")]
#[ts(export)]
pub enum Reception {
    Positive,
    /// Too few reviews to say.
    Unrated,
    Mixed,
    Negative,
}

/// The score and where each point came from, shown on hover.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize, TS)]
#[ts(export)]
pub struct Points {
    pub total: u8,
    pub reviews: u8,
    pub fame: u8,
    pub players: u8,
    pub taste: u8,
    pub wishlist: u8,
    pub deal: u8,
    /// Points taken away for AI-generated content.
    pub ai_penalty: u8,
}

impl Signals {
    pub fn reception(&self) -> Reception {
        let (Some(percent), Some(count)) = (self.percent_positive, self.review_count) else {
            return Reception::Unrated;
        };
        if count < MIN_REVIEWS_TO_JUDGE {
            return Reception::Unrated;
        }
        if percent >= POSITIVE_FROM_PERCENT {
            Reception::Positive
        } else if percent >= MIXED_FROM_PERCENT {
            Reception::Mixed
        } else {
            Reception::Negative
        }
    }

    /// Points for this game, given how well it fits the taste (0 to 100).
    pub fn points(&self, taste_percent: Option<u8>) -> Points {
        // Only what lies above the neutral 50 % earns points.
        let reviews = match (self.percent_positive, self.review_count) {
            (Some(percent), Some(count)) if count > 0 => {
                let rating = steamdb_rating(f64::from(percent.min(100)) / 100.0, f64::from(count));
                ((rating - 0.5) / 0.5).max(0.0) * REVIEW_POINTS
            }
            _ => 0.0,
        };
        let by_reviews = self
            .review_count
            .map_or(0.0, |count| log_share(f64::from(count), FAMOUS_AT_REVIEWS));
        let by_anticipation = self.popular_rank.map_or(0.0, |rank| {
            (1.0 - f64::from(rank) / POPULAR_LIST_LENGTH).max(0.0)
        });
        let fame = by_reviews.max(by_anticipation) * FAME_POINTS;
        let players = self.current_players.map_or(0.0, |count| {
            log_share(f64::from(count), BUSY_AT_PLAYERS) * PLAYER_POINTS
        });
        let taste = f64::from(taste_percent.unwrap_or(0).min(100)) / 100.0 * TASTE_POINTS;
        let deal = f64::from(self.discount_percent.min(100)) / 100.0 * DEAL_POINTS;

        let mut points = Points {
            reviews: round(reviews),
            fame: round(fame),
            players: round(players),
            taste: round(taste),
            wishlist: if self.is_wishlisted {
                WISHLIST_POINTS
            } else {
                0
            },
            deal: round(deal),
            ai_penalty: if self.has_ai_content {
                AI_CONTENT_PENALTY
            } else {
                0
            },
            total: 0,
        };
        let earned = [
            points.reviews,
            points.fame,
            points.players,
            points.taste,
            points.wishlist,
            points.deal,
        ]
        .iter()
        .map(|value| u16::from(*value))
        .sum::<u16>();
        let total = earned.saturating_sub(u16::from(points.ai_penalty)).min(100);
        points.total = u8::try_from(total).unwrap_or(100);
        points
    }

    /// Whether a game belongs behind a row's "More" button. A game whose
    /// reviews were not read yet is never held back: Discover would be
    /// empty until the first read finishes.
    pub fn is_held_back(&self, points: &Points) -> bool {
        self.is_read()
            && (self.reception() == Reception::Negative
                || (self.popular_rank.is_none() && points.total < MIN_POINTS_SHOWN))
    }

    /// Too few reviews to know, and not among the most anticipated or
    /// wishlisted: such games show only in New releases.
    pub fn is_unproven(&self) -> bool {
        self.is_read()
            && self.reception() == Reception::Unrated
            && self.popular_rank.is_none()
            && !self.is_wishlisted
    }

    /// Whether the store's reviews were read; a count of 0 is a read.
    fn is_read(&self) -> bool {
        self.review_count.is_some()
    }
}

/// 0 to 1 on a log scale, full at `full`.
fn log_share(value: f64, full: f64) -> f64 {
    if value < 1.0 {
        return 0.0;
    }
    ((value + 1.0).log10() / (full + 1.0).log10()).min(1.0)
}

fn round(value: f64) -> u8 {
    // Every part is between 0 and 30 by construction.
    value.round().clamp(0.0, 100.0) as u8
}

/// SteamDB's rating (public domain, steamdb.info/blog/steamdb-rating):
/// the share of positive reviews, pulled towards 50 % the fewer reviews
/// there are, so 98 % of 400 000 beats 100 % of 12.
fn steamdb_rating(share: f64, count: f64) -> f64 {
    share - (share - 0.5) * 2f64.powf(-(count + 1.0).log10())
}

/// Orders a ranked list for variety: each next pick is the best score
/// after a penalty for sharing genres with games already picked, so a row
/// is not ten games of one kind. Scores are points out of 100.
pub fn diversify<T>(
    items: Vec<T>,
    score: impl Fn(&T) -> f64,
    genres: impl Fn(&T) -> &[String],
) -> Vec<T> {
    let mut left: Vec<T> = items;
    let mut picked: Vec<T> = Vec::with_capacity(left.len());
    while !left.is_empty() {
        let adjusted = |item: &T| {
            let overlap = picked
                .iter()
                .map(|chosen| genre_overlap(genres(item), genres(chosen)))
                .fold(0.0, f64::max);
            score(item) - overlap * SAME_GENRES_PENALTY
        };
        let best = (0..left.len())
            .max_by(|&a, &b| {
                adjusted(&left[a])
                    .total_cmp(&adjusted(&left[b]))
                    .then(b.cmp(&a))
            })
            .unwrap_or(0);
        picked.push(left.remove(best));
    }
    picked
}

/// Shared genres over all genres of the two, 0 to 1.
fn genre_overlap(left: &[String], right: &[String]) -> f64 {
    if left.is_empty() || right.is_empty() {
        return 0.0;
    }
    let shared = left
        .iter()
        .filter(|genre| right.iter().any(|other| other.eq_ignore_ascii_case(genre)))
        .count();
    let union = left.len() + right.len() - shared;
    shared as f64 / union as f64
}

#[cfg(test)]
mod tests {
    use super::*;

    fn signals(percent: u8, count: u32, players: Option<u32>) -> Signals {
        Signals {
            percent_positive: Some(percent),
            review_count: Some(count),
            current_players: players,
            ..Signals::default()
        }
    }

    #[test]
    fn follows_steam_bands_and_ignores_tiny_samples() {
        assert_eq!(signals(95, 1_000, None).reception(), Reception::Positive);
        assert_eq!(signals(70, 1_000, None).reception(), Reception::Positive);
        assert_eq!(signals(55, 1_000, None).reception(), Reception::Mixed);
        assert_eq!(signals(20, 1_000, None).reception(), Reception::Negative);
        assert_eq!(signals(10, 5, None).reception(), Reception::Unrated);
        assert_eq!(Signals::default().reception(), Reception::Unrated);
    }

    #[test]
    fn a_famous_well_loved_game_beats_a_perfect_taste_match_nobody_knows() {
        let classic = signals(98, 400_000, Some(20_000)).points(Some(50));
        let unknown = signals(100, 1, None).points(Some(100));
        assert!(classic.total >= 70, "{classic:?}");
        assert!(unknown.total < 40, "{unknown:?}");
        assert!(classic.total > unknown.total);
        assert_eq!(classic.reviews, 28);
        assert_eq!(classic.fame, 20);
    }

    #[test]
    fn popularity_outweighs_categories() {
        let maximum_taste = TASTE_POINTS;
        let maximum_popularity = REVIEW_POINTS + FAME_POINTS + PLAYER_POINTS;
        assert!(maximum_popularity > 2.0 * maximum_taste);
    }

    #[test]
    fn ai_content_costs_points_but_good_reviews_still_carry_a_game() {
        let mut good = signals(94, 30_000, Some(5_000));
        let without = good.points(Some(70));
        good.has_ai_content = true;
        let with = good.points(Some(70));
        assert_eq!(without.total - with.total, AI_CONTENT_PENALTY);
        assert!(!good.is_held_back(&with), "{with:?}");

        let mut slop = signals(100, 1, None);
        slop.has_ai_content = true;
        let points = slop.points(Some(92));
        assert!(slop.is_held_back(&points), "{points:?}");
    }

    #[test]
    fn negative_reviews_are_held_back_and_extras_add_up() {
        let bad = signals(25, 5_000, Some(300));
        assert!(bad.is_held_back(&bad.points(Some(100))));
        let mut liked = signals(90, 2_000, None);
        let base = liked.points(Some(60)).total;
        liked.is_wishlisted = true;
        liked.discount_percent = 60;
        assert_eq!(liked.points(Some(60)).total, base + WISHLIST_POINTS + 3);
    }

    #[test]
    fn a_few_glowing_reviews_do_not_prove_a_game() {
        let fresh = signals(100, 3, None);
        assert!(fresh.is_unproven());
        assert!(!signals(90, 5_000, None).is_unproven());
        let wished = Signals {
            is_wishlisted: true,
            ..fresh
        };
        assert!(!wished.is_unproven());
    }

    #[test]
    fn steamdb_rating_trusts_volume_and_mixed_reviews_earn_little() {
        assert!((steamdb_rating(1.0, 0.0) - 0.5).abs() < 1e-9);
        assert!(steamdb_rating(0.98, 400_000.0) > steamdb_rating(1.0, 12.0));
        assert!(signals(55, 1_000, None).points(None).reviews <= 3);
    }

    #[test]
    fn variety_breaks_up_runs_of_one_genre() {
        let shooter = vec!["Action".to_owned(), "Shooter".to_owned()];
        let puzzle = vec!["Puzzle".to_owned()];
        let items = vec![
            ("shooter a", 90.0, shooter.clone()),
            ("shooter b", 88.0, shooter.clone()),
            ("puzzle", 80.0, puzzle),
            ("shooter c", 86.0, shooter),
        ];
        let ordered = diversify(items, |item| item.1, |item| &item.2);
        let names: Vec<&str> = ordered.iter().map(|item| item.0).collect();
        assert_eq!(names, ["shooter a", "puzzle", "shooter b", "shooter c"]);
    }

    #[test]
    fn games_not_read_yet_stay_visible() {
        let unread = Signals::default();
        assert!(!unread.is_unproven());
        assert!(!unread.is_held_back(&unread.points(Some(10))));
    }

    #[test]
    fn anticipated_games_get_fame_before_any_review() {
        let upcoming = Signals {
            popular_rank: Some(0),
            ..Signals::default()
        };
        let points = upcoming.points(Some(40));
        assert_eq!(points.fame, 20);
        assert!(!upcoming.is_held_back(&points));
    }
}
