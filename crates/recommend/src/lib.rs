//! Content-based recommendations (section 8.4 and 8.11).
//!
//! A taste profile is a weight per feature (genre, tag, platform, era) built
//! from what the user plays: playtime, recency, games picked as favourites,
//! completion, and quitting early as a negative signal. The user can edit any
//! weight. A game's match is how well its features fit that profile, with the
//! features that count most given as the reasons.

pub mod quality;

use std::collections::{BTreeMap, HashMap};

use patina_core::platform::Platform;
use serde::{Deserialize, Serialize};
use ts_rs::TS;

/// Under this much total playtime, a game left alone for a while counts as quit.
const EARLY_QUIT_MINUTES: u32 = 20;
const EARLY_QUIT_AFTER_DAYS: u32 = 14;
/// Playtime that counts as one unit of liking; growth is logarithmic beyond it.
const MINUTES_PER_UNIT: f64 = 30.0;
/// A game picked as a favourite counts like about ten hours of play.
const SEED_WEIGHT: f64 = 3.0;
/// After this many days without play, a game's weight is halfway to its floor.
const RECENCY_HALF_LIFE_DAYS: f64 = 180.0;
/// Old play still counts this much of recent play.
const RECENCY_FLOOR: f64 = 0.5;
/// Store playtime without a date: halfway between recent and old.
const UNKNOWN_RECENCY: f64 = 0.75;
const BEATEN_BONUS: f64 = 1.3;
const ABANDONED_FACTOR: f64 = 0.5;
/// Abandoning a game before this much play is a dislike, not just a pause.
const ABANDONED_EARLY_MINUTES: u32 = 120;
const NEGATIVE_WEIGHT: f64 = -1.0;
/// A feature at or under this weight hides every game that has it.
const MUTED_AT_OR_BELOW: f64 = -0.9;
const MAX_REASONS: usize = 3;

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize, TS)]
#[serde(rename_all = "snake_case")]
#[ts(export)]
pub enum FeatureKind {
    Genre,
    Tag,
    Platform,
    Era,
}

impl FeatureKind {
    /// How much each kind counts in a match.
    fn importance(self) -> f64 {
        match self {
            Self::Genre | Self::Tag => 0.35,
            Self::Platform | Self::Era => 0.15,
        }
    }
}

/// One thing a game is: `genre:action`, `platform:ps2`, `era:1990s`.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize, TS)]
#[ts(export)]
pub struct Feature {
    pub kind: FeatureKind,
    /// Lowercase for genres and tags, the folder name for platforms, `1990s` for eras.
    pub value: String,
}

impl Feature {
    pub fn new(kind: FeatureKind, value: &str) -> Self {
        Self {
            kind,
            value: value.trim().to_lowercase(),
        }
    }
}

/// What the model knows about any game, owned or not.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct GameFeatures {
    pub genres: Vec<String>,
    pub tags: Vec<String>,
    pub platforms: Vec<Platform>,
    pub release_year: Option<i32>,
}

/// Steam's genres for software. A title with any of them is an app, such
/// as Wallpaper Engine, even when the store files it as a game; apps say
/// nothing about taste in games. Education is left out: games use it too.
const SOFTWARE_GENRES: &[&str] = &[
    "Utilities",
    "Design & Illustration",
    "Animation & Modeling",
    "Photo Editing",
    "Video Production",
    "Audio Production",
    "Software Training",
    "Web Publishing",
    "Game Development",
    "Accounting",
];

pub fn is_software(genres: &[String]) -> bool {
    genres.iter().any(|genre| {
        SOFTWARE_GENRES
            .iter()
            .any(|software| software.eq_ignore_ascii_case(genre.trim()))
    })
}

pub fn era_of(year: i32) -> String {
    format!("{}s", year - year.rem_euclid(10))
}

