//! Sharper pictures: Steam's covers, heroes and logos at twice the size, for
//! games whose first files are small. They are fetched in the background, a
//! few games per pass and the last played first, and kept beside the first
//! files, so the setting works both ways and a library made before it gets
//! them without a new install.

use std::collections::{HashMap, HashSet};
use std::path::{Path, PathBuf};
use std::time::Duration;

use imagesize::ImageSize;
use patina_metadata::steam_store::{self, StoreAssets};
use sqlx::SqlitePool;
use tauri::{AppHandle, Emitter, Manager};

use crate::customize::EditedField;
use crate::db::now_seconds;
use crate::error::CommandResult;
use crate::state::AppState;

/// Heroes at twice the size are close to a megabyte each.
const GAMES_PER_RUN: i64 = 30;
const STORE_GAMES_PER_RUN: i64 = 60;
const PAUSE_BETWEEN_GAMES: Duration = Duration::from_millis(400);
const NOTIFY_EVERY: usize = 10;
const MAX_ARTWORK_BYTES: u64 = 20 * 1024 * 1024;
/// Up to this width a screen at normal scale shows store covers at or below their own size.
const PLAIN_SCREEN_WIDTH: u32 = 1920;

/// In percent, between a picture and its larger one: rounding, and slightly other crops.
const MAX_SHAPE_CHANGE: usize = 6;

/// Enough of a PNG for its header, palette and list of clear colours.
const PNG_HEAD_BYTES: u64 = 4096;
const PNG_COLOUR_TYPE_AT: usize = 25;

/// A picture Steam serves at twice the size: how wide it then is, and its file.
struct LargePicture {
    width: usize,
    file: &'static str,
    /// It lies over other art, so one without transparency is a box around the name.
    must_be_clear: bool,
}

const COVER: LargePicture = LargePicture {
    width: 600,
    file: "cover-2x.jpg",
    must_be_clear: false,
};
const HERO: LargePicture = LargePicture {
    width: 3840,
    file: "hero-2x.jpg",
    must_be_clear: false,
};
const LOGO: LargePicture = LargePicture {
    width: 1280,
    file: "logo-2x.png",
    must_be_clear: true,
};

/// Decides between a game's first picture and its larger one.
pub struct ArtChoice {
    is_on: bool,
    edited: HashSet<(String, String)>,
}

impl ArtChoice {
    pub async fn load(pool: &SqlitePool) -> CommandResult<Self> {
        let is_on = crate::db::load_settings(pool).await?.sharp_pictures;
        let edited = sqlx::query!("SELECT game_id, field FROM game_edits")
            .fetch_all(pool)
            .await?
            .into_iter()
            .map(|row| (row.game_id, row.field))
            .collect();
        Ok(Self { is_on, edited })
    }

    /// The larger picture, unless the setting is off or the user chose another one.
    pub fn large(
        &self,
        game_id: &str,
        field: EditedField,
        large: Option<String>,
    ) -> Option<String> {
        let key = (game_id.to_owned(), field.as_str().to_owned());
        large.filter(|_| self.is_on && !self.edited.contains(&key))
    }

    /// Icons cannot be edited, so only the setting counts.
    pub fn large_icon(&self, large: Option<String>) -> Option<String> {
        large.filter(|_| self.is_on)
    }
}

/// The library's list icons a store gives at 32 pixels are JPEG files; the
/// larger ones from SteamGridDB are PNG.
pub fn is_small_icon(path: &str) -> bool {
    Path::new(path)
        .extension()
        .is_some_and(|extension| extension == "jpg")
}

/// Fetches what is missing: the library first, then Discover's covers when a
/// screen here shows them larger than they are.
pub async fn refresh(app: &AppHandle) -> CommandResult<()> {
    let state = app.state::<AppState>();
    let settings = crate::db::load_settings(&state.pool).await?;
    if !settings.fetch_metadata || !settings.sharp_pictures {
        return Ok(());
    }
    refresh_library(app, &state).await?;
    if has_dense_screen(app) {
        refresh_store_covers(app, &state).await?;
    }
    Ok(())
}

fn has_dense_screen(app: &AppHandle) -> bool {
    app.available_monitors().is_ok_and(|monitors| {
        monitors.iter().any(|monitor| {
            monitor.scale_factor() > 1.0 || monitor.size().width > PLAIN_SCREEN_WIDTH
        })
    })
}

