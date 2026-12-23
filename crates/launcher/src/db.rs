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

/// Migrations only add to the database. One that a newer Patina made is no
/// reason to refuse it: after a failed update the version before comes back
/// and must open the same file.
fn migrator() -> sqlx::migrate::Migrator {
    let mut migrator = sqlx::migrate!("./migrations");
    migrator.set_ignore_missing(true);
    migrator
}

pub async fn open(path: &Path) -> Result<SqlitePool, sqlx::Error> {
    let pool = connect(path).await?;
    migrate(pool).await
}

/// Opens the file as it is, whatever version of Patina left it.
pub async fn connect(path: &Path) -> Result<SqlitePool, sqlx::Error> {
    let options = SqliteConnectOptions::from_str(&format!("sqlite://{}", path.display()))?
        .create_if_missing(true)
        .journal_mode(SqliteJournalMode::Wal)
        // With a write-ahead log this never corrupts the file, and spares a
        // disk flush on every write.
        .synchronous(SqliteSynchronous::Normal)
        .foreign_keys(true)
        .busy_timeout(BUSY_TIMEOUT);
    SqlitePoolOptions::new()
        .max_connections(MAX_CONNECTIONS)
        .connect_with(options)
        .await
}

/// Brings the database to this version's layout. Closes it on failure, so the
/// file can be replaced.
pub async fn migrate(pool: SqlitePool) -> Result<SqlitePool, sqlx::Error> {
    if let Err(error) = migrator().run(&pool).await {
        pool.close().await;
        return Err(error.into());
    }
    Ok(pool)
}

/// The newest migration in a library that this version is about to change.
/// None for a new library, and for one that is up to date.
pub async fn schema_to_change(pool: &SqlitePool) -> Result<Option<i64>, sqlx::Error> {
    // sqlx's own table is not in the schema its checked queries know.
    let is_known: i64 =
        sqlx::query_scalar("SELECT count(*) FROM sqlite_master WHERE name = '_sqlx_migrations'")
            .fetch_one(pool)
            .await?;
    if is_known == 0 {
        return Ok(None);
    }
    let applied: Vec<i64> = sqlx::query_scalar("SELECT version FROM _sqlx_migrations")
        .fetch_all(pool)
        .await?;
    let has_pending = migrator()
        .iter()
        .any(|migration| !applied.contains(&migration.version));
    Ok(applied.into_iter().max().filter(|_| has_pending))
}

/// Whether `error` is about what is in the file. A busy or full disk, or one
/// that cannot be read right now, says nothing about the library.
pub fn is_unreadable(error: &sqlx::Error) -> bool {
    use sqlx::migrate::MigrateError;
    /// SQLite's codes for a wrong statement, a damaged file and no database.
    const CONTENT_CODES: [i32; 3] = [1, 11, 26];
    match error {
        sqlx::Error::Database(error) => error
            .code()
            .and_then(|code| code.parse::<i32>().ok())
            // An extended code holds the plain one in its lowest byte.
            .is_some_and(|code| CONTENT_CODES.contains(&(code & 0xff))),
        sqlx::Error::Migrate(error) => match &**error {
            MigrateError::Execute(error) | MigrateError::ExecuteMigration(error, _) => {
                is_unreadable(error)
            }
            MigrateError::VersionMissing(_)
            | MigrateError::VersionMismatch(_)
            | MigrateError::VersionTooOld(..)
            | MigrateError::VersionTooNew(..)
            | MigrateError::Dirty(_) => true,
            _ => false,
        },
        _ => false,
    }
}

