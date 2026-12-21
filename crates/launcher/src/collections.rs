//! Collections of the active profile: manual ones list their games, smart
//! ones keep Library filters and are worked out where the Library filters.

use patina_core::game::Store;
use patina_core::platform::Platform;
use serde::{Deserialize, Serialize};
use sqlx::SqlitePool;
use ts_rs::TS;

use crate::db::now_seconds;
use crate::error::{CommandError, CommandResult, ErrorCode};

const MAX_NAME_CHARS: usize = 60;
const MAX_QUERY_CHARS: usize = 200;
const MAX_COLLECTIONS: i64 = 200;

/// The Library filters a smart collection keeps.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize, TS)]
#[ts(export)]
pub struct SmartFilter {
    pub installed: Option<bool>,
    pub store: Option<Store>,
    pub platform: Option<Platform>,
    pub query: Option<String>,
}

impl SmartFilter {
    fn is_valid(&self) -> bool {
        let has_any = self.installed.is_some()
            || self.store.is_some()
            || self.platform.is_some()
            || self
                .query
                .as_deref()
                .is_some_and(|query| !query.trim().is_empty());
        let is_query_valid = self
            .query
            .as_deref()
            .is_none_or(|query| query.chars().count() <= MAX_QUERY_CHARS);
        has_any && is_query_valid
    }
}

#[derive(Debug, Clone, Serialize, TS)]
#[ts(export)]
pub struct Collection {
    pub id: String,
    pub name: String,
    /// Set for a smart collection, whose games follow the filter.
    pub filter: Option<SmartFilter>,
    /// The games of a manual collection, latest added first.
    pub game_ids: Vec<String>,
}

fn clean_name(name: &str) -> CommandResult<String> {
    let name = name.trim();
    if name.is_empty()
        || name.chars().count() > MAX_NAME_CHARS
        || name.chars().any(char::is_control)
    {
        return Err(CommandError::new(
            ErrorCode::InvalidInput,
            "the name is empty or too long",
        ));
    }
    Ok(name.to_owned())
}

fn is_name_taken(error: &sqlx::Error) -> bool {
    error
        .as_database_error()
        .is_some_and(|error| error.is_unique_violation())
}

fn name_taken() -> CommandError {
    CommandError::new(
        ErrorCode::InvalidInput,
        "a collection with this name exists",
    )
}

pub async fn list(pool: &SqlitePool, profile_id: &str) -> CommandResult<Vec<Collection>> {
    let rows = sqlx::query!(
        r#"SELECT id AS "id!", name, filter FROM collections WHERE profile_id = ? ORDER BY name COLLATE NOCASE"#,
        profile_id
    )
    .fetch_all(pool)
    .await?;
    let members = sqlx::query!(
        r#"SELECT m.collection_id, m.game_id FROM collection_games m
           JOIN collections c ON c.id = m.collection_id
           WHERE c.profile_id = ? ORDER BY m.added_at DESC"#,
        profile_id
    )
    .fetch_all(pool)
    .await?;
    Ok(rows
        .into_iter()
        .map(|row| Collection {
            game_ids: members
                .iter()
                .filter(|member| member.collection_id == row.id)
                .map(|member| member.game_id.clone())
                .collect(),
            filter: row
                .filter
                .as_deref()
                .and_then(|filter| serde_json::from_str(filter).ok()),
            id: row.id,
            name: row.name,
        })
        .collect())
}

pub async fn create(
    pool: &SqlitePool,
    profile_id: &str,
    name: &str,
    filter: Option<&SmartFilter>,
) -> CommandResult<String> {
    let name = clean_name(name)?;
    if filter.is_some_and(|filter| !filter.is_valid()) {
        return Err(CommandError::new(
            ErrorCode::InvalidInput,
            "the filter is empty",
        ));
    }
    let count = sqlx::query_scalar!(
        "SELECT count(*) FROM collections WHERE profile_id = ?",
        profile_id
    )
    .fetch_one(pool)
    .await?;
    if count >= MAX_COLLECTIONS {
        return Err(CommandError::new(
            ErrorCode::InvalidInput,
            "too many collections",
        ));
    }
    let id = uuid::Uuid::new_v4().to_string();
    let filter = filter.map(|filter| serde_json::to_string(filter).expect("filters serialize"));
    let now = now_seconds();
    let inserted = sqlx::query!(
        "INSERT INTO collections (id, profile_id, name, filter, created_at) VALUES (?, ?, ?, ?, ?)",
        id,
        profile_id,
        name,
        filter,
        now
    )
    .execute(pool)
    .await;
    match inserted {
        Ok(_) => Ok(id),
        Err(error) if is_name_taken(&error) => Err(name_taken()),
        Err(error) => Err(error.into()),
    }
}

pub async fn rename(
    pool: &SqlitePool,
    profile_id: &str,
    id: &str,
    name: &str,
) -> CommandResult<()> {
    let name = clean_name(name)?;
    let renamed = sqlx::query!(
        "UPDATE collections SET name = ? WHERE id = ? AND profile_id = ?",
        name,
        id,
        profile_id
    )
    .execute(pool)
    .await;
    match renamed {
        Ok(result) if result.rows_affected() == 0 => Err(CommandError::not_found("collection")),
        Ok(_) => Ok(()),
        Err(error) if is_name_taken(&error) => Err(name_taken()),
        Err(error) => Err(error.into()),
    }
}

