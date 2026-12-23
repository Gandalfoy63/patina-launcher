//! Price history for PC games (section 8.16), from IsThereAnyDeal through
//! the linked Depot, which holds the key. A Steam app id is the surest
//! match; other games are looked up by their exact title.

use patina_core::platform::Platform;
use patina_core::prices::{PriceHistory, PriceQuery};

use crate::error::{CommandResult, ErrorCode};
use crate::state::AppState;

/// `None` when no Depot is linked.
async fn ask(
    state: &AppState,
    steam_app_id: Option<&str>,
    title: &str,
) -> CommandResult<Option<PriceHistory>> {
    let country = crate::db::load_settings(&state.pool).await?.price_country;
    let query = PriceQuery {
        steam_app_id: steam_app_id.and_then(|id| id.parse().ok()),
        title: Some(title.trim().to_owned()),
        country,
    };
    let client = match crate::depot::client(state).await {
        Ok(client) => client,
        Err(error) if error.code == ErrorCode::NotLinked => return Ok(None),
        Err(error) => return Err(error),
    };
    client.prices(&query).await.map(Some)
}

/// `None` for games IsThereAnyDeal does not sell (consoles) or without a Depot.
pub async fn for_game(state: &AppState, game_id: &str) -> CommandResult<Option<PriceHistory>> {
    let Some(game) = sqlx::query!(
        r#"SELECT title, platform,
             (SELECT s.external_id FROM game_sources s WHERE s.game_id = g.id AND s.store = 'steam' LIMIT 1) AS steam_app_id
           FROM games g WHERE id = ?"#,
        game_id
    )
    .fetch_optional(&state.pool)
    .await?
    else {
        return Err(crate::error::CommandError::not_found("game"));
    };
    if Platform::from_folder(&game.platform) != Some(Platform::Pc) {
        return Ok(None);
    }
    ask(state, game.steam_app_id.as_deref(), &game.title).await
}

pub async fn for_catalog(
    state: &AppState,
    catalog_id: &str,
) -> CommandResult<Option<PriceHistory>> {
    crate::catalog::ensure_game(&state.store_reader(), catalog_id).await?;
    let Some(game) = sqlx::query!(
        "SELECT title, platforms, steam_app_id FROM catalog_games WHERE id = ?",
        catalog_id
    )
    .fetch_optional(&state.pool)
    .await?
    else {
        return Err(crate::error::CommandError::not_found("store game"));
    };
    let platforms: Vec<Platform> = serde_json::from_str(&game.platforms).unwrap_or_default();
    if !platforms.is_empty() && !platforms.contains(&Platform::Pc) {
        return Ok(None);
    }
    ask(state, game.steam_app_id.as_deref(), &game.title).await
}
