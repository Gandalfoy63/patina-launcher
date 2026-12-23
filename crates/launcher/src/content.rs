//! The content filter (section 8.4): adult games and games above a profile's
//! age limit are hidden everywhere, in the library, search and Discover.

use sqlx::SqlitePool;

use crate::error::CommandResult;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ContentFilter {
    hides_adult: bool,
    age_limit: Option<i64>,
    /// Child profiles also skip store games with no rating at all.
    hides_unrated_store_games: bool,
}

impl ContentFilter {
    pub fn new(hides_adult: bool, age_limit: Option<i64>, is_child: bool) -> Self {
        Self {
            // A child profile never sees adult games, whatever the setting says.
            hides_adult: hides_adult || is_child,
            age_limit,
            hides_unrated_store_games: is_child,
        }
    }

    pub async fn for_profile(pool: &SqlitePool, profile_id: &str) -> CommandResult<Self> {
        let settings = crate::db::load_settings(pool).await?;
        let profile = sqlx::query!(
            r#"SELECT age_limit AS "age_limit: i64", is_child AS "is_child: bool" FROM profiles WHERE id = ?"#,
            profile_id
        )
        .fetch_optional(pool)
        .await?;
        let (age_limit, is_child) =
            profile.map_or((None, false), |row| (row.age_limit, row.is_child));
        Ok(Self::new(settings.hide_adult_content, age_limit, is_child))
    }

    /// Whether a rating can hide a game from this profile.
    pub fn has_age_limit(&self) -> bool {
        self.age_limit.is_some() || self.hides_unrated_store_games
    }

    /// For games in the library: the user added them, so unrated ones stay.
    pub fn allows_owned(&self, is_adult: bool, age_rating: Option<i64>) -> bool {
        if self.hides_adult && is_adult {
            return false;
        }
        match (self.age_limit, age_rating) {
            (Some(limit), Some(rating)) => rating <= limit,
            _ => true,
        }
    }

    /// For store games in Discover.
    pub fn allows_store_game(&self, is_adult: bool, age_rating: Option<i64>) -> bool {
        if age_rating.is_none() && self.hides_unrated_store_games {
            return false;
        }
        self.allows_owned(is_adult, age_rating)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn hides_adult_games_when_asked() {
        let filter = ContentFilter::new(true, None, false);
        assert!(!filter.allows_owned(true, None));
        assert!(filter.allows_owned(false, Some(18)));
        assert!(ContentFilter::new(false, None, false).allows_owned(true, None));
    }

    #[test]
    fn an_age_limit_hides_higher_ratings() {
        let filter = ContentFilter::new(false, Some(12), false);
        assert!(filter.allows_owned(false, Some(12)));
        assert!(!filter.allows_owned(false, Some(16)));
        assert!(filter.allows_owned(false, None), "unrated owned games stay");
    }

    #[test]
    fn a_child_profile_is_stricter() {
        let filter = ContentFilter::new(false, Some(12), true);
        assert!(
            !filter.allows_owned(true, Some(3)),
            "adult games hide even with the setting off"
        );
        assert!(
            !filter.allows_store_game(false, None),
            "unrated store games hide"
        );
        assert!(filter.allows_owned(false, None));
        assert!(filter.allows_store_game(false, Some(7)));
    }
}