async fn refresh_library(app: &AppHandle, state: &AppState) -> CommandResult<()> {
    let games = sqlx::query!(
        r#"SELECT g.id AS "id!", s.external_id AS "external_id!", g.cover_path, g.hero_path, g.logo_path
           FROM games g JOIN game_sources s ON s.game_id = g.id AND s.store = 'steam'
           WHERE g.sharp_checked_at IS NULL
           GROUP BY g.id
           ORDER BY max(s.store_last_played) DESC, g.added_at DESC
           LIMIT ?"#,
        GAMES_PER_RUN
    )
    .fetch_all(&state.pool)
    .await?;
    if games.is_empty() {
        return Ok(());
    }
    let app_ids: Vec<&str> = games.iter().map(|game| game.external_id.as_str()).collect();
    let assets = fetch_assets(state, &app_ids).await?;
    for (index, game) in games.iter().enumerate() {
        let folder = state.paths.game_metadata_dir(&game.id);
        let found = assets.get(&game.external_id);
        let logo_url = steam_store::large_logo_url(&game.external_id);
        let pictures = async {
            let cover = found.and_then(|found| found.large_cover_url.as_deref());
            let hero = found.and_then(|found| found.large_hero_url.as_deref());
            Ok::<_, crate::error::CommandError>((
                fetch_larger(state, &game.cover_path, cover, &folder, &COVER).await?,
                fetch_larger(state, &game.hero_path, hero, &folder, &HERO).await?,
                fetch_larger(state, &game.logo_path, Some(&logo_url), &folder, &LOGO).await?,
            ))
        };
        match pictures.await {
            Ok((cover, hero, logo)) => {
                save_library_art(&state.pool, &game.id, cover, hero, logo).await?;
            }
            // Asked again on the next pass.
            Err(error) => tracing::debug!(?error, "could not fetch larger art for a game"),
        }
        if (index + 1) % NOTIFY_EVERY == 0 {
            crate::library_watch::announce_changes(app).await?;
        }
        tokio::time::sleep(PAUSE_BETWEEN_GAMES).await;
    }
    crate::library_watch::announce_changes(app).await?;
    Ok(())
}

async fn save_library_art(
    pool: &SqlitePool,
    game_id: &str,
    cover: Option<String>,
    hero: Option<String>,
    logo: Option<String>,
) -> CommandResult<()> {
    let now = now_seconds();
    sqlx::query!(
        "UPDATE games SET sharp_cover_path = coalesce(?, sharp_cover_path),
             sharp_hero_path = coalesce(?, sharp_hero_path),
             sharp_logo_path = coalesce(?, sharp_logo_path),
             sharp_checked_at = ?
         WHERE id = ?",
        cover,
        hero,
        logo,
        now,
        game_id
    )
    .execute(pool)
    .await?;
    Ok(())
}

async fn refresh_store_covers(app: &AppHandle, state: &AppState) -> CommandResult<()> {
    let games = sqlx::query!(
        r#"SELECT id AS "id!", steam_app_id AS "steam_app_id!", cover_path
           FROM catalog_games
           WHERE steam_app_id IS NOT NULL AND cover_path IS NOT NULL AND sharp_checked_at IS NULL
           ORDER BY seen_at DESC
           LIMIT ?"#,
        STORE_GAMES_PER_RUN
    )
    .fetch_all(&state.pool)
    .await?;
    if games.is_empty() {
        return Ok(());
    }
    let app_ids: Vec<&str> = games
        .iter()
        .map(|game| game.steam_app_id.as_str())
        .collect();
    let assets = fetch_assets(state, &app_ids).await?;
    let mut has_changed = false;
    for game in &games {
        let folder = crate::catalog::image_folder(&state.paths.data_dir, &game.id);
        let url = assets
            .get(&game.steam_app_id)
            .and_then(|found| found.large_cover_url.as_deref());
        match fetch_larger(state, &game.cover_path, url, &folder, &COVER).await {
            Ok(cover) => {
                has_changed |= cover.is_some();
                let now = now_seconds();
                sqlx::query!(
                    "UPDATE catalog_games SET sharp_cover_path = coalesce(?, sharp_cover_path), sharp_checked_at = ? WHERE id = ?",
                    cover,
                    now,
                    game.id
                )
                .execute(&state.pool)
                .await?;
            }
            Err(error) => tracing::debug!(?error, "could not fetch a larger store cover"),
        }
        tokio::time::sleep(PAUSE_BETWEEN_GAMES).await;
    }
    if has_changed {
        let _ = app.emit(crate::catalog::CATALOG_CHANGED_EVENT, false);
    }
    Ok(())
}