impl GameFeatures {
    pub fn features(&self) -> Vec<Feature> {
        let mut features: Vec<Feature> = Vec::new();
        features.extend(
            self.genres
                .iter()
                .map(|genre| Feature::new(FeatureKind::Genre, genre)),
        );
        features.extend(
            self.tags
                .iter()
                .map(|tag| Feature::new(FeatureKind::Tag, tag)),
        );
        features.extend(
            self.platforms
                .iter()
                .map(|platform| Feature::new(FeatureKind::Platform, platform.info().folder)),
        );
        if let Some(year) = self.release_year {
            features.push(Feature::new(FeatureKind::Era, &era_of(year)));
        }
        features.sort();
        features.dedup();
        features.retain(|feature| !feature.value.is_empty());
        features
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "snake_case")]
#[ts(export)]
pub enum Completion {
    Backlog,
    Playing,
    Beaten,
    Abandoned,
}

/// One game the user has played, owns or picked as a favourite.
#[derive(Debug, Clone)]
pub struct PlayRecord {
    pub features: GameFeatures,
    pub minutes: u32,
    pub days_since_played: Option<u32>,
    /// Picked as a favourite, or given a thumbs up.
    pub is_seed: bool,
    /// Given a thumbs down: a dislike whatever the playtime.
    pub is_disliked: bool,
    pub completion: Option<Completion>,
}

impl PlayRecord {
    /// How much this game says about the user's taste; negative for dislikes.
    pub fn signal(&self) -> f64 {
        if self.is_disliked {
            return NEGATIVE_WEIGHT;
        }
        let is_left_early = self.minutes > 0
            && self.minutes < EARLY_QUIT_MINUTES
            && self
                .days_since_played
                .is_some_and(|days| days >= EARLY_QUIT_AFTER_DAYS);
        let is_abandoned_early = self.completion == Some(Completion::Abandoned)
            && self.minutes < ABANDONED_EARLY_MINUTES;
        if !self.is_seed && (is_left_early || is_abandoned_early) {
            return NEGATIVE_WEIGHT;
        }
        let playtime = (1.0 + f64::from(self.minutes) / MINUTES_PER_UNIT).ln();
        let base = if self.is_seed {
            playtime.max(SEED_WEIGHT)
        } else {
            playtime
        };
        if base == 0.0 {
            // Owning a game says nothing about liking it.
            return 0.0;
        }
        let recency = match self.days_since_played {
            Some(days) => {
                RECENCY_FLOOR
                    + (1.0 - RECENCY_FLOOR) * 0.5_f64.powf(f64::from(days) / RECENCY_HALF_LIFE_DAYS)
            }
            None => UNKNOWN_RECENCY,
        };
        let completion = match self.completion {
            Some(Completion::Beaten) => BEATEN_BONUS,
            Some(Completion::Abandoned) => ABANDONED_FACTOR,
            _ => 1.0,
        };
        base * recency * completion
    }
}

/// A weight the user set by hand on the taste page.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, TS)]
#[ts(export)]
pub struct Adjustment {
    pub feature: Feature,
    /// From -1 (never show) to 1 (love it).
    pub weight: f64,
}

#[derive(Debug, Clone, PartialEq, Serialize, TS)]
#[ts(export)]
pub struct TasteEntry {
    pub feature: Feature,
    pub weight: f64,
    pub is_adjusted: bool,
}

#[derive(Debug, Clone, Default, PartialEq)]
pub struct TasteProfile {
    /// Each kind scaled so its strongest liked feature is 1.
    weights: BTreeMap<Feature, f64>,
    adjusted: BTreeMap<Feature, f64>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, TS)]
#[ts(export)]
pub struct Match {
    /// 0 to 100.
    pub percent: u8,
    /// The shared features that count most, strongest first.
    pub reasons: Vec<Feature>,
}

