//! Theme files: CSS with `--color-<token>: <colour>;` lines, applied over
//! the chosen base theme. Only Patina's semantic colour tokens are kept, and
//! only values that read as one colour, so a theme can never inject CSS.

use std::collections::BTreeMap;
use std::path::Path;

use serde::Serialize;
use sqlx::SqlitePool;
use ts_rs::TS;

use crate::db::now_seconds;
use crate::error::{CommandError, CommandResult, ErrorCode};

const MAX_THEME_BYTES: u64 = 16 * 1024;
const MAX_NAME_CHARS: usize = 60;
const MAX_VALUE_CHARS: usize = 64;
const MAX_THEMES: i64 = 50;
const COLOR_FUNCTIONS: [&str; 7] = ["oklch", "oklab", "lch", "lab", "rgb", "rgba", "hsl"];

/// The semantic colours of `shared/packages/ui/src/tokens.css` a theme may set.
pub const THEME_TOKENS: [&str; 21] = [
    "canvas",
    "surface",
    "surface-raised",
    "surface-hover",
    "border",
    "border-strong",
    "fg",
    "fg-muted",
    "fg-subtle",
    "accent",
    "accent-hover",
    "accent-pressed",
    "on-accent",
    "focus",
    "play",
    "play-hover",
    "play-pressed",
    "on-play",
    "success",
    "warning",
    "danger",
];

#[derive(Debug, Clone, Serialize, TS)]
#[ts(export)]
pub struct Theme {
    pub id: String,
    pub name: String,
    /// Token name (as in `THEME_TOKENS`) to colour.
    pub tokens: BTreeMap<String, String>,
}

fn is_hex_color(value: &str) -> bool {
    let Some(digits) = value.strip_prefix('#') else {
        return false;
    };
    matches!(digits.len(), 3 | 4 | 6 | 8) && digits.chars().all(|digit| digit.is_ascii_hexdigit())
}

/// `oklch(0.7 0.1 240)`, `rgb(10 20 30 / 0.5)` and the like: a colour
/// function around numbers, units and separators only.
fn is_function_color(value: &str) -> bool {
    let Some((name, rest)) = value.split_once('(') else {
        return false;
    };
    let Some(arguments) = rest.strip_suffix(')') else {
        return false;
    };
    COLOR_FUNCTIONS.contains(&name.to_ascii_lowercase().as_str())
        && !arguments.trim().is_empty()
        && arguments
            .chars()
            .all(|c| c.is_ascii_digit() || " .,%/+-".contains(c) || "degturnrad".contains(c))
}

pub fn is_color(value: &str) -> bool {
    value.len() <= MAX_VALUE_CHARS && (is_hex_color(value) || is_function_color(value))
}

fn strip_comments(text: &str) -> String {
    let mut kept = String::with_capacity(text.len());
    let mut rest = text;
    while let Some(start) = rest.find("/*") {
        kept.push_str(&rest[..start]);
        rest = rest[start + 2..]
            .split_once("*/")
            .map_or("", |(_, after)| after);
    }
    kept.push_str(rest);
    kept
}

/// The tokens a theme file sets. Unknown tokens and anything that is not a
/// plain colour make the whole file invalid, so a typo is not silently lost.
pub fn parse_theme(text: &str) -> CommandResult<BTreeMap<String, String>> {
    let invalid = |detail: &str| CommandError::new(ErrorCode::WrongFile, detail.to_owned());
    let mut tokens = BTreeMap::new();
    for declaration in strip_comments(text).split([';', '{', '}']) {
        let declaration = declaration.trim();
        let Some(rest) = declaration.strip_prefix("--color-") else {
            continue;
        };
        let (name, value) = rest
            .split_once(':')
            .ok_or_else(|| invalid("a colour line has no value"))?;
        let (name, value) = (name.trim(), value.trim());
        if !THEME_TOKENS.contains(&name) {
            return Err(invalid("the theme sets a colour Patina does not have"));
        }
        if !is_color(value) {
            return Err(invalid("a value is not a colour"));
        }
        tokens.insert(name.to_owned(), value.to_owned());
    }
    if tokens.is_empty() {
        return Err(invalid("the file sets no Patina colours"));
    }
    Ok(tokens)
}

fn theme_name(path: &Path) -> String {
    let stem = path
        .file_stem()
        .map(|stem| stem.to_string_lossy().replace(['-', '_'], " "))
        // A hidden file (".css") has no name of its own.
        .filter(|stem| !stem.starts_with('.'))
        .unwrap_or_default();
    let name: String = stem
        .trim()
        .chars()
        .filter(|c| !c.is_control())
        .take(MAX_NAME_CHARS)
        .collect();
    if name.is_empty() {
        "Theme".to_owned()
    } else {
        name
    }
}

