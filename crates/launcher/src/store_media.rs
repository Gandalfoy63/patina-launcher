//! Large art for a store game, fetched only when Discover shows it big or
//! in a hover card: the library hero, the logo, four screenshots and a
//! short silent preview trailer. Files are kept beside the game's other
//! store art and reused for a week.

use std::path::{Path, PathBuf};

use patina_metadata::steam_store::{self, StoreMedia};
use serde::{Deserialize, Serialize};
use ts_rs::TS;

use crate::db::now_seconds;
use crate::error::{CommandError, CommandResult, ErrorCode};
use crate::state::AppState;

const MEDIA_FOLDER: &str = "media";
const INDEX_FILE: &str = "media.json";
const FRESH_FOR_SECONDS: i64 = 7 * 24 * 60 * 60;
const MAX_IMAGE_BYTES: u64 = 12 * 1024 * 1024;
/// Microtrailers are a few megabytes; this stops a runaway download.
const MAX_TRAILER_BYTES: u64 = 40 * 1024 * 1024;

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize, TS)]
#[ts(export)]
pub struct StoreMediaPaths {
    pub hero_path: Option<String>,
    pub logo_path: Option<String>,
    /// 600 x 338.
    pub screenshots: Vec<String>,
    /// 1920 x 1080, same order; empty until a large slot asks for them.
    pub screenshots_full: Vec<String>,
    pub trailer_path: Option<String>,
    #[ts(skip)]
    #[serde(default)]
    pub fetched_at: i64,
}

/// What the caller is about to show.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize, TS)]
#[serde(rename_all = "snake_case")]
#[ts(export)]
pub enum MediaUse {
    /// A hover card: small screenshots only.
    Hover,
    /// The featured slot: hero, logo, full screenshots and the trailer.
    Featured,
}

impl StoreMediaPaths {
    fn covers(&self, wanted: MediaUse) -> bool {
        match wanted {
            MediaUse::Hover => true,
            MediaUse::Featured => {
                self.hero_path.is_some()
                    || !self.screenshots_full.is_empty()
                    || self.trailer_path.is_some()
            }
        }
    }
}

pub async fn media(
    state: &AppState,
    catalog_id: &str,
    wanted: MediaUse,
) -> CommandResult<StoreMediaPaths> {
    let app_id = sqlx::query_scalar!(
        "SELECT steam_app_id FROM catalog_games WHERE id = ?",
        catalog_id
    )
    .fetch_optional(&state.pool)
    .await?
    .flatten()
    .ok_or_else(|| CommandError::new(ErrorCode::NotFound, "no Steam page for this game"))?;
    let folder = crate::catalog::image_folder(&state.paths.data_dir, catalog_id).join(MEDIA_FOLDER);
    if let Some(known) = read_index(&folder).await
        && now_seconds() - known.fetched_at < FRESH_FOR_SECONDS
        && known.covers(wanted)
    {
        return Ok(known);
    }

    let body = steam_store::fetch_media(&state.http, &app_id).await?;
    let Some(found) = steam_store::parse_media(&app_id, &body)? else {
        return Ok(StoreMediaPaths::default());
    };
    let paths = download(state, &folder, &found, wanted).await;
    write_index(&folder, &paths).await;
    Ok(paths)
}

async fn download(
    state: &AppState,
    folder: &Path,
    found: &StoreMedia,
    wanted: MediaUse,
) -> StoreMediaPaths {
    let mut paths = StoreMediaPaths {
        fetched_at: now_seconds(),
        ..StoreMediaPaths::default()
    };
    for (index, url) in found.screenshot_urls.iter().enumerate() {
        let name = format!("screenshot-{index}.jpg");
        if let Some(path) = fetch(state, url, &folder.join(name), MAX_IMAGE_BYTES).await {
            paths.screenshots.push(path);
        }
    }
    if wanted == MediaUse::Hover {
        return paths;
    }
    if let Some(url) = &found.hero_url {
        paths.hero_path = fetch(state, url, &folder.join("hero.jpg"), MAX_IMAGE_BYTES).await;
    }
    if let Some(url) = &found.logo_url {
        paths.logo_path = fetch(state, url, &folder.join("logo.png"), MAX_IMAGE_BYTES).await;
    }
    for (index, url) in found.screenshot_full_urls.iter().enumerate() {
        let name = format!("screenshot-{index}-full.jpg");
        if let Some(path) = fetch(state, url, &folder.join(name), MAX_IMAGE_BYTES).await {
            paths.screenshots_full.push(path);
        }
    }
    if let Some(url) = &found.microtrailer_url {
        paths.trailer_path =
            fetch(state, url, &folder.join("trailer.webm"), MAX_TRAILER_BYTES).await;
    }
    paths
}

/// A missing or failed file only costs that picture.
async fn fetch(state: &AppState, url: &str, target: &Path, max_bytes: u64) -> Option<String> {
    if target.is_file() {
        return Some(target.display().to_string());
    }
    match crate::http::download_to(&state.http, url, target, max_bytes, |_, _| {}).await {
        Ok(true) => Some(target.display().to_string()),
        Ok(false) => None,
        Err(error) => {
            tracing::debug!(?error, "could not download store media");
            None
        }
    }
}

fn index_path(folder: &Path) -> PathBuf {
    folder.join(INDEX_FILE)
}

async fn read_index(folder: &Path) -> Option<StoreMediaPaths> {
    let text = tokio::fs::read_to_string(index_path(folder)).await.ok()?;
    let paths: StoreMediaPaths = serde_json::from_str(&text).ok()?;
    // A file removed by hand means the index is stale.
    let files = paths
        .screenshots
        .iter()
        .chain(&paths.screenshots_full)
        .chain(&paths.hero_path)
        .chain(&paths.logo_path)
        .chain(&paths.trailer_path);
    let is_whole = files.clone().all(|path| Path::new(path).is_file());
    is_whole.then_some(paths)
}

async fn write_index(folder: &Path, paths: &StoreMediaPaths) {
    let Ok(text) = serde_json::to_string(paths) else {
        return;
    };
    if let Err(error) = tokio::fs::create_dir_all(folder).await {
        tracing::debug!(?error, "could not create the store media folder");
        return;
    }
    if let Err(error) = tokio::fs::write(index_path(folder), text).await {
        tracing::debug!(?error, "could not save the store media index");
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn hover_media_does_not_cover_the_featured_slot() {
        let hover = StoreMediaPaths {
            screenshots: vec!["a.jpg".to_owned()],
            ..StoreMediaPaths::default()
        };
        assert!(hover.covers(MediaUse::Hover));
        assert!(!hover.covers(MediaUse::Featured));
        let featured = StoreMediaPaths {
            hero_path: Some("hero.jpg".to_owned()),
            ..hover
        };
        assert!(featured.covers(MediaUse::Featured));
    }
}