/// Writes a copy of the whole database, consistent while Patina uses it.
pub async fn copy_to(pool: &SqlitePool, path: &Path) -> Result<(), sqlx::Error> {
    // The target is a value, but SQLite reads it before the statement runs, so
    // sqlx cannot check this one against the schema.
    sqlx::query("VACUUM INTO ?")
        .bind(path.to_string_lossy().into_owned())
        .execute(pool)
        .await?;
    Ok(())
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

/// A library as an earlier version left it, with migrations up to `newest`.
#[cfg(test)]
pub async fn open_older(path: &Path, newest: i64) -> SqlitePool {
    let mut older = migrator();
    older
        .migrations
        .to_mut()
        .retain(|migration| migration.version <= newest);
    let pool = connect(path).await.expect("database");
    older.run(&pool).await.expect("migrations");
    pool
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
    migrator().run(&pool).await.expect("migrations");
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
    async fn opens_a_database_a_newer_version_changed() {
        let folder = tempfile::tempdir().unwrap();
        let path = folder.path().join("patina.db");
        let pool = open(&path).await.unwrap();
        let profile = create_profile(&pool, "Player").await.unwrap();
        for statement in [
            "CREATE TABLE from_the_future (id INTEGER PRIMARY KEY)",
            "INSERT INTO _sqlx_migrations (version, description, success, checksum, execution_time)
             VALUES (99999, 'from the future', 1, x'00', 0)",
        ] {
            sqlx::query(statement).execute(&pool).await.unwrap();
        }
        pool.close().await;
        let pool = open(&path).await.unwrap();
        assert_eq!(ensure_active_profile(&pool).await.unwrap(), profile);
    }

    #[tokio::test]
    async fn knows_when_it_is_about_to_change_a_library() {
        let folder = tempfile::tempdir().unwrap();
        let path = folder.path().join("patina.db");
        let pool = connect(&path).await.unwrap();
        assert_eq!(schema_to_change(&pool).await.unwrap(), None);
        let pool = migrate(pool).await.unwrap();
        assert_eq!(schema_to_change(&pool).await.unwrap(), None);
        let newest: i64 = sqlx::query_scalar(
            "DELETE FROM _sqlx_migrations
             WHERE version = (SELECT max(version) FROM _sqlx_migrations) RETURNING version",
        )
        .fetch_one(&pool)
        .await
        .unwrap();
        assert_eq!(schema_to_change(&pool).await.unwrap(), Some(newest - 1));
    }

    #[tokio::test]
    async fn tells_a_library_it_cannot_read_from_a_disk_in_trouble() {
        let folder = tempfile::tempdir().unwrap();
        let path = folder.path().join("patina.db");
        std::fs::write(
            &path,
            "not a database, and long enough to be read as one".repeat(40),
        )
        .unwrap();
        assert!(is_unreadable(&open(&path).await.unwrap_err()));
        // A folder in its place cannot be opened, which is no damage.
        let blocked = folder.path().join("blocked.db");
        std::fs::create_dir(&blocked).unwrap();
        assert!(!is_unreadable(&open(&blocked).await.unwrap_err()));
        assert!(!is_unreadable(&sqlx::Error::PoolTimedOut));
        assert!(is_unreadable(
            &sqlx::migrate::MigrateError::VersionMismatch(3).into()
        ));

        let full = open(&folder.path().join("full.db")).await.unwrap();
        // The limit belongs to a connection: the same one must do both.
        let mut connection = full.acquire().await.unwrap();
        for (statement, is_expected) in [
            ("PRAGMA max_page_count = 1", true),
            ("CREATE TABLE filler (content BLOB)", false),
        ] {
            let result = sqlx::query(statement).execute(&mut *connection).await;
            assert_eq!(result.is_ok(), is_expected, "{statement}");
            if let Err(error) = result {
                assert!(!is_unreadable(&error), "{error}");
            }
        }
    }

    #[tokio::test]
    async fn copies_the_library_while_it_is_open() {
        let folder = tempfile::tempdir().unwrap();
        let pool = open(&folder.path().join("patina.db")).await.unwrap();
        let profile = create_profile(&pool, "Player").await.unwrap();
        let copy = folder.path().join("it's a copy.db");
        copy_to(&pool, &copy).await.unwrap();
        let copied = open(&copy).await.unwrap();
        assert_eq!(ensure_active_profile(&copied).await.unwrap(), profile);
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
