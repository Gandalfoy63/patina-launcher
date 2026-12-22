//! How well a store game is received, from its user reviews and how many
//! people play it now. Discover uses it to keep poorly reviewed games out
//! of the way: mixed ones go to the end of a row, poor ones behind its
//! "More" button. Games with too few reviews to judge are left alone.

use serde::{Deserialize, Serialize};
use ts_rs::TS;

/// Under this many reviews the percentage says little; such games are unrated.
pub const MIN_REVIEWS_TO_JUDGE: u32 = 30;
/// Steam calls 70 % and up positive, 40 to 69 % mixed, under 40 % negative.
const POSITIVE_FROM_PERCENT: u8 = 70;
const MIXED_FROM_PERCENT: u8 = 40;
/// 95 % confidence for the lower bound of the share of positive reviews.
const WILSON_Z: f64 = 1.96;
/// Players now add at most this many points, at a million concurrent.
const MAX_PLAYER_POINTS: f64 = 10.0;
const PLAYER_POINTS_PER_DECADE: f64 = MAX_PLAYER_POINTS / 6.0;
/// The most a game's reception moves it up or down a ranked row.
const MAX_RANK_SHIFT: f64 = 15.0;

/// What a store says about a game.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct Signals {
    pub percent_positive: Option<u8>,
    pub review_count: Option<u32>,
    pub current_players: Option<u32>,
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

    /// 0 to 100: the share of positive reviews we can be sure of given how
    /// many there are, so 98 % of 400 000 beats 100 % of 12, plus a few
    /// points for a large player base.
    pub fn score(&self) -> f64 {
        let reviews = match (self.percent_positive, self.review_count) {
            (Some(percent), Some(count)) if count > 0 => {
                wilson_lower_bound(f64::from(percent) / 100.0, f64::from(count)) * 100.0
            }
            _ => 0.0,
        };
        let players = self.current_players.map_or(0.0, |players| {
            (f64::from(players.max(1)).log10() * PLAYER_POINTS_PER_DECADE).min(MAX_PLAYER_POINTS)
        });
        (reviews + players).min(100.0)
    }

    /// Points added to a match percentage when ranking: a well received game
    /// moves up, a poorly received one down, an unrated one stays put.
    pub fn rank_shift(&self) -> f64 {
        if self.reception() == Reception::Unrated {
            return 0.0;
        }
        // Centred on where Steam starts calling reviews positive.
        let from_positive = f64::from(POSITIVE_FROM_PERCENT);
        let centred = (self.score() - from_positive) / (100.0 - from_positive);
        (centred * MAX_RANK_SHIFT).clamp(-MAX_RANK_SHIFT, MAX_RANK_SHIFT)
    }
}

fn wilson_lower_bound(share: f64, count: f64) -> f64 {
    let z2 = WILSON_Z * WILSON_Z;
    let centre = share + z2 / (2.0 * count);
    let margin = WILSON_Z * ((share * (1.0 - share) + z2 / (4.0 * count)) / count).sqrt();
    ((centre - margin) / (1.0 + z2 / count)).max(0.0)
}

/// Splits a ranked list: positive and unrated games keep their order, mixed
/// ones follow them, and negative ones come back apart for a "More" button.
pub fn partition_by_reception<T>(
    items: Vec<T>,
    reception: impl Fn(&T) -> Reception,
) -> (Vec<T>, Vec<T>) {
    let mut shown = Vec::new();
    let mut mixed = Vec::new();
    let mut more = Vec::new();
    for item in items {
        match reception(&item) {
            Reception::Positive | Reception::Unrated => shown.push(item),
            Reception::Mixed => mixed.push(item),
            Reception::Negative => more.push(item),
        }
    }
    shown.extend(mixed);
    (shown, more)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn signals(percent: u8, count: u32, players: Option<u32>) -> Signals {
        Signals {
            percent_positive: Some(percent),
            review_count: Some(count),
            current_players: players,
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
    fn many_reviews_beat_a_perfect_handful() {
        let classic = signals(98, 400_000, None).score();
        let tiny = signals(100, 12, None).score();
        assert!(classic > 97.0, "{classic}");
        assert!(tiny < 80.0, "{tiny}");
        assert!(classic > tiny);
    }

    #[test]
    fn players_add_a_few_points_at_most() {
        let quiet = signals(85, 10_000, Some(10)).score();
        let busy = signals(85, 10_000, Some(500_000)).score();
        assert!(busy > quiet);
        assert!(busy - signals(85, 10_000, None).score() <= MAX_PLAYER_POINTS);
    }

    #[test]
    fn rank_shift_moves_good_up_bad_down_and_unrated_nowhere() {
        assert!(signals(96, 50_000, Some(20_000)).rank_shift() > 10.0);
        assert!(signals(25, 5_000, None).rank_shift() < -10.0);
        assert_eq!(signals(10, 3, None).rank_shift(), 0.0);
        assert!(signals(5, 1_000_000, None).rank_shift() >= -MAX_RANK_SHIFT);
    }

    #[test]
    fn mixed_games_move_to_the_end_and_negative_ones_apart() {
        let items = vec![
            ("bad", Reception::Negative),
            ("mixed", Reception::Mixed),
            ("good", Reception::Positive),
            ("new", Reception::Unrated),
        ];
        let (shown, more) = partition_by_reception(items, |item| item.1);
        let names: Vec<&str> = shown.iter().map(|item| item.0).collect();
        assert_eq!(names, ["good", "new", "mixed"]);
        assert_eq!(more.len(), 1);
        assert_eq!(more[0].0, "bad");
    }
}