impl TasteProfile {
    pub fn build(records: &[PlayRecord], adjustments: &[Adjustment]) -> Self {
        let mut sums: BTreeMap<Feature, f64> = BTreeMap::new();
        for record in records {
            let signal = record.signal();
            if signal == 0.0 {
                continue;
            }
            let features = record.features.features();
            // Spread a game's signal across its features of each kind, so a
            // game with twenty tags does not outweigh one with three.
            let mut counts: BTreeMap<FeatureKind, f64> = BTreeMap::new();
            for feature in &features {
                *counts.entry(feature.kind).or_default() += 1.0;
            }
            for feature in features {
                let count = counts.get(&feature.kind).copied().unwrap_or(1.0);
                *sums.entry(feature).or_default() += signal / count.sqrt();
            }
        }

        let mut strongest: BTreeMap<FeatureKind, f64> = BTreeMap::new();
        for (feature, sum) in &sums {
            let entry = strongest.entry(feature.kind).or_default();
            *entry = entry.max(sum.abs());
        }
        let mut weights: BTreeMap<Feature, f64> = sums
            .into_iter()
            .filter_map(|(feature, sum)| {
                let scale = strongest.get(&feature.kind).copied().unwrap_or(0.0);
                (scale > 0.0).then(|| {
                    let weight = (sum / scale).clamp(NEGATIVE_WEIGHT, 1.0);
                    (feature, weight)
                })
            })
            .collect();

        let mut adjusted = BTreeMap::new();
        for adjustment in adjustments {
            let weight = adjustment.weight.clamp(NEGATIVE_WEIGHT, 1.0);
            weights.insert(adjustment.feature.clone(), weight);
            adjusted.insert(adjustment.feature.clone(), weight);
        }
        Self { weights, adjusted }
    }

    pub fn is_empty(&self) -> bool {
        !self.weights.values().any(|weight| *weight > 0.0)
    }

    pub fn weight(&self, feature: &Feature) -> f64 {
        self.weights.get(feature).copied().unwrap_or(0.0)
    }

    /// Every feature with a weight, strongest first, for the taste page.
    pub fn entries(&self) -> Vec<TasteEntry> {
        let mut entries: Vec<TasteEntry> = self
            .weights
            .iter()
            .map(|(feature, weight)| TasteEntry {
                feature: feature.clone(),
                weight: *weight,
                is_adjusted: self.adjusted.contains_key(feature),
            })
            .collect();
        entries.sort_by(|left, right| right.weight.total_cmp(&left.weight));
        entries
    }

    /// True when the game has a feature the user never wants to see.
    pub fn is_muted(&self, game: &GameFeatures) -> bool {
        game.features()
            .iter()
            .any(|feature| self.weight(feature) <= MUTED_AT_OR_BELOW)
    }

    /// `None` when there is nothing to go on, or the game has a feature the
    /// user muted.
    pub fn score(&self, game: &GameFeatures) -> Option<Match> {
        if self.is_empty() || self.is_muted(game) {
            return None;
        }
        let features = game.features();
        let is_described = features
            .iter()
            .any(|feature| matches!(feature.kind, FeatureKind::Genre | FeatureKind::Tag));
        if !is_described {
            // A platform and a year say too little: every PC game would match.
            return None;
        }
        let mut by_kind: BTreeMap<FeatureKind, Vec<f64>> = BTreeMap::new();
        for feature in &features {
            by_kind
                .entry(feature.kind)
                .or_default()
                .push(self.weight(feature));
        }
        let mut total = 0.0;
        // Genres and tags always count, so a game without tags is not judged on
        // its genres alone; platform and era count only when known.
        let mut importance = FeatureKind::Genre.importance() + FeatureKind::Tag.importance();
        for (kind, weights) in &by_kind {
            let best = weights.iter().copied().fold(NEGATIVE_WEIGHT, f64::max);
            let mean = weights.iter().sum::<f64>() / weights.len() as f64;
            // The best match matters most; the rest keep a mixed game honest.
            total += kind.importance() * (0.6 * best + 0.4 * mean);
            if matches!(kind, FeatureKind::Platform | FeatureKind::Era) {
                importance += kind.importance();
            }
        }
        let fit = (total / importance).clamp(0.0, 1.0);
        // A square root spreads typical fits (0.2 to 0.6) over a readable range.
        let percent = (fit.sqrt() * 100.0).round() as u8;

        let mut reasons: Vec<(f64, Feature)> = features
            .into_iter()
            .map(|feature| (self.weight(&feature) * feature.kind.importance(), feature))
            .filter(|(contribution, _)| *contribution > 0.0)
            .collect();
        reasons.sort_by(|left, right| right.0.total_cmp(&left.0));
        Some(Match {
            percent,
            reasons: reasons
                .into_iter()
                .take(MAX_REASONS)
                .map(|(_, feature)| feature)
                .collect(),
        })
    }
}