pub async fn list(pool: &SqlitePool) -> CommandResult<Vec<Theme>> {
    let rows = sqlx::query!(
        r#"SELECT id AS "id!", name, tokens FROM themes ORDER BY name COLLATE NOCASE"#
    )
    .fetch_all(pool)
    .await?;
    Ok(rows
        .into_iter()
        .map(|row| Theme {
            // Stored tokens were checked on import; check again in case the file was edited.
            tokens: serde_json::from_str::<BTreeMap<String, String>>(&row.tokens)
                .unwrap_or_default()
                .into_iter()
                .filter(|(name, value)| THEME_TOKENS.contains(&name.as_str()) && is_color(value))
                .collect(),
            id: row.id,
            name: row.name,
        })
        .collect())
}

pub async fn import(pool: &SqlitePool, path: &Path) -> CommandResult<Theme> {
    let metadata = tokio::fs::metadata(path).await?;
    if !metadata.is_file() || metadata.len() > MAX_THEME_BYTES {
        return Err(CommandError::new(
            ErrorCode::WrongFile,
            "pick a theme file of 16 KB or less",
        ));
    }
    let count = sqlx::query_scalar!("SELECT count(*) FROM themes")
        .fetch_one(pool)
        .await?;
    if count >= MAX_THEMES {
        return Err(CommandError::new(
            ErrorCode::InvalidInput,
            "too many themes",
        ));
    }
    let bytes = tokio::fs::read(path).await?;
    let text = String::from_utf8(bytes)
        .map_err(|_| CommandError::new(ErrorCode::WrongFile, "the theme is not text"))?;
    let tokens = parse_theme(&text)?;
    let theme = Theme {
        id: uuid::Uuid::new_v4().to_string(),
        name: theme_name(path),
        tokens,
    };
    let stored = serde_json::to_string(&theme.tokens).expect("tokens serialize");
    let now = now_seconds();
    sqlx::query!(
        "INSERT INTO themes (id, name, tokens, imported_at) VALUES (?, ?, ?, ?)",
        theme.id,
        theme.name,
        stored,
        now
    )
    .execute(pool)
    .await?;
    Ok(theme)
}

pub async fn delete(pool: &SqlitePool, id: &str) -> CommandResult<()> {
    let result = sqlx::query!("DELETE FROM themes WHERE id = ?", id)
        .execute(pool)
        .await?;
    if result.rows_affected() == 0 {
        return Err(CommandError::not_found("theme"));
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reads_colour_tokens_from_a_css_file() {
        let tokens = parse_theme(
            "/* Dusk, by Sam */\n:root {\n  --color-canvas: oklch(0.2 0.03 300);\n  --color-accent: #ff88aa;\n  --color-fg: rgb(240 240 250 / 90%);\n}\n",
        )
        .unwrap();
        assert_eq!(tokens.len(), 3);
        assert_eq!(tokens["accent"], "#ff88aa");
        assert_eq!(tokens["canvas"], "oklch(0.2 0.03 300)");
    }

    #[test]
    fn refuses_anything_but_plain_colours() {
        for bad in [
            "--color-canvas: url(https://example.com/x.png);",
            "--color-canvas: red; } body { display: none",
            "--color-canvas: var(--navy-50);",
            "--color-canvas: oklch(0.2 0.03 300) !important;",
            "--color-canvas: expression(alert(1));",
            "--color-canvas: #12345;",
            "--color-sidebar: #123456;",
            ":root { background: red; }",
        ] {
            assert!(parse_theme(bad).is_err(), "{bad}");
        }
    }

    #[test]
    fn names_a_theme_after_its_file() {
        assert_eq!(
            theme_name(Path::new("/home/sam/themes/dusk-violet.css")),
            "dusk violet"
        );
        assert_eq!(theme_name(Path::new("/.css")), "Theme");
    }

    #[tokio::test]
    async fn imports_lists_and_deletes() {
        let pool = crate::db::test_pool().await;
        let folder = tempfile::tempdir().unwrap();
        let file = folder.path().join("Dusk.css");
        std::fs::write(&file, "--color-accent: #ff88aa;").unwrap();
        let theme = import(&pool, &file).await.unwrap();
        let themes = list(&pool).await.unwrap();
        assert_eq!(themes.len(), 1);
        assert_eq!(themes[0].name, "Dusk");
        delete(&pool, &theme.id).await.unwrap();
        assert!(list(&pool).await.unwrap().is_empty());
    }
}
