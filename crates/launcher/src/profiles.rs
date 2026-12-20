//! Profiles with age limits (section 8.4). A child profile cannot change
//! profiles or limits, and switching from it into a profile with a PIN asks
//! for that PIN.

use std::time::{Duration, Instant};

use argon2::Argon2;
use argon2::password_hash::phc::PasswordHash;
use argon2::password_hash::{PasswordHasher, PasswordVerifier};
use serde::Deserialize;
use sqlx::SqlitePool;
use ts_rs::TS;

use crate::error::{CommandError, CommandResult, ErrorCode};
use crate::model::Profile;
use crate::state::AppState;

const MAX_PROFILE_NAME_LENGTH: usize = 40;
const PIN_LENGTHS: std::ops::RangeInclusive<usize> = 4..=8;
const MAX_WRONG_PINS: u32 = 5;
const PIN_LOCKOUT: Duration = Duration::from_secs(30);
/// PEGI ages a profile can be limited to.
pub const AGE_LIMITS: &[i32] = &[3, 7, 12, 16, 18];

/// Wrong PIN attempts, kept in memory: a restart clears them, which is fine
/// for a launcher on the family PC.
#[derive(Debug, Default)]
pub struct PinAttempts {
    wrong: u32,
    locked_until: Option<Instant>,
}

#[derive(Debug, Clone, Deserialize, TS)]
#[ts(export)]
pub struct ProfileLimits {
    pub age_limit: Option<i32>,
    pub is_child: bool,
}

pub fn validate_name(name: &str) -> CommandResult<String> {
    let name = name.trim();
    if name.is_empty() || name.chars().count() > MAX_PROFILE_NAME_LENGTH {
        return Err(CommandError::new(
            ErrorCode::InvalidInput,
            "profile names have 1 to 40 characters",
        ));
    }
    Ok(name.to_owned())
}

pub async fn list(pool: &SqlitePool) -> CommandResult<Vec<Profile>> {
    let rows = sqlx::query!(
        r#"SELECT id AS "id!", name, age_limit AS "age_limit: i32", is_child AS "is_child: bool", pin_hash
           FROM profiles ORDER BY created_at"#
    )
    .fetch_all(pool)
    .await?;
    Ok(rows
        .into_iter()
        .map(|row| Profile {
            id: row.id,
            name: row.name,
            age_limit: row.age_limit,
            is_child: row.is_child,
            has_pin: row.pin_hash.is_some(),
        })
        .collect())
}

async fn is_child(pool: &SqlitePool, profile_id: &str) -> CommandResult<bool> {
    Ok(sqlx::query_scalar!(
        r#"SELECT is_child AS "is_child: bool" FROM profiles WHERE id = ?"#,
        profile_id
    )
    .fetch_optional(pool)
    .await?
    .unwrap_or(false))
}

/// Refuses profile management while a child profile is active.
pub async fn ensure_not_child(state: &AppState) -> CommandResult<()> {
    if is_child(&state.pool, &state.profile_id()).await? {
        return Err(CommandError::new(
            ErrorCode::ProfileLocked,
            "a child profile cannot change profiles",
        ));
    }
    Ok(())
}

pub async fn set_limits(
    state: &AppState,
    profile_id: &str,
    limits: ProfileLimits,
) -> CommandResult<()> {
    ensure_not_child(state).await?;
    if limits
        .age_limit
        .is_some_and(|age| !AGE_LIMITS.contains(&age))
    {
        return Err(CommandError::new(
            ErrorCode::InvalidInput,
            "unknown age limit",
        ));
    }
    if limits.is_child && profile_id == state.profile_id() {
        // Otherwise the active profile would lock itself with no way back.
        return Err(CommandError::new(
            ErrorCode::InvalidInput,
            "switch to another profile before making this one a child profile",
        ));
    }
    let updated = sqlx::query!(
        "UPDATE profiles SET age_limit = ?, is_child = ? WHERE id = ?",
        limits.age_limit,
        limits.is_child,
        profile_id
    )
    .execute(&state.pool)
    .await?;
    if updated.rows_affected() == 0 {
        return Err(CommandError::not_found("profile"));
    }
    Ok(())
}