async fn fetch_assets(
    state: &AppState,
    app_ids: &[&str],
) -> CommandResult<HashMap<String, StoreAssets>> {
    let mut assets = HashMap::new();
    for batch in app_ids.chunks(steam_store::ASSETS_BATCH) {
        let body = steam_store::fetch_assets(&state.http, batch).await?;
        assets.extend(steam_store::parse_assets(&body)?);
    }
    Ok(assets)
}

/// Downloads the larger picture when the game's own is smaller, and returns
/// its path. `None` when there is none, or it turns out no larger.
async fn fetch_larger(
    state: &AppState,
    current: &Option<String>,
    url: Option<&str>,
    folder: &Path,
    picture: &LargePicture,
) -> CommandResult<Option<String>> {
    let (Some(current), Some(url)) = (current, url) else {
        return Ok(None);
    };
    let Some(own) = size_of(PathBuf::from(current)).await? else {
        return Ok(None);
    };
    if own.width >= picture.width {
        return Ok(None);
    }
    let target = folder.join(picture.file);
    let is_there = tokio::fs::try_exists(&target).await?
        || crate::http::download_to(&state.http, url, &target, MAX_ARTWORK_BYTES, |_, _| {})
            .await?;
    let is_larger = is_there
        && size_of(target.clone())
            .await?
            .is_some_and(|new| is_same_picture_larger(own, new))
        && (!picture.must_be_clear || has_transparency(&target).await?);
    Ok(is_larger.then(|| target.display().to_string()))
}

/// Some large files are another picture altogether: Castle Story's large
/// "logo" is a strip of its background. Those have another shape.
fn is_same_picture_larger(own: ImageSize, new: ImageSize) -> bool {
    let (own_shape, new_shape) = (own.width * new.height, new.width * own.height);
    new.width > own.width
        && own_shape.abs_diff(new_shape) * 100 <= own_shape.max(new_shape) * MAX_SHAPE_CHANGE
}

/// Whether a PNG can be clear in places. Steam has large logos on a solid ground.
async fn has_transparency(path: &Path) -> CommandResult<bool> {
    use tokio::io::AsyncReadExt;
    let mut head = Vec::new();
    let file = tokio::fs::File::open(path).await?;
    file.take(PNG_HEAD_BYTES).read_to_end(&mut head).await?;
    Ok(is_clear_png(&head))
}

/// From a PNG's first bytes: an alpha channel, or clear colours listed before the pixels.
fn is_clear_png(head: &[u8]) -> bool {
    let has_alpha = matches!(head.get(PNG_COLOUR_TYPE_AT), Some(4 | 6));
    has_alpha || head.windows(4).any(|name| name == b"tRNS")
}

/// How large a picture is, from its header. `None` when it cannot be read.
async fn size_of(path: PathBuf) -> CommandResult<Option<ImageSize>> {
    let size = tokio::task::spawn_blocking(move || imagesize::size(path)).await?;
    match size {
        Ok(size) => Ok(Some(size)),
        Err(error) => {
            tracing::debug!(%error, "could not read a picture's size");
            Ok(None)
        }
    }
}

#[cfg(test)]
mod tests {
    use super::{ImageSize, is_clear_png, is_same_picture_larger, size_of};
    use patina_core::game::Store;
    use patina_importers::ImportedGame;

    use super::*;
    use crate::db::{ensure_active_profile, load_settings, save_settings, test_pool};
    use crate::library::{Scope, get_detail, list_summaries, merge_scan};

