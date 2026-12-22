//! The launcher's SQLite database: connection, migrations, profiles, settings.

use std::path::Path;
use std::str::FromStr;
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use sqlx::SqlitePool;
use sqlx::sqlite::{SqliteConnectOptions, SqliteJournalMode, SqlitePoolOptions, SqliteSynchronous};

use crate::settings::Settings;

const MAX_CONNECTIONS: u32 = 4;
const BUSY_TIMEOUT: Duration = Duration::from_secs(5);
const SETTINGS_KEY: &str = "launcher";
const ACTIVE_PROFILE_KEY: &str = "active_profile_id";
const FALLBACK_PROFILE_NAME: &str = "Player";

pub static MIGRATOR: sqlx::migrate::Migrator = sqlx::migrate!("./migrations");

pub async fn open(path: &Path) -> Result<SqlitePool, sqlx::Error> {
    let options = SqliteConnectOptions::from_str(&format!("sqlite://{}", path.display()))?
        .create_if_missing(true)
        .journal_mode(SqliteJournalMode::Wal)
        // With a write-ahead log this never corrupts the file, and spares a
        // disk flush on every write.
        .synchronous(SqliteSynchronous::Normal)
        .foreign_keys(true)
        .busy_timeout(BUSY_TIMEOUT);
    let pool = SqlitePoolOptions::new()
        .max_connections(MAX_CONNECTIONS)
        .connect_with(options)
        .await?;
    MIGRATOR.run(&pool).await?;
    Ok(pool)
}

pub fn now_seconds() -> i64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|elapsed| i64::try_from(elapsed.as_secs()).unwrap_or(i64::MAX))
        .unwrap_or(0)
}

pub async fn load_settings(pool: &SqlitePool) -> Result<Settings, sqlx::Error> {
    let value = sqlx::query_scalar!("SELECT value FROM settings WHERE key = ?", SETTINGS_KEY)
        .fetch_optional(pool)
        .await?;
    Ok(value
        .and_then(|json| {
            serde_json::from_str(&json)
                .map_err(|error| tracing::warn!(%error, "settings reset to defaults"))
                .ok()
        })
        .unwrap_or_default())
}

pub async fn save_settings(pool: &SqlitePool, settings: &Settings) -> Result<(), sqlx::Error> {
    let json = serde_json::to_string(settings).expect("settings always serialize");
    sqlx::query!(
        "INSERT INTO settings (key, value) VALUES (?, ?) ON CONFLICT (key) DO UPDATE SET value = excluded.value",
        SETTINGS_KEY,
        json
    )
    .execute(pool)
    .await?;
    Ok(())
}

/// Returns the active profile, creating a first one named after the OS user.
pub async fn ensure_active_profile(pool: &SqlitePool) -> Result<String, sqlx::Error> {
    let active = sqlx::query_scalar!(
        "SELECT p.id FROM settings s JOIN profiles p ON p.id = s.value WHERE s.key = ?",
        ACTIVE_PROFILE_KEY
    )
    .fetch_optional(pool)
    .await?;
    if let Some(id) = active {
        return Ok(id);
    }

    let first = sqlx::query_scalar!("SELECT id FROM profiles ORDER BY created_at LIMIT 1")
        .fetch_optional(pool)
        .await?;
    let id = match first {
        Some(id) => id,
        None => create_profile(pool, &default_profile_name()).await?,
    };
    set_active_profile(pool, &id).await?;
    Ok(id)
}

pub async fn create_profile(pool: &SqlitePool, name: &str) -> Result<String, sqlx::Error> {
    let id = uuid::Uuid::new_v4().to_string();
    let now = now_seconds();
    sqlx::query!(
        "INSERT INTO profiles (id, name, created_at) VALUES (?, ?, ?)",
        id,
        name,
        now
    )
    .execute(pool)
    .await?;
    Ok(id)
}

pub async fn set_active_profile(pool: &SqlitePool, profile_id: &str) -> Result<(), sqlx::Error> {
    sqlx::query!(
        "INSERT INTO settings (key, value) VALUES (?, ?) ON CONFLICT (key) DO UPDATE SET value = excluded.value",
        ACTIVE_PROFILE_KEY,
        profile_id
    )
    .execute(pool)
    .await?;
    Ok(())
}

fn default_profile_name() -> String {
    ["USER", "USERNAME"]
        .iter()
        .find_map(|name| std::env::var(name).ok())
        .filter(|name| !name.trim().is_empty())
        .map(|name| {
            let mut characters = name.chars();
            characters
                .next()
                .map(|first| first.to_uppercase().chain(characters).collect())
                .unwrap_or(name)
        })
        .unwrap_or_else(|| FALLBACK_PROFILE_NAME.to_owned())
}

#[cfg(test)]
pub async fn test_pool() -> SqlitePool {
    let options = SqliteConnectOptions::from_str("sqlite::memory:")
        .expect("memory url")
        .foreign_keys(true);
    let pool = SqlitePoolOptions::new()
        .max_connections(1)
        .connect_with(options)
        .await
        .expect("memory database");
    MIGRATOR.run(&pool).await.expect("migrations");
    pool
}

#[cfg(test)]
mod tests {
    use super::*;

    #[tokio::test]
    async fn creates_one_profile_and_keeps_it_active() {
        let pool = test_pool().await;
        let first = ensure_active_profile(&pool).await.expect("profile");
        let second = ensure_active_profile(&pool).await.expect("profile");
        assert_eq!(first, second);
        let count = sqlx::query_scalar!("SELECT count(*) FROM profiles")
            .fetch_one(&pool)
            .await
            .expect("count");
        assert_eq!(count, 1);
    }

    #[tokio::test]
    async fn settings_round_trip() {
        let pool = test_pool().await;
        assert_eq!(
            load_settings(&pool).await.expect("load"),
            Settings::default()
        );
        let settings = Settings {
            is_onboarded: true,
            ..Settings::default()
        };
        save_settings(&pool, &settings).await.expect("save");
        assert_eq!(load_settings(&pool).await.expect("load"), settings);
    }
}
