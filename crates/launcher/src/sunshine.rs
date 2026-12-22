//! Registering games in Sunshine (section 8.16), so a Moonlight client sees
//! them. Each entry starts the game through Patina (`patina://launch/<id>`),
//! so playtime is tracked on this PC. Patina's entries are the ones whose
//! command holds that link; every other app in `apps.json` is left as it is,
//! and the file is backed up before Patina first changes it.

use std::path::{Path, PathBuf};

use serde::Serialize;
use serde_json::{Map, Value, json};
use ts_rs::TS;

use crate::error::{CommandError, CommandResult, ErrorCode};
use crate::shortcuts::{LAUNCH_URL_PREFIX, launch_url};
use crate::state::AppState;

const APPS_FILE: &str = "apps.json";
const CONFIG_FILE: &str = "sunshine.conf";
const BACKUP_SUFFIX: &str = "before-patina";
const PNG_SIGNATURE: &[u8] = b"\x89PNG\r\n\x1a\n";
const MAX_APPS_FILE_BYTES: u64 = 16 * 1024 * 1024;

#[derive(Debug, Clone, Serialize, TS)]
#[ts(export)]
pub struct SunshineStatus {
    /// Sunshine's configuration folder exists on this PC.
    pub is_found: bool,
    /// Games Patina registered.
    pub registered: u32,
}

/// Sunshine's configuration folder: `~/.config/sunshine` on Linux,
/// `%ProgramFiles%\Sunshine\config` on Windows.
fn config_dir() -> Option<PathBuf> {
    if cfg!(windows) {
        let program_files = std::env::var_os("ProgramFiles")?;
        return Some(PathBuf::from(program_files).join("Sunshine").join("config"));
    }
    Some(dirs::config_dir()?.join("sunshine"))
}

/// `file_apps` from `sunshine.conf`, else `apps.json`, beside the config.
fn apps_file_in(config: &Path) -> PathBuf {
    let configured = std::fs::read_to_string(config.join(CONFIG_FILE))
        .ok()
        .and_then(|text| {
            text.lines().find_map(|line| {
                let (name, value) = line.split_once('=')?;
                (name.trim() == "file_apps").then(|| value.trim().to_owned())
            })
        })
        .filter(|value| !value.is_empty());
    match configured {
        Some(value) => config.join(value),
        None => config.join(APPS_FILE),
    }
}

fn is_patina_app(app: &Value) -> bool {
    let holds_link = |value: &Value| {
        value
            .as_str()
            .is_some_and(|text| text.contains(LAUNCH_URL_PREFIX))
    };
    app.get("cmd").is_some_and(holds_link)
        || app
            .get("detached")
            .and_then(Value::as_array)
            .is_some_and(|commands| commands.iter().any(holds_link))
}

/// One game, as Sunshine stores it.
pub struct SunshineGame {
    pub id: String,
    pub title: String,
    /// A PNG cover; Sunshine takes no other format.
    pub cover: Option<PathBuf>,
}

fn app_entry(program: &Path, game: &SunshineGame) -> Value {
    let mut entry = Map::new();
    entry.insert("name".to_owned(), json!(game.title));
    entry.insert(
        "cmd".to_owned(),
        json!(format!(
            "\"{}\" \"{}\"",
            program.display(),
            launch_url(&game.id)
        )),
    );
    // Patina hands the link to its running window and exits at once; the
    // stream stays until it is ended in Moonlight.
    entry.insert("auto-detach".to_owned(), json!(true));
    entry.insert("wait-all".to_owned(), json!(false));
    if let Some(cover) = &game.cover {
        entry.insert("image-path".to_owned(), json!(cover.display().to_string()));
    }
    Value::Object(entry)
}

/// The document with Patina's apps replaced by `games`, others untouched.
pub fn merged(mut document: Value, program: &Path, games: &[SunshineGame]) -> CommandResult<Value> {
    if document.is_null() {
        document = json!({ "env": {}, "apps": [] });
    }
    let object = document.as_object_mut().ok_or_else(|| {
        CommandError::new(ErrorCode::InvalidInput, "Sunshine's app list is not valid")
    })?;
    let apps = object
        .entry("apps")
        .or_insert_with(|| json!([]))
        .as_array_mut()
        .ok_or_else(|| {
            CommandError::new(ErrorCode::InvalidInput, "Sunshine's app list is not valid")
        })?;
    apps.retain(|app| !is_patina_app(app));
    apps.extend(games.iter().map(|game| app_entry(program, game)));
    Ok(document)
}

fn read_document(path: &Path) -> CommandResult<Value> {
    match std::fs::metadata(path) {
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => return Ok(Value::Null),
        Err(error) => return Err(error.into()),
        Ok(metadata) if metadata.len() > MAX_APPS_FILE_BYTES => {
            return Err(CommandError::new(
                ErrorCode::InvalidInput,
                "Sunshine's app list is too large",
            ));
        }
        Ok(_) => {}
    }
    let text = std::fs::read_to_string(path)?;
    serde_json::from_str(&text).map_err(|_| {
        CommandError::new(
            ErrorCode::InvalidInput,
            "Sunshine's app list is not valid JSON",
        )
    })
}

/// Backs up once, then replaces the file through a temporary copy. Blocking.
fn write_document(path: &Path, document: &Value) -> CommandResult<()> {
    let backup = path.with_extension(format!("json.{BACKUP_SUFFIX}"));
    if path.exists() && !backup.exists() {
        std::fs::copy(path, &backup)?;
    }
    let text = serde_json::to_string_pretty(document)
        .map_err(|error| CommandError::new(ErrorCode::Internal, error.to_string()))?;
    let temporary = path.with_extension("json.patina-writing");
    std::fs::write(&temporary, text).map_err(denied)?;
    std::fs::rename(&temporary, path).map_err(denied)?;
    Ok(())
}