    #[tokio::test]
    async fn larger_art_follows_the_setting_and_leaves_edits_alone() {
        let pool = test_pool().await;
        let profile = ensure_active_profile(&pool).await.expect("profile");
        let portal = ImportedGame::pc(Store::Steam, "620", "Portal 2");
        let outcome = merge_scan(&pool, Store::Steam, Scope::Store, &[portal])
            .await
            .expect("merge");
        let id = outcome.game_ids[0].as_str();
        let path = |name: &str| Some(name.to_owned());
        crate::library::fill_artwork(
            &pool,
            id,
            path("cover.jpg"),
            path("hero.jpg"),
            path("logo.png"),
            None,
        )
        .await
        .expect("fill");
        save_library_art(
            &pool,
            id,
            path("cover-2x.jpg"),
            path("hero-2x.jpg"),
            path("logo-2x.png"),
        )
        .await
        .expect("save");

        let shown = &list_summaries(&pool, &profile).await.expect("list")[0];
        assert_eq!(shown.cover_path.as_deref(), Some("cover-2x.jpg"));
        assert_eq!(shown.hero_path.as_deref(), Some("hero.jpg"));
        assert_eq!(shown.large_hero_path.as_deref(), Some("hero-2x.jpg"));
        let detail = get_detail(&pool, &profile, id, false)
            .await
            .expect("detail");
        assert_eq!(detail.logo_path.as_deref(), Some("logo-2x.png"));

        sqlx::query("UPDATE games SET cover_path = 'mine.png'")
            .execute(&pool)
            .await
            .expect("edit");
        sqlx::query("INSERT INTO game_edits (game_id, field, edited_at) VALUES (?, 'cover', 0)")
            .bind(id)
            .execute(&pool)
            .await
            .expect("note the edit");
        let shown = &list_summaries(&pool, &profile).await.expect("list")[0];
        assert_eq!(shown.cover_path.as_deref(), Some("mine.png"));

        let mut settings = load_settings(&pool).await.expect("settings");
        settings.sharp_pictures = false;
        save_settings(&pool, &settings).await.expect("save");
        let shown = &list_summaries(&pool, &profile).await.expect("list")[0];
        assert_eq!(shown.large_hero_path, None);
        let detail = get_detail(&pool, &profile, id, false)
            .await
            .expect("detail");
        assert_eq!(detail.logo_path.as_deref(), Some("logo.png"));
    }

    #[tokio::test]
    async fn reads_a_width_and_survives_an_unreadable_file() {
        let folder = tempfile::tempdir().expect("folder");
        let picture = folder.path().join("a.png");
        // A PNG's signature, then its IHDR chunk: 1280 by 383.
        let mut bytes = b"\x89PNG\r\n\x1a\n\x00\x00\x00\x0dIHDR".to_vec();
        bytes.extend(1280_u32.to_be_bytes());
        bytes.extend(383_u32.to_be_bytes());
        bytes.extend([8, 6, 0, 0, 0]);
        std::fs::write(&picture, bytes).expect("write");
        let size = size_of(picture).await.expect("reads");
        assert_eq!(size.map(|size| size.width), Some(1280));
        let text = folder.path().join("b.jpg");
        std::fs::write(&text, "not a picture").expect("write");
        assert!(size_of(text).await.expect("reads").is_none());
    }

    #[test]
    fn a_large_file_of_another_shape_is_another_picture() {
        let size = |width, height| ImageSize { width, height };
        assert!(is_same_picture_larger(size(300, 450), size(600, 900)));
        assert!(is_same_picture_larger(size(640, 191), size(1280, 383)));
        assert!(!is_same_picture_larger(size(640, 360), size(1280, 413)));
        assert!(!is_same_picture_larger(size(600, 900), size(600, 900)));
    }

    #[test]
    fn a_logo_on_a_solid_ground_is_told_apart() {
        let png = |colour_type: u8, chunk: &[u8]| {
            let mut head = b"\x89PNG\r\n\x1a\n\0\0\0\x0dIHDR\0\0\x05\0\0\0\x02\xd0\x08".to_vec();
            head.push(colour_type);
            head.extend_from_slice(chunk);
            head
        };
        assert!(is_clear_png(&png(6, b"")));
        assert!(is_clear_png(&png(4, b"")));
        assert!(is_clear_png(&png(3, b"\0\0\0PLTE....tRNS")));
        assert!(!is_clear_png(&png(2, b"\0\0\0IDAT")));
        assert!(!is_clear_png(b"\x89PNG"));
    }
}
