//! Metadata edits: a game's name, tags and art, changed by the user. The
//! edited value goes into `games`, so every screen shows it; `game_edits`
//! keeps the value it replaced, so the edit can be undone, and keeps
//! metadata refreshes from filling the field again.

use std::io::Read;
use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};
use sqlx::SqlitePool;
use ts_rs::TS;

use crate::db::now_seconds;
use crate::error::{CommandError, CommandResult, ErrorCode};
use crate::library::sort_title;

const MAX_TITLE_CHARS: usize = 200;
const MAX_TAGS: usize = 40;
const MAX_TAG_CHARS: usize = 40;
const MAX_ART_BYTES: u64 = 25 * 1024 * 1024;
/// Under the data folder, which the asset protocol serves.
const CUSTOM_ART_DIR: &str = "art/custom";

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "snake_case")]
#[ts(export)]
pub enum EditedField {
    Title,
    Tags,
    Cover,
    Hero,
    Logo,
}

impl EditedField {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Title => "title",
            Self::Tags => "tags",
            Self::Cover => "cover",
            Self::Hero => "hero",
            Self::Logo => "logo",
        }
    }

    fn parse(text: &str) -> Option<Self> {
        [Self::Title, Self::Tags, Self::Cover, Self::Hero, Self::Logo]
            .into_iter()
            .find(|field| field.as_str() == text)
    }

    fn is_art(self) -> bool {
        matches!(self, Self::Cover | Self::Hero | Self::Logo)
    }
}

/// The fields of a game the user changed.
pub async fn edited_fields(pool: &SqlitePool, game_id: &str) -> CommandResult<Vec<EditedField>> {
    let rows = sqlx::query_scalar!(
        "SELECT field FROM game_edits WHERE game_id = ? ORDER BY field",
        game_id
    )
    .fetch_all(pool)
    .await?;
    Ok(rows
        .iter()
        .filter_map(|field| EditedField::parse(field))
        .collect())
}

pub fn clean_title(title: &str) -> CommandResult<String> {
    let title = title.trim();
    if title.is_empty()
        || title.chars().count() > MAX_TITLE_CHARS
        || title.chars().any(char::is_control)
    {
        return Err(CommandError::new(
            ErrorCode::InvalidInput,
            "the name is empty or too long",
        ));
    }
    Ok(title.to_owned())
}

/// Trimmed, without empty or repeated tags (case ignored).
pub fn clean_tags(tags: &[String]) -> CommandResult<Vec<String>> {
    let mut cleaned: Vec<String> = Vec::new();
    for tag in tags {
        let tag = tag.trim();
        if tag.is_empty() {
            continue;
        }
        if tag.chars().count() > MAX_TAG_CHARS || tag.chars().any(char::is_control) {
            return Err(CommandError::new(
                ErrorCode::InvalidInput,
                "a tag is too long",
            ));
        }
        if !cleaned.iter().any(|kept| kept.eq_ignore_ascii_case(tag)) {
            cleaned.push(tag.to_owned());
        }
    }
    if cleaned.len() > MAX_TAGS {
        return Err(CommandError::new(ErrorCode::InvalidInput, "too many tags"));
    }
    Ok(cleaned)
}

/// The stored value of a field, as `game_edits.original` keeps it.
async fn current_value(
    pool: &SqlitePool,
    game_id: &str,
    field: EditedField,
) -> CommandResult<Option<String>> {
    let row = sqlx::query!(
        "SELECT title, tags, cover_path, hero_path, logo_path FROM games WHERE id = ?",
        game_id
    )
    .fetch_optional(pool)
    .await?
    .ok_or_else(|| CommandError::not_found("game"))?;
    Ok(match field {
        EditedField::Title => Some(row.title),
        EditedField::Tags => Some(row.tags),
        EditedField::Cover => row.cover_path,
        EditedField::Hero => row.hero_path,
        EditedField::Logo => row.logo_path,
    })
}

async fn write_value(
    transaction: &mut sqlx::SqliteConnection,
    game_id: &str,
    field: EditedField,
    value: Option<&str>,
) -> CommandResult<()> {
    let now = now_seconds();
    match field {
        EditedField::Title => {
            let title = value.unwrap_or_default();
            let sort = sort_title(title);
            sqlx::query!(
                "UPDATE games SET title = ?, sort_title = ?, updated_at = ? WHERE id = ?",
                title,
                sort,
                now,
                game_id
            )
            .execute(&mut *transaction)
            .await?;
        }
        EditedField::Tags => {
            let tags = value.unwrap_or("[]");
            sqlx::query!(
                "UPDATE games SET tags = ?, updated_at = ? WHERE id = ?",
                tags,
                now,
                game_id
            )
            .execute(&mut *transaction)
            .await?;
        }
        EditedField::Cover => {
            sqlx::query!(
                "UPDATE games SET cover_path = ?, updated_at = ? WHERE id = ?",
                value,
                now,
                game_id
            )
            .execute(&mut *transaction)
            .await?;
        }
        EditedField::Hero => {
            sqlx::query!(
                "UPDATE games SET hero_path = ?, updated_at = ? WHERE id = ?",
                value,
                now,
                game_id
            )
            .execute(&mut *transaction)
            .await?;
        }
        EditedField::Logo => {
            sqlx::query!(
                "UPDATE games SET logo_path = ?, updated_at = ? WHERE id = ?",
                value,
                now,
                game_id
            )
            .execute(&mut *transaction)
            .await?;
        }
    }
    Ok(())
}