/// Finds the played game most like another, for "Because you played X" rows:
/// shared genres and tags, weighted by how much each played game counts.
/// Built once and asked for every store game, so it looks games up by what
/// they share instead of comparing each pair.
pub struct Likeness<Id> {
    /// Id, signal and number of features of every game that was liked.
    played: Vec<(Id, f64, usize)>,
    /// The played games that have a genre or tag, by their place above.
    by_feature: HashMap<Feature, Vec<usize>>,
}

impl<Id: Clone> Likeness<Id> {
    pub fn new(records: &[(Id, PlayRecord)]) -> Self {
        let mut played = Vec::new();
        let mut by_feature: HashMap<Feature, Vec<usize>> = HashMap::new();
        for (id, record) in records {
            let signal = record.signal();
            if signal <= 0.0 {
                continue;
            }
            let features = record.features.features();
            let place = played.len();
            played.push((id.clone(), signal, features.len()));
            for feature in features {
                if matches!(feature.kind, FeatureKind::Genre | FeatureKind::Tag) {
                    by_feature.entry(feature).or_default().push(place);
                }
            }
        }
        Self { played, by_feature }
    }

    pub fn most_similar(&self, candidate: &GameFeatures) -> Option<&Id> {
        let wanted: Vec<Feature> = candidate
            .features()
            .into_iter()
            .filter(|feature| matches!(feature.kind, FeatureKind::Genre | FeatureKind::Tag))
            .collect();
        let mut shared: BTreeMap<usize, usize> = BTreeMap::new();
        for place in wanted
            .iter()
            .filter_map(|feature| self.by_feature.get(feature))
            .flatten()
        {
            *shared.entry(*place).or_default() += 1;
        }
        shared
            .into_iter()
            .map(|(place, shared)| {
                let (id, signal, features) = &self.played[place];
                let union = wanted.len() + features - shared;
                (shared as f64 / union as f64 * signal, id)
            })
            .max_by(|left, right| left.0.total_cmp(&right.0))
            .map(|(_, id)| id)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_most_similar_game_shares_the_most_and_was_liked() {
        let record = |genres: &[&str], minutes| PlayRecord {
            features: GameFeatures {
                genres: genres.iter().map(|genre| (*genre).to_owned()).collect(),
                ..GameFeatures::default()
            },
            minutes,
            days_since_played: Some(1),
            is_seed: false,
            is_disliked: false,
            completion: None,
        };
        let likeness = Likeness::new(&[
            ("shooter", record(&["Action", "Shooter"], 600)),
            ("puzzle", record(&["Puzzle"], 600)),
            ("unplayed", record(&["Racing"], 0)),
        ]);
        let candidate = |genres: &[&str]| record(genres, 0).features;
        assert_eq!(
            likeness.most_similar(&candidate(&["action", "Shooter"])),
            Some(&"shooter")
        );
        assert_eq!(
            likeness.most_similar(&candidate(&["Puzzle", "Action"])),
            Some(&"puzzle")
        );
        assert_eq!(likeness.most_similar(&candidate(&["Racing"])), None);
        assert_eq!(likeness.most_similar(&candidate(&[])), None);
    }

    #[test]
    fn apps_filed_as_games_are_software() {
        let wallpaper_engine: Vec<String> = [
            "Casual",
            "Indie",
            "Animation & Modeling",
            "Design & Illustration",
            "Photo Editing",
            "Utilities",
        ]
        .map(str::to_owned)
        .to_vec();
        assert!(is_software(&wallpaper_engine));
        let portal = vec!["Action".to_owned(), "Adventure".to_owned()];
        assert!(!is_software(&portal));
        assert!(!is_software(&["Education".to_owned(), "Puzzle".to_owned()]));
    }

    fn game(genres: &[&str], tags: &[&str], year: Option<i32>) -> GameFeatures {
        GameFeatures {
            genres: genres.iter().map(|genre| (*genre).to_owned()).collect(),
            tags: tags.iter().map(|tag| (*tag).to_owned()).collect(),
            platforms: vec![Platform::Pc],
            release_year: year,
        }
    }

    fn played(features: GameFeatures, minutes: u32, days: Option<u32>) -> PlayRecord {
        PlayRecord {
            features,
            minutes,
            days_since_played: days,
            is_seed: false,
            is_disliked: false,
            completion: None,
        }
    }

    fn genre(value: &str) -> Feature {
        Feature::new(FeatureKind::Genre, value)
    }

    #[test]
    fn more_playtime_means_a_stronger_taste() {
        let taste = TasteProfile::build(
            &[
                played(game(&["Racing"], &[], None), 600, Some(1)),
                played(game(&["Puzzle"], &[], None), 60, Some(1)),
            ],
            &[],
        );
        assert_eq!(taste.weight(&genre("racing")), 1.0);
        assert!(taste.weight(&genre("puzzle")) < 0.5);
    }

    #[test]
    fn recent_play_outweighs_old_play() {
        let recent = played(game(&["Racing"], &[], None), 300, Some(2)).signal();
        let old = played(game(&["Racing"], &[], None), 300, Some(720)).signal();
        assert!(recent > old);
        assert!(old > 0.0, "old play still counts");
    }

    #[test]
    fn quitting_early_is_a_dislike() {
        let quit = played(game(&["Horror"], &[], None), 12, Some(30));
        assert_eq!(quit.signal(), NEGATIVE_WEIGHT);
        let just_started = played(game(&["Horror"], &[], None), 12, Some(1));
        assert!(
            just_started.signal() > 0.0,
            "a game started yesterday is not quit"
        );
        let taste = TasteProfile::build(
            &[quit, played(game(&["Racing"], &[], None), 300, Some(1))],
            &[],
        );
        assert!(taste.weight(&genre("horror")) < 0.0);
    }

    #[test]
    fn owning_without_playing_says_nothing() {
        let taste = TasteProfile::build(&[played(game(&["Racing"], &[], None), 0, None)], &[]);
        assert!(taste.is_empty());
        assert_eq!(taste.score(&game(&["Racing"], &[], None)), None);
    }

    #[test]
    fn favourites_count_without_playtime() {
        let mut seed = played(game(&["Strategy"], &[], None), 0, None);
        seed.is_seed = true;
        let taste = TasteProfile::build(&[seed], &[]);
        assert_eq!(taste.weight(&genre("strategy")), 1.0);
    }

    #[test]
    fn a_thumbs_down_beats_playtime() {
        let mut record = played(game(&["Racing"], &[], None), 3000, Some(1));
        record.is_disliked = true;
        assert_eq!(record.signal(), NEGATIVE_WEIGHT);
    }

    #[test]
    fn completion_changes_the_signal() {
        let mut beaten = played(game(&["Rpg"], &[], None), 600, Some(1));
        let plain = beaten.signal();
        beaten.completion = Some(Completion::Beaten);
        assert!(beaten.signal() > plain);
        let mut abandoned = played(game(&["Rpg"], &[], None), 60, Some(1));
        abandoned.completion = Some(Completion::Abandoned);
        assert_eq!(abandoned.signal(), NEGATIVE_WEIGHT);
    }

    #[test]
    fn a_matching_game_scores_higher_and_says_why() {
        let taste = TasteProfile::build(
            &[played(
                game(&["Action", "Indie"], &["Roguelike"], Some(2020)),
                900,
                Some(3),
            )],
            &[],
        );
        let similar = taste
            .score(&game(&["Action"], &["Roguelike"], Some(2021)))
            .unwrap();
        let unrelated = taste
            .score(&game(&["Sports"], &["Golf"], Some(1995)))
            .unwrap();
        assert!(similar.percent > unrelated.percent);
        assert!(similar.percent <= 100);
        assert!(similar.reasons.contains(&genre("action")));
        assert!(
            unrelated
                .reasons
                .iter()
                .all(|reason| reason.kind == FeatureKind::Platform)
        );
    }

    #[test]
    fn a_game_known_only_by_platform_has_no_match() {
        let taste = TasteProfile::build(
            &[played(
                game(&["Action"], &["Roguelike"], Some(2020)),
                900,
                Some(3),
            )],
            &[],
        );
        assert_eq!(taste.score(&game(&[], &[], Some(2021))), None);
        let genre_only = taste.score(&game(&["Action"], &[], None)).unwrap();
        let genre_and_tag = taste
            .score(&game(&["Action"], &["Roguelike"], None))
            .unwrap();
        assert!(genre_and_tag.percent > genre_only.percent);
        assert!(genre_only.percent < 100);
    }

    #[test]
    fn the_user_can_mute_or_boost_a_feature() {
        let records = [played(game(&["Action"], &["Horror"], None), 900, Some(3))];
        let muted = TasteProfile::build(
            &records,
            &[Adjustment {
                feature: Feature::new(FeatureKind::Tag, "Horror"),
                weight: -1.0,
            }],
        );
        assert_eq!(muted.score(&game(&["Action"], &["Horror"], None)), None);
        assert!(muted.is_muted(&game(&["Puzzle"], &["Horror"], None)));
        assert!(muted.score(&game(&["Action"], &[], None)).is_some());

        let boosted = TasteProfile::build(
            &records,
            &[Adjustment {
                feature: genre("Puzzle"),
                weight: 1.0,
            }],
        );
        assert_eq!(boosted.weight(&genre("puzzle")), 1.0);
        let entry = boosted
            .entries()
            .into_iter()
            .find(|entry| entry.feature == genre("puzzle"));
        assert!(entry.is_some_and(|entry| entry.is_adjusted));
    }

    #[test]
    fn features_are_normalised_and_bucketed_by_decade() {
        let features = game(&[" Action ", "action"], &[], Some(1998)).features();
        assert_eq!(
            features
                .iter()
                .filter(|feature| feature.kind == FeatureKind::Genre)
                .count(),
            1
        );
        assert!(features.contains(&Feature::new(FeatureKind::Era, "1990s")));
        assert_eq!(era_of(2000), "2000s");
    }

    #[test]
    fn finds_the_played_game_most_like_a_candidate() {
        let library = [
            (
                "racer",
                played(game(&["Racing", "Sports"], &[], None), 600, Some(1)),
            ),
            (
                "rogue",
                played(game(&["Action"], &["Roguelike"], None), 300, Some(1)),
            ),
            (
                "quit",
                played(game(&["Action"], &["Roguelike"], None), 5, Some(60)),
            ),
        ];
        let candidate = game(&["Action"], &["Roguelike", "Pixel Graphics"], None);
        let likeness = Likeness::new(&library);
        assert_eq!(likeness.most_similar(&candidate), Some(&"rogue"));
        assert_eq!(likeness.most_similar(&game(&[], &[], None)), None);
    }
}
