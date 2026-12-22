//! System tray: open the window, start a recent game, quit.

use tauri::menu::{Menu, MenuItem, PredefinedMenuItem, Submenu};
use tauri::tray::{MouseButton, MouseButtonState, TrayIconBuilder, TrayIconEvent};
use tauri::{AppHandle, Manager, Wry};

use crate::db;
use crate::error::{CommandError, CommandResult, ErrorCode};
use crate::i18n::translate;
use crate::state::AppState;

const TRAY_ID: &str = "main";
const OPEN_ID: &str = "open";
const QUIT_ID: &str = "quit";
const GAME_ID_PREFIX: &str = "game:";
const RECENT_GAME_COUNT: i64 = 5;

pub async fn install(app: &AppHandle) -> CommandResult<()> {
    let menu = build_menu(app).await?;
    let handle = app.clone();
    let (sender, receiver) = tokio::sync::oneshot::channel();
    app.run_on_main_thread(move || {
        // On Linux the tray library is loaded here, and the crate panics when
        // it is missing or broken: Patina then goes on without a tray icon.
        let built =
            std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| build(&handle, &menu)));
        // The receiver is gone only when the app is closing.
        let _ = sender.send(built);
    })?;
    match receiver.await {
        Ok(Ok(built)) => Ok(built?),
        Ok(Err(_)) => Err(CommandError::new(
            ErrorCode::Internal,
            "the system's tray library did not load",
        )),
        Err(_) => Err(CommandError::new(ErrorCode::Internal, "the app is closing")),
    }
}

/// Whether the window can come back from the tray once hidden.
pub fn is_installed(app: &AppHandle) -> bool {
    app.tray_by_id(TRAY_ID).is_some()
}

fn build(app: &AppHandle, menu: &Menu<Wry>) -> tauri::Result<()> {
    let mut builder = TrayIconBuilder::with_id(TRAY_ID)
        .tooltip("Patina")
        .menu(menu)
        .show_menu_on_left_click(false)
        .on_menu_event(|app, event| handle_menu(app, event.id().as_ref()))
        .on_tray_icon_event(|tray, event| {
            if let TrayIconEvent::Click {
                button: MouseButton::Left,
                button_state: MouseButtonState::Up,
                ..
            } = event
            {
                show_main_window(tray.app_handle());
            }
        });
    if let Some(icon) = app.default_window_icon() {
        builder = builder.icon(icon.clone());
    }
    builder.build(app)?;
    Ok(())
}

/// Rebuilds the menu, after the library or the language changed.
pub async fn refresh(app: &AppHandle) -> CommandResult<()> {
    let menu = build_menu(app).await?;
    if let Some(tray) = app.tray_by_id(TRAY_ID) {
        tray.set_menu(Some(menu))?;
    }
    Ok(())
}

async fn build_menu(app: &AppHandle) -> CommandResult<Menu<Wry>> {
    let state = app.state::<AppState>();
    let language = db::load_settings(&state.pool).await?.resolved_language();
    let profile_id = state.profile_id();
    let recent = sqlx::query!(
        r#"SELECT g.id AS "id!", g.title AS "title!" FROM games g
           JOIN play_sessions p ON p.game_id = g.id AND p.profile_id = ?
           GROUP BY g.id ORDER BY max(p.ended_at) DESC LIMIT ?"#,
        profile_id,
        RECENT_GAME_COUNT
    )
    .fetch_all(&state.pool)
    .await?;

    let menu = Menu::new(app)?;
    menu.append(&MenuItem::with_id(
        app,
        OPEN_ID,
        translate(language, "tray-open"),
        true,
        None::<&str>,
    )?)?;
    if !recent.is_empty() {
        let submenu = Submenu::new(app, translate(language, "tray-recent"), true)?;
        for game in recent {
            submenu.append(&MenuItem::with_id(
                app,
                format!("{GAME_ID_PREFIX}{}", game.id),
                game.title,
                true,
                None::<&str>,
            )?)?;
        }
        menu.append(&submenu)?;
    }
    menu.append(&PredefinedMenuItem::separator(app)?)?;
    menu.append(&MenuItem::with_id(
        app,
        QUIT_ID,
        translate(language, "tray-quit"),
        true,
        None::<&str>,
    )?)?;
    Ok(menu)
}

fn handle_menu(app: &AppHandle, id: &str) {
    if id == OPEN_ID {
        show_main_window(app);
    } else if id == QUIT_ID {
        app.exit(0);
    } else if let Some(game_id) = id.strip_prefix(GAME_ID_PREFIX) {
        let app = app.clone();
        let game_id = game_id.to_owned();
        tauri::async_runtime::spawn(async move {
            if let Err(error) = crate::launch::launch_game(&app, &game_id).await {
                tracing::warn!(?error, "could not launch a game from the tray");
            }
        });
    }
}

pub fn show_main_window(app: &AppHandle) {
    if let Some(window) = app.get_webview_window("main") {
        let _ = window.unminimize();
        let _ = window.show();
        let _ = window.set_focus();
    }
}