/// Sets a field, keeping the value from before the first edit. Returns the
/// value this edit replaced, so a replaced custom image can be removed.
pub async fn set_field(
    pool: &SqlitePool,
    game_id: &str,
    field: EditedField,
    value: Option<&str>,
) -> CommandResult<Option<String>> {
    let replaced = current_value(pool, game_id, field).await?;
    let now = now_seconds();
    let name = field.as_str();
    let mut transaction = pool.begin().await?;
    // The first edit keeps the original; later edits leave it.
    sqlx::query!(
        "INSERT INTO game_edits (game_id, field, original, edited_at) VALUES (?, ?, ?, ?)
         ON CONFLICT (game_id, field) DO UPDATE SET edited_at = excluded.edited_at",
        game_id,
        name,
        replaced,
        now
    )
    .execute(&mut *transaction)
    .await?;
    write_value(&mut transaction, game_id, field, value).await?;
    transaction.commit().await?;
    Ok(replaced)
}

/// Puts back the value from before the edits. Returns the edited value it
/// replaced. `None` when the field was not edited.
pub async fn reset_field(
    pool: &SqlitePool,
    game_id: &str,
    field: EditedField,
) -> CommandResult<Option<String>> {
    let name = field.as_str();
    let Some(edit) = sqlx::query!(
        "SELECT original FROM game_edits WHERE game_id = ? AND field = ?",
        game_id,
        name
    )
    .fetch_optional(pool)
    .await?
    else {
        return Ok(None);
    };
    let edited = current_value(pool, game_id, field).await?;
    let mut transaction = pool.begin().await?;
    write_value(&mut transaction, game_id, field, edit.original.as_deref()).await?;
    sqlx::query!(
        "DELETE FROM game_edits WHERE game_id = ? AND field = ?",
        game_id,
        name
    )
    .execute(&mut *transaction)
    .await?;
    transaction.commit().await?;
    Ok(edited)
}

/// The file type of an image from its first bytes; the extension is not trusted.
fn image_extension(header: &[u8]) -> Option<&'static str> {
    if header.starts_with(b"\x89PNG\r\n\x1a\n") {
        Some("png")
    } else if header.starts_with(&[0xff, 0xd8, 0xff]) {
        Some("jpg")
    } else if header.len() >= 12 && &header[..4] == b"RIFF" && &header[8..12] == b"WEBP" {
        Some("webp")
    } else {
        None
    }
}

fn custom_art_dir(data_dir: &Path, game_id: &str) -> PathBuf {
    data_dir.join(CUSTOM_ART_DIR).join(game_id)
}

/// Copies a picked image into the data folder. Blocking.
pub fn copy_art(
    data_dir: &Path,
    game_id: &str,
    field: EditedField,
    source: &Path,
) -> CommandResult<PathBuf> {
    if !field.is_art() || uuid::Uuid::try_parse(game_id).is_err() {
        return Err(CommandError::new(
            ErrorCode::InvalidInput,
            "not an image field",
        ));
    }
    let wrong_file = || {
        CommandError::new(
            ErrorCode::WrongFile,
            "pick a PNG, JPEG or WebP image of 25 MB or less",
        )
    };
    let metadata = std::fs::metadata(source)?;
    if !metadata.is_file() || metadata.len() == 0 || metadata.len() > MAX_ART_BYTES {
        return Err(wrong_file());
    }
    let mut file = std::fs::File::open(source)?;
    let mut header = [0_u8; 12];
    let read = file.read(&mut header)?;
    let extension = image_extension(&header[..read]).ok_or_else(wrong_file)?;
    let folder = custom_art_dir(data_dir, game_id);
    std::fs::create_dir_all(&folder)?;
    // A new name each time, so the webview does not show a cached image.
    let destination = folder.join(format!("{}-{}.{extension}", field.as_str(), now_seconds()));
    std::fs::copy(source, &destination)?;
    Ok(destination)
}

