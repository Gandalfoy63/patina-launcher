//! Tells whether a store game is in the library already. Steam's app id
//! settles it for copies from Steam. Copies from elsewhere have only their
//! name, and one name can be two games: a remake is often called the same as
//! the game it remakes, and Steam sells both.

use std::collections::HashMap;

use patina_core::ports::normalized_title;

/// The endings editions have in a normalized title, longest first where one
/// ends like another. "Remastered", "Remake", "Enhanced" and numbers are
/// left out on purpose: those are other games, sold on their own.
const EDITIONS: &[(&str, Edition)] = &[
    ("gameofyearedition", Edition::GameOfTheYear),
    ("gameofyear", Edition::GameOfTheYear),
    ("gotyedition", Edition::GameOfTheYear),
    ("goty", Edition::GameOfTheYear),
    ("digitaldeluxeedition", Edition::Deluxe),
    ("deluxeedition", Edition::Deluxe),
    ("definitiveedition", Edition::Definitive),
    ("ultimateedition", Edition::Ultimate),
    ("completeedition", Edition::Complete),
    ("goldedition", Edition::Gold),
];
/// Sources date the same game apart: early access, late ports, regions.
/// Remakes come much later than this.
const SAME_GAME_WITHIN_YEARS: i32 = 3;
/// Bracketed numbers that are years.
const NAMED_YEARS: std::ops::RangeInclusive<i32> = 1970..=2100;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Edition {
    GameOfTheYear,
    Deluxe,
    Definitive,
    Ultimate,
    Complete,
    Gold,
}

/// What a title says, taken apart.
struct TitleParts {
    /// Normalized, without the edition.
    name: String,
    edition: Option<Edition>,
    /// The year in brackets that tells a game from its remake.
    named_year: Option<i32>,
}

impl TitleParts {
    fn read(title: &str) -> Self {
        let whole = normalized_title(title);
        let named_year = named_year(title);
        for (ending, edition) in EDITIONS {
            if let Some(name) = whole.strip_suffix(ending).filter(|name| !name.is_empty()) {
                return Self {
                    name: name.to_owned(),
                    edition: Some(*edition),
                    named_year,
                };
            }
        }
        Self {
            name: whole,
            edition: None,
            named_year,
        }
    }
}

/// 2005 for `Resident Evil 4 (2005)`.
fn named_year(title: &str) -> Option<i32> {
    title
        .split(['(', '['])
        .skip(1)
        .filter_map(|rest| rest.split([')', ']']).next()?.trim().parse().ok())
        .find(|year| NAMED_YEARS.contains(year))
}

struct OwnedCopy {
    game_id: String,
    edition: Option<Edition>,
    named_year: Option<i32>,
    release_year: Option<i32>,
    is_from_steam: bool,
}

impl OwnedCopy {
    /// Whether this copy is the store's game, whose name is the same.
    /// Someone who has an edition has the game in it, not the reverse.
    fn is_same(&self, wanted: &TitleParts, first_year: Option<i32>) -> bool {
        if wanted.edition.is_some() && wanted.edition != self.edition {
            return false;
        }
        let is_near = |left: i32, right: i32| (left - right).abs() <= SAME_GAME_WITHIN_YEARS;
        match (self.named_year, wanted.named_year) {
            (Some(ours), Some(theirs)) => ours == theirs,
            // Only one of them says which game of that name it is. Without
            // the other's year, offering it again is the smaller mistake.
            (Some(ours), None) => first_year.is_some_and(|theirs| is_near(ours, theirs)),
            (None, Some(theirs)) => self.release_year.is_some_and(|ours| is_near(ours, theirs)),
            (None, None) => match (self.release_year, first_year) {
                (Some(ours), Some(theirs)) => is_near(ours, theirs),
                _ => true,
            },
        }
    }
}

/// The library's games, by Steam app id and by name.
#[derive(Default)]
pub(crate) struct OwnedIndex {
    by_steam: HashMap<String, String>,
    by_name: HashMap<String, Vec<OwnedCopy>>,
}

impl OwnedIndex {
    pub(crate) fn add_steam(&mut self, app_id: String, game_id: String) {
        self.by_steam.insert(app_id, game_id);
    }

    /// `is_from_steam`: its app id says which game it is, better than the name.
    pub(crate) fn add_title(
        &mut self,
        title: &str,
        release_year: Option<i32>,
        is_from_steam: bool,
        game_id: String,
    ) {
        let parts = TitleParts::read(title);
        if parts.name.is_empty() {
            return;
        }
        self.by_name.entry(parts.name).or_default().push(OwnedCopy {
            game_id,
            edition: parts.edition,
            named_year: parts.named_year,
            release_year,
            is_from_steam,
        });
    }