fn denied(error: std::io::Error) -> CommandError {
    if error.kind() == std::io::ErrorKind::PermissionDenied {
        CommandError::new(
            ErrorCode::Storage,
            "Patina may not change Sunshine's app list; give your account write access to Sunshine's config folder",
        )
    } else {
        error.into()
    }
}

fn is_png(path: &Path) -> bool {
    use std::io::Read;
    let mut start = [0_u8; 8];
    std::fs::File::open(path)
        .and_then(|mut file| file.read_exact(&mut start))
        .is_ok_and(|()| start == PNG_SIGNATURE)
}

pub fn status() -> CommandResult<SunshineStatus> {
    let Some(config) = config_dir().filter(|dir| dir.is_dir()) else {
        return Ok(SunshineStatus {
            is_found: false,
            registered: 0,
        });
    };
    let document = read_document(&apps_file_in(&config))?;
    let registered = document
        .get("apps")
        .and_then(Value::as_array)
        .map(|apps| apps.iter().filter(|app| is_patina_app(app)).count())
        .unwrap_or(0);
    Ok(SunshineStatus {
        is_found: true,
        registered: u32::try_from(registered).unwrap_or(u32::MAX),
    })
}

fn sunshine_folder() -> CommandResult<PathBuf> {
    config_dir()
        .filter(|dir| dir.is_dir())
        .ok_or_else(|| CommandError::not_found("Sunshine on this PC"))
}

/// Registers every installed game, replacing Patina's earlier entries.
pub async fn register_installed(state: &AppState) -> CommandResult<SunshineStatus> {
    let rows = sqlx::query!(
        r#"SELECT DISTINCT g.id AS "id!", g.title, g.cover_path FROM games g
           JOIN game_sources s ON s.game_id = g.id
           WHERE s.is_installed = 1 AND s.launch_kind IS NOT NULL
           ORDER BY g.sort_title"#
    )
    .fetch_all(&state.pool)
    .await?;
    let program = crate::shortcuts::launcher_program()?;
    let config = sunshine_folder()?;
    tokio::task::spawn_blocking(move || {
        let games: Vec<SunshineGame> = rows
            .into_iter()
            .map(|row| SunshineGame {
                cover: row
                    .cover_path
                    .map(PathBuf::from)
                    .filter(|path| is_png(path)),
                id: row.id,
                title: row.title,
            })
            .collect();
        let path = apps_file_in(&config);
        let document = merged(read_document(&path)?, &program, &games)?;
        write_document(&path, &document)?;
        status()
    })
    .await?
}

/// Removes Patina's entries and nothing else.
pub async fn unregister_all() -> CommandResult<SunshineStatus> {
    let config = sunshine_folder()?;
    tokio::task::spawn_blocking(move || {
        let path = apps_file_in(&config);
        let document = read_document(&path)?;
        if document.is_null() {
            return status();
        }
        let document = merged(document, Path::new(""), &[])?;
        write_document(&path, &document)?;
        status()
    })
    .await?
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_patinas_entries_are_replaced() {
        let document = json!({
            "env": { "PATH": "$(PATH):$(HOME)/.local/bin" },
            "apps": [
                { "name": "Desktop", "image-path": "desktop.png" },
                { "name": "Old game", "cmd": "\"/opt/patina\" \"patina://launch/old\"" },
                { "name": "Steam Big Picture", "detached": ["setsid steam steam://open/bigpicture"] }
            ]
        });
        let games = [SunshineGame {
            id: "game-1".to_owned(),
            title: "Celeste".to_owned(),
            cover: Some(PathBuf::from("/covers/celeste.png")),
        }];
        let result = merged(document, Path::new("/opt/Patina App/patina"), &games).unwrap();
        let apps = result["apps"].as_array().unwrap();
        let names: Vec<&str> = apps
            .iter()
            .map(|app| app["name"].as_str().unwrap())
            .collect();
        assert_eq!(names, ["Desktop", "Steam Big Picture", "Celeste"]);
        assert_eq!(
            apps[2]["cmd"],
            "\"/opt/Patina App/patina\" \"patina://launch/game-1\""
        );
        assert_eq!(result["env"]["PATH"], "$(PATH):$(HOME)/.local/bin");

        let cleared = merged(result, Path::new(""), &[]).unwrap();
        assert_eq!(cleared["apps"].as_array().unwrap().len(), 2);
        assert!(merged(json!([1, 2]), Path::new(""), &[]).is_err());
    }

    #[test]
    fn the_apps_file_follows_file_apps() {
        let folder = tempfile::tempdir().unwrap();
        assert_eq!(apps_file_in(folder.path()), folder.path().join("apps.json"));
        std::fs::write(
            folder.path().join("sunshine.conf"),
            "origin_web_ui_allowed = lan\nfile_apps = games.json\n",
        )
        .unwrap();
        assert_eq!(
            apps_file_in(folder.path()),
            folder.path().join("games.json")
        );
    }

    #[test]
    fn writing_keeps_a_backup_of_the_first_file() {
        let folder = tempfile::tempdir().unwrap();
        let path = folder.path().join("apps.json");
        std::fs::write(&path, "{\"apps\":[]}").unwrap();
        write_document(&path, &json!({ "apps": [{ "name": "A" }] })).unwrap();
        write_document(&path, &json!({ "apps": [] })).unwrap();
        let backup =
            std::fs::read_to_string(folder.path().join("apps.json.before-patina")).unwrap();
        assert_eq!(backup, "{\"apps\":[]}");
    }
}