/// Removes an image this module copied, never anything else. Blocking.
pub fn remove_custom_art(data_dir: &Path, game_id: &str, path: Option<&str>) {
    let Some(path) = path.map(Path::new) else {
        return;
    };
    let folder = custom_art_dir(data_dir, game_id);
    if path.parent() != Some(folder.as_path()) {
        return;
    }
    if let Err(error) = std::fs::remove_file(path)
        && error.kind() != std::io::ErrorKind::NotFound
    {
        tracing::warn!(%error, "could not remove a replaced custom image");
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::db::test_pool;

    async fn game(pool: &SqlitePool) -> String {
        let id = uuid::Uuid::new_v4().to_string();
        sqlx::query(
            "INSERT INTO games (id, title, sort_title, platform, merge_key, tags, cover_path, added_at, updated_at)
             VALUES (?, 'The Witness', 'witness', 'pc', 'witness|pc', '[\"Puzzle\"]', '/art/cover.jpg', 0, 0)",
        )
        .bind(&id)
        .execute(pool)
        .await
        .unwrap();
        id
    }

    #[tokio::test]
    async fn an_edit_keeps_the_first_original_and_resets_to_it() {
        let pool = test_pool().await;
        let id = game(&pool).await;
        set_field(&pool, &id, EditedField::Title, Some("Witness"))
            .await
            .unwrap();
        set_field(&pool, &id, EditedField::Title, Some("La Witness"))
            .await
            .unwrap();
        let row = sqlx::query!("SELECT title, sort_title FROM games WHERE id = ?", id)
            .fetch_one(&pool)
            .await
            .unwrap();
        assert_eq!(row.title, "La Witness");
        assert_eq!(row.sort_title, sort_title("La Witness"));
        assert_eq!(
            edited_fields(&pool, &id).await.unwrap(),
            vec![EditedField::Title]
        );

        let replaced = reset_field(&pool, &id, EditedField::Title).await.unwrap();
        assert_eq!(replaced.as_deref(), Some("La Witness"));
        let title = sqlx::query_scalar!("SELECT title FROM games WHERE id = ?", id)
            .fetch_one(&pool)
            .await
            .unwrap();
        assert_eq!(title, "The Witness");
        assert!(edited_fields(&pool, &id).await.unwrap().is_empty());
        assert_eq!(
            reset_field(&pool, &id, EditedField::Title).await.unwrap(),
            None
        );
    }

    #[tokio::test]
    async fn emptied_tags_stay_empty_after_a_metadata_fill() {
        let pool = test_pool().await;
        let id = game(&pool).await;
        set_field(&pool, &id, EditedField::Tags, Some("[]"))
            .await
            .unwrap();
        // The fill the scan and metadata refresh run.
        sqlx::query(
            "UPDATE games SET tags = CASE WHEN tags = '[]' AND 1 AND NOT EXISTS (SELECT 1 FROM game_edits e WHERE e.game_id = games.id AND e.field = 'tags') THEN '[\"Filled\"]' ELSE tags END WHERE id = ?",
        )
        .bind(&id)
        .execute(&pool)
        .await
        .unwrap();
        let tags = sqlx::query_scalar!("SELECT tags FROM games WHERE id = ?", id)
            .fetch_one(&pool)
            .await
            .unwrap();
        assert_eq!(tags, "[]");
    }

    #[test]
    fn cleans_tags_and_titles() {
        let tags = clean_tags(&[
            " Co-op ".into(),
            "co-op".into(),
            String::new(),
            "Retro".into(),
        ])
        .unwrap();
        assert_eq!(tags, vec!["Co-op", "Retro"]);
        assert!(clean_tags(&["x".repeat(41)]).is_err());
        assert!(clean_title("  ").is_err());
        assert!(clean_title("Bad\u{7}name").is_err());
        assert_eq!(clean_title("  Celeste ").unwrap(), "Celeste");
    }

    #[test]
    fn art_must_be_an_image_and_stays_in_its_folder() {
        let data = tempfile::tempdir().unwrap();
        let id = uuid::Uuid::new_v4().to_string();
        let fake = data.path().join("cover.png");
        std::fs::write(&fake, b"#!/bin/sh\necho no").unwrap();
        assert!(copy_art(data.path(), &id, EditedField::Cover, &fake).is_err());

        let png = data.path().join("real.png");
        std::fs::write(&png, b"\x89PNG\r\n\x1a\n rest of the image").unwrap();
        let copied = copy_art(data.path(), &id, EditedField::Cover, &png).unwrap();
        assert_eq!(copied.extension().unwrap(), "png");
        assert!(copied.starts_with(custom_art_dir(data.path(), &id)));
        assert!(copy_art(data.path(), "../../etc", EditedField::Cover, &png).is_err());

        // Only files in the game's own folder are ever removed.
        remove_custom_art(data.path(), &id, Some(png.to_str().unwrap()));
        assert!(png.exists());
        remove_custom_art(data.path(), &id, Some(copied.to_str().unwrap()));
        assert!(!copied.exists());
    }
}