    /// The library's copy of a store game. `first_year` is when the game
    /// first came out, as far as the store says.
    pub(crate) fn find(
        &self,
        steam_app_id: Option<&str>,
        title: &str,
        first_year: Option<i32>,
    ) -> Option<&String> {
        if let Some(game_id) = steam_app_id.and_then(|app_id| self.by_steam.get(app_id)) {
            return Some(game_id);
        }
        let wanted = TitleParts::read(title);
        self.by_name
            .get(&wanted.name)?
            .iter()
            .filter(|copy| steam_app_id.is_none() || !copy.is_from_steam)
            .find(|copy| copy.is_same(&wanted, first_year))
            .map(|copy| &copy.game_id)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A library with one game, from Steam when it has an app id.
    fn library(app_id: Option<&str>, title: &str, release_year: Option<i32>) -> OwnedIndex {
        let mut index = OwnedIndex::default();
        if let Some(app_id) = app_id {
            index.add_steam(app_id.to_owned(), "mine".to_owned());
        }
        index.add_title(title, release_year, app_id.is_some(), "mine".to_owned());
        index
    }

    #[test]
    fn a_remake_is_not_the_original() {
        // Steam sells each pair as two apps, with these ids and first years.
        let pairs = [
            (
                ("17470", "Dead Space (2008)", 2008),
                ("1693980", "Dead Space", 2023),
            ),
            (
                ("254700", "Resident Evil 4 (2005)", 2014),
                ("2050650", "Resident Evil 4", 2023),
            ),
            (
                ("4249110", "Resident Evil 2 (1998)", 2026),
                ("883710", "Resident Evil 2", 2019),
            ),
        ];
        for (original, remake) in pairs {
            for (mine, other) in [(original, remake), (remake, original)] {
                let from_steam = library(Some(mine.0), mine.1, Some(mine.2));
                assert!(
                    from_steam
                        .find(Some(mine.0), mine.1, Some(mine.2))
                        .is_some()
                );
                assert!(
                    from_steam
                        .find(Some(other.0), other.1, Some(other.2))
                        .is_none()
                );
                // A copy from another store, whether its year is known or not.
                for year in [Some(mine.2), None] {
                    let from_elsewhere = library(None, mine.1, year);
                    assert!(
                        from_elsewhere
                            .find(Some(other.0), other.1, Some(other.2))
                            .is_none()
                    );
                }
            }
        }
        // The other store has the old game under its plain name.
        let old = library(None, "Dead Space", Some(2008));
        assert!(
            old.find(Some("1693980"), "Dead Space", Some(2023))
                .is_none()
        );
        assert!(
            old.find(Some("17470"), "Dead Space (2008)", Some(2008))
                .is_some()
        );
    }

    #[test]
    fn a_copy_from_another_store_counts() {
        let copy = library(None, "Hades™ (Windows)", Some(2018));
        assert!(copy.find(Some("1145360"), "Hades", Some(2020)).is_some());
        assert!(copy.find(Some("1145360"), "Hades", None).is_some());
        assert!(copy.find(Some("1145350"), "Hades II", Some(2025)).is_none());
        // A giveaway of another store has no app id: any copy counts.
        let from_steam = library(Some("1145360"), "Hades", Some(2020));
        assert!(from_steam.find(None, "Hades", None).is_some());
    }

    #[test]
    fn an_edition_holds_the_game_but_not_the_reverse() {
        let has = |mine: &str, store: &str| {
            library(None, mine, None)
                .find(Some("1"), store, Some(2012))
                .is_some()
        };
        assert!(has(
            "Fallout: New Vegas Ultimate Edition",
            "Fallout: New Vegas"
        ));
        assert!(has("Dishonored - Definitive Edition", "Dishonored"));
        assert!(has(
            "Control: The Complete Edition",
            "Control Complete Edition"
        ));
        assert!(has("Batman GOTY", "Batman: Game of the Year Edition"));
        assert!(!has("Dishonored", "Dishonored - Definitive Edition"));
        assert!(!has("Mafia Gold Edition", "Mafia: Definitive Edition"));
        assert!(!has("The Last of Us Remastered", "The Last of Us"));
        assert!(!has("Definitive Edition", ""));
        // The Definitive Edition of Mafia is a remake, eighteen years later.
        let remake = library(None, "Mafia: Definitive Edition", Some(2020));
        assert!(remake.find(Some("40990"), "Mafia", Some(2002)).is_none());
    }
}