pub async fn delete(pool: &SqlitePool, profile_id: &str, id: &str) -> CommandResult<()> {
    let result = sqlx::query!(
        "DELETE FROM collections WHERE id = ? AND profile_id = ?",
        id,
        profile_id
    )
    .execute(pool)
    .await?;
    if result.rows_affected() == 0 {
        return Err(CommandError::not_found("collection"));
    }
    Ok(())
}

/// Adds a game to a manual collection of this profile, or takes it out.
pub async fn set_member(
    pool: &SqlitePool,
    profile_id: &str,
    collection_id: &str,
    game_id: &str,
    is_member: bool,
) -> CommandResult<()> {
    let is_manual = sqlx::query_scalar!(
        r#"SELECT filter IS NULL AS "is_manual!: bool" FROM collections WHERE id = ? AND profile_id = ?"#,
        collection_id,
        profile_id
    )
    .fetch_optional(pool)
    .await?
    .ok_or_else(|| CommandError::not_found("collection"))?;
    if !is_manual {
        return Err(CommandError::new(
            ErrorCode::InvalidInput,
            "a smart collection follows its filter",
        ));
    }
    if !is_member {
        sqlx::query!(
            "DELETE FROM collection_games WHERE collection_id = ? AND game_id = ?",
            collection_id,
            game_id
        )
        .execute(pool)
        .await?;
        return Ok(());
    }
    let has_game = sqlx::query_scalar!(
        r#"SELECT count(*) AS "count!: i64" FROM games WHERE id = ?"#,
        game_id
    )
    .fetch_one(pool)
    .await?
        > 0;
    if !has_game {
        return Err(CommandError::not_found("game"));
    }
    let now = now_seconds();
    sqlx::query!(
        "INSERT INTO collection_games (collection_id, game_id, added_at) VALUES (?, ?, ?)
         ON CONFLICT DO NOTHING",
        collection_id,
        game_id,
        now
    )
    .execute(pool)
    .await?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::db::{ensure_active_profile, test_pool};

    async fn game(pool: &SqlitePool, title: &str) -> String {
        let id = uuid::Uuid::new_v4().to_string();
        sqlx::query(
            "INSERT INTO games (id, title, sort_title, platform, merge_key, added_at, updated_at)
             VALUES (?, ?, ?, 'pc', ?, 0, 0)",
        )
        .bind(&id)
        .bind(title)
        .bind(title)
        .bind(format!("{title}|pc"))
        .execute(pool)
        .await
        .unwrap();
        id
    }

    #[tokio::test]
    async fn manual_collections_hold_games_of_their_profile_only() {
        let pool = test_pool().await;
        let profile = ensure_active_profile(&pool).await.unwrap();
        let celeste = game(&pool, "Celeste").await;
        let id = create(&pool, &profile, "  Couch co-op ", None)
            .await
            .unwrap();
        set_member(&pool, &profile, &id, &celeste, true)
            .await
            .unwrap();
        set_member(&pool, &profile, &id, &celeste, true)
            .await
            .unwrap();
        let collections = list(&pool, &profile).await.unwrap();
        assert_eq!(collections.len(), 1);
        assert_eq!(collections[0].name, "Couch co-op");
        assert_eq!(collections[0].game_ids, vec![celeste.clone()]);

        assert!(create(&pool, &profile, "Couch co-op", None).await.is_err());
        let other = "11111111-1111-4111-8111-111111111111";
        assert!(set_member(&pool, other, &id, &celeste, true).await.is_err());
        assert!(delete(&pool, other, &id).await.is_err());
        assert!(rename(&pool, other, &id, "Mine").await.is_err());

        set_member(&pool, &profile, &id, &celeste, false)
            .await
            .unwrap();
        assert!(list(&pool, &profile).await.unwrap()[0].game_ids.is_empty());
        delete(&pool, &profile, &id).await.unwrap();
        assert!(list(&pool, &profile).await.unwrap().is_empty());
    }

    #[tokio::test]
    async fn smart_collections_keep_a_filter_and_no_games() {
        let pool = test_pool().await;
        let profile = ensure_active_profile(&pool).await.unwrap();
        let celeste = game(&pool, "Celeste").await;
        assert!(
            create(&pool, &profile, "Nothing", Some(&SmartFilter::default()))
                .await
                .is_err()
        );
        let filter = SmartFilter {
            installed: Some(true),
            platform: Some(Platform::Ps2),
            ..SmartFilter::default()
        };
        let id = create(&pool, &profile, "PS2 ready", Some(&filter))
            .await
            .unwrap();
        assert!(
            set_member(&pool, &profile, &id, &celeste, true)
                .await
                .is_err()
        );
        assert_eq!(list(&pool, &profile).await.unwrap()[0].filter, Some(filter));
    }
}