fn validate_pin(pin: &str) -> CommandResult<()> {
    let is_valid =
        PIN_LENGTHS.contains(&pin.len()) && pin.chars().all(|character| character.is_ascii_digit());
    if !is_valid {
        return Err(CommandError::new(
            ErrorCode::InvalidInput,
            "a PIN has 4 to 8 digits",
        ));
    }
    Ok(())
}

/// Blocking: Argon2 is deliberately slow.
fn hash_pin(pin: &str) -> CommandResult<String> {
    Argon2::default()
        .hash_password(pin.as_bytes())
        .map(|hash| hash.to_string())
        .map_err(|error| CommandError::new(ErrorCode::Internal, error.to_string()))
}

/// Blocking: Argon2 is deliberately slow.
fn is_pin_correct(pin: &str, stored: &str) -> bool {
    PasswordHash::new(stored).is_ok_and(|hash| {
        Argon2::default()
            .verify_password(pin.as_bytes(), &hash)
            .is_ok()
    })
}

pub async fn set_pin(state: &AppState, profile_id: &str, pin: Option<String>) -> CommandResult<()> {
    ensure_not_child(state).await?;
    if is_child(&state.pool, profile_id).await? {
        return Err(CommandError::new(
            ErrorCode::InvalidInput,
            "child profiles have no PIN",
        ));
    }
    let pin_hash = match pin {
        Some(pin) => {
            validate_pin(&pin)?;
            Some(tokio::task::spawn_blocking(move || hash_pin(&pin)).await??)
        }
        None => None,
    };
    let updated = sqlx::query!(
        "UPDATE profiles SET pin_hash = ? WHERE id = ?",
        pin_hash,
        profile_id
    )
    .execute(&state.pool)
    .await?;
    if updated.rows_affected() == 0 {
        return Err(CommandError::not_found("profile"));
    }
    Ok(())
}

/// Checks the PIN a child profile must give to switch into `target`.
pub async fn authorize_switch(
    state: &AppState,
    target: &str,
    pin: Option<String>,
) -> CommandResult<()> {
    if !is_child(&state.pool, &state.profile_id()).await? {
        return Ok(());
    }
    let stored = sqlx::query_scalar!("SELECT pin_hash FROM profiles WHERE id = ?", target)
        .fetch_optional(&state.pool)
        .await?
        .ok_or_else(|| CommandError::not_found("profile"))?;
    let Some(stored) = stored else {
        return Ok(());
    };
    {
        let attempts = state
            .pin_attempts
            .lock()
            .expect("pin lock is never poisoned");
        if attempts
            .locked_until
            .is_some_and(|until| Instant::now() < until)
        {
            return Err(CommandError::new(
                ErrorCode::TooManyAttempts,
                "too many wrong PINs",
            ));
        }
    }
    let pin = pin.unwrap_or_default();
    let is_correct = tokio::task::spawn_blocking(move || is_pin_correct(&pin, &stored)).await?;
    let mut attempts = state
        .pin_attempts
        .lock()
        .expect("pin lock is never poisoned");
    if is_correct {
        *attempts = PinAttempts::default();
        return Ok(());
    }
    attempts.wrong += 1;
    if attempts.wrong >= MAX_WRONG_PINS {
        attempts.wrong = 0;
        attempts.locked_until = Some(Instant::now() + PIN_LOCKOUT);
        return Err(CommandError::new(
            ErrorCode::TooManyAttempts,
            "too many wrong PINs",
        ));
    }
    Err(CommandError::new(ErrorCode::WrongPin, "wrong PIN"))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn pins_are_four_to_eight_digits() {
        assert!(validate_pin("1234").is_ok());
        assert!(validate_pin("12345678").is_ok());
        assert!(validate_pin("123").is_err());
        assert!(validate_pin("12a4").is_err());
        assert!(validate_pin("123456789").is_err());
    }

    #[test]
    fn a_hashed_pin_verifies_and_rejects() {
        let stored = hash_pin("2468").expect("hash");
        assert!(stored.starts_with("$argon2id$"));
        assert!(!stored.contains("2468"));
        assert!(is_pin_correct("2468", &stored));
        assert!(!is_pin_correct("1357", &stored));
        assert!(!is_pin_correct("2468", "not a hash"));
    }
}
