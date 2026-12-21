//! What a PC game needs before its first launch. A Depot game may carry a
//! setup manifest; otherwise Patina looks for redistributable installers in
//! the game folder and shows them as a checklist the player can send back
//! to the Depot owner.

use std::path::{Path, PathBuf};
use std::time::Duration;

use patina_core::game::{Runner, Store};
use patina_core::manifest::{GameManifest, MANIFEST_DIR, MANIFEST_FILE, SetupManifest, SetupStep};
use patina_core::platform::Platform;
use serde::Serialize;
use sqlx::SqlitePool;
use ts_rs::TS;
use walkdir::WalkDir;

use crate::db::now_seconds;
use crate::error::{CommandError, CommandResult, ErrorCode};
use crate::model::LaunchOptions;
use crate::state::AppState;

/// Installers can wait for a click; past this the step counts as failed.
const STEP_TIMEOUT: Duration = Duration::from_secs(30 * 60);
const WINETRICKS: &str = "winetricks";
/// Inside a Proton compat data folder.
const PROTON_PREFIX_DIR: &str = "pfx";
/// Inside a Proton build.
const PROTON_WINE: &str = "files/bin/wine";
const DEPOT_STORE: &str = "depot";
/// Redistributables sit near the top of a game folder.
const MAX_SEARCH_DEPTH: usize = 4;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, TS)]
#[serde(rename_all = "snake_case")]
#[ts(export)]
pub enum SetupOrigin {
    /// Written by the Depot owner: the launcher runs it.
    Depot,
    /// Found by Patina: a checklist the player works through.
    Detected,
}

#[derive(Debug, Clone, Serialize, TS)]
#[ts(export)]
pub struct SetupPlan {
    pub origin: SetupOrigin,
    pub steps: Vec<SetupStep>,
    /// Detected steps can be sent to the Depot owner as a manifest.
    pub can_report: bool,
    /// Winetricks steps only run on Linux.
    pub can_run_winetricks: bool,
}

/// The redistributable an installer file name stands for, if any.
pub fn redistributable_kind(file_name: &str) -> Option<&'static str> {
    let name = file_name.to_ascii_lowercase();
    if !name.ends_with(".exe") {
        return None;
    }
    let kinds: [(&[&str], &str); 6] = [
        (&["vcredist", "vc_redist"], "Visual C++"),
        (&["dxsetup"], "DirectX"),
        (&["dotnetfx", "ndp4", "windowsdesktop-runtime"], ".NET"),
        (&["oalinst"], "OpenAL"),
        (&["physx"], "PhysX"),
        (&["ue4prereqsetup", "ueprereqsetup"], "Unreal Engine"),
    ];
    kinds
        .iter()
        .find(|(prefixes, _)| prefixes.iter().any(|prefix| name.starts_with(prefix)))
        .map(|(_, kind)| *kind)
}

/// Blocking: installers found in `folder`, as setup steps, in a stable order.
pub fn detect_redistributables(folder: &Path) -> Vec<SetupStep> {
    let mut found: Vec<(String, String)> = WalkDir::new(folder)
        .max_depth(MAX_SEARCH_DEPTH)
        .follow_links(false)
        .into_iter()
        .filter_entry(|entry| entry.file_name() != MANIFEST_DIR)
        .filter_map(Result::ok)
        .filter(|entry| entry.file_type().is_file())
        .filter_map(|entry| {
            let name = entry.file_name().to_str()?;
            let kind = redistributable_kind(name)?;
            let relative = entry.path().strip_prefix(folder).ok()?;
            let relative = relative.to_str()?.replace('\\', "/");
            Some((relative, format!("{kind}: {name}")))
        })
        .collect();
    found.sort();
    found
        .into_iter()
        .map(|(path, label)| SetupStep::Run {
            label,
            path,
            arguments: Vec::new(),
        })
        .collect()
}

/// A step's program inside the game folder, never outside it, even
/// through a link.
pub fn resolve_step_path(game_folder: &Path, relative: &str) -> CommandResult<PathBuf> {
    let outside = || {
        CommandError::new(
            ErrorCode::InvalidInput,
            "the setup step leaves the game folder",
        )
    };
    if !patina_core::manifest::is_contained_relative_path(relative) {
        return Err(outside());
    }
    let folder = game_folder.canonicalize()?;
    let program = folder.join(relative).canonicalize().map_err(|_| {
        CommandError::new(
            ErrorCode::NotFound,
            "the setup program is not in the game folder",
        )
    })?;
    if !program.starts_with(&folder) || !program.is_file() {
        return Err(outside());
    }
    Ok(program)
}

struct InstalledGame {
    folder: PathBuf,
    is_from_depot: bool,
}

/// The installed PC copy of a game, for setup.
async fn installed_pc_game(
    pool: &SqlitePool,
    game_id: &str,
) -> CommandResult<Option<InstalledGame>> {
    let platform = sqlx::query_scalar!("SELECT platform FROM games WHERE id = ?", game_id)
        .fetch_optional(pool)
        .await?
        .ok_or_else(|| CommandError::not_found("game"))?;
    if platform != Platform::Pc.info().folder {
        return Ok(None);
    }
    let sources = sqlx::query!(
        "SELECT store, install_path FROM game_sources WHERE game_id = ? AND is_installed = 1",
        game_id
    )
    .fetch_all(pool)
    .await?;
    // Store clients (Steam, GOG, Epic) run their own setup.
    let depot = Store::Depot.id();
    let manual = Store::Manual.id();
    Ok(sources
        .into_iter()
        .filter(|source| source.store == depot || source.store == manual)
        .find_map(|source| {
            Some(InstalledGame {
                folder: PathBuf::from(source.install_path?),
                is_from_depot: source.store == depot,
            })
        }))
}

async fn is_done(pool: &SqlitePool, game_id: &str) -> CommandResult<bool> {
    Ok(sqlx::query_scalar!(
        "SELECT 1 AS done FROM setup_runs WHERE game_id = ?",
        game_id
    )
    .fetch_optional(pool)
    .await?
    .is_some())
}

/// The setup still to do before the game's first launch, or `None`.
pub async fn plan(state: &AppState, game_id: &str) -> CommandResult<Option<SetupPlan>> {
    if is_done(&state.pool, game_id).await? {
        return Ok(None);
    }
    let Some(game) = installed_pc_game(&state.pool, game_id).await? else {
        return Ok(None);
    };
    let folder = game.folder.clone();
    let (manifest_setup, detected) = tokio::task::spawn_blocking(move || {
        let manifest = std::fs::read_to_string(folder.join(MANIFEST_DIR).join(MANIFEST_FILE))
            .ok()
            .and_then(|text| GameManifest::parse(&text).ok())
            .and_then(|manifest| manifest.setup)
            .filter(|setup| setup.validate().is_ok() && !setup.steps.is_empty());
        let detected = if manifest.is_none() {
            detect_redistributables(&folder)
        } else {
            Vec::new()
        };
        (manifest, detected)
    })
    .await?;
    let can_run_winetricks = cfg!(target_os = "linux");
    Ok(match manifest_setup {
        Some(setup) => Some(SetupPlan {
            origin: SetupOrigin::Depot,
            steps: setup.steps,
            can_report: false,
            can_run_winetricks,
        }),
        None if detected.is_empty() => None,
        None => Some(SetupPlan {
            origin: SetupOrigin::Detected,
            steps: detected,
            can_report: game.is_from_depot,
            can_run_winetricks,
        }),
    })
}

/// Runs one step and waits for it. Manual steps have nothing to run.
pub async fn run_step(state: &AppState, game_id: &str, step: &SetupStep) -> CommandResult<()> {
    let game = installed_pc_game(&state.pool, game_id)
        .await?
        .ok_or_else(|| CommandError::new(ErrorCode::NotInstalled, "the game is not installed"))?;
    let options = crate::library::load_launch_options(&state.pool, game_id).await?;
    let command = match step {
        SetupStep::Run {
            path, arguments, ..
        } => {
            let folder = game.folder.clone();
            let relative = path.clone();
            let program =
                tokio::task::spawn_blocking(move || resolve_step_path(&folder, &relative))
                    .await??;
            let mut command = crate::launch::build_executable_command(
                state, game_id, &program, arguments, &options,
            )?;
            if let Some(parent) = program.parent() {
                command.current_dir(parent);
            }
            command
        }
        SetupStep::Winetricks { verbs } => winetricks_command(state, game_id, verbs, &options)?,
        SetupStep::Manual { .. } => return Ok(()),
    };
    let mut command = tokio::process::Command::from(command);
    command.kill_on_drop(true);
    let mut child = command
        .spawn()
        .map_err(|error| CommandError::new(ErrorCode::LaunchFailed, error.to_string()))?;
    let status = tokio::time::timeout(STEP_TIMEOUT, child.wait())
        .await
        .map_err(|_| {
            CommandError::new(ErrorCode::LaunchFailed, "the setup step took too long")
        })??;
    if status.success() {
        Ok(())
    } else {
        Err(CommandError::new(
            ErrorCode::LaunchFailed,
            format!("the setup step ended with {status}"),
        ))
    }
}

/// Winetricks in the game's prefix. Proton keeps the Wine prefix in `pfx`
/// and ships its own Wine, which winetricks must use.
fn winetricks_command(
    state: &AppState,
    game_id: &str,
    verbs: &[String],
    options: &LaunchOptions,
) -> CommandResult<std::process::Command> {
    if !cfg!(target_os = "linux") {
        return Err(CommandError::new(
            ErrorCode::InvalidInput,
            "winetricks runs on Linux only",
        ));
    }
    let as_manifest = SetupManifest {
        steps: vec![SetupStep::Winetricks {
            verbs: verbs.to_vec(),
        }],
    };
    if as_manifest.validate().is_err() {
        return Err(CommandError::new(
            ErrorCode::InvalidInput,
            "invalid winetricks verbs",
        ));
    }
    let winetricks = crate::runners::find_on_path(WINETRICKS)
        .ok_or_else(|| CommandError::new(ErrorCode::RunnerMissing, "install winetricks first"))?;
    let runner = crate::launch::resolve_windows_runner(state, options)?;
    let prefix = state.paths.prefixes_dir.join(game_id);
    let mut command = std::process::Command::new(winetricks);
    match runner.runner {
        Runner::Proton { .. } => {
            let wine_prefix = prefix.join(PROTON_PREFIX_DIR);
            std::fs::create_dir_all(&wine_prefix)?;
            command.env("WINEPREFIX", wine_prefix);
            let wine = Path::new(&runner.path).join(PROTON_WINE);
            if wine.is_file() {
                command.env("WINE", wine);
            }
        }
        Runner::Wine => {
            std::fs::create_dir_all(&prefix)?;
            command.env("WINEPREFIX", &prefix);
            command.env("WINE", &runner.path);
        }
        Runner::Native => {
            return Err(CommandError::new(
                ErrorCode::RunnerMissing,
                "winetricks needs Wine or Proton",
            ));
        }
    }
    command.arg("-q").args(verbs);
    Ok(command)
}

/// Marks setup as done. With `report`, the completed steps of a detected
/// checklist go to the Depot owner as a setup manifest.
pub async fn finish(
    state: &AppState,
    game_id: &str,
    completed: Vec<SetupStep>,
    report: bool,
) -> CommandResult<()> {
    if report && !completed.is_empty() {
        let setup = SetupManifest { steps: completed };
        setup
            .validate()
            .map_err(|error| CommandError::new(ErrorCode::InvalidInput, error.to_string()))?;
        let depot_game_id = sqlx::query_scalar!(
            "SELECT external_id FROM game_sources WHERE game_id = ? AND store = ? AND is_installed = 1",
            game_id,
            DEPOT_STORE
        )
        .fetch_optional(&state.pool)
        .await?
        .ok_or_else(|| CommandError::new(ErrorCode::InvalidInput, "this game is not from the Depot"))?;
        crate::depot::client(state)
            .await?
            .submit_setup_report(&depot_game_id, setup)
            .await?;
    }
    let now = now_seconds();
    sqlx::query!(
        "INSERT INTO setup_runs (game_id, ran_at) VALUES (?, ?) ON CONFLICT (game_id) DO UPDATE SET ran_at = excluded.ran_at",
        game_id,
        now
    )
    .execute(&state.pool)
    .await?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn recognises_redistributable_installers() {
        assert_eq!(redistributable_kind("vcredist_x64.exe"), Some("Visual C++"));
        assert_eq!(
            redistributable_kind("VC_redist.x86.exe"),
            Some("Visual C++")
        );
        assert_eq!(redistributable_kind("DXSETUP.exe"), Some("DirectX"));
        assert_eq!(
            redistributable_kind("dotNetFx40_Full_setup.exe"),
            Some(".NET")
        );
        assert_eq!(redistributable_kind("oalinst.exe"), Some("OpenAL"));
        assert_eq!(
            redistributable_kind("UE4PrereqSetup_x64.exe"),
            Some("Unreal Engine")
        );
        assert_eq!(redistributable_kind("vcredist_x64.msi"), None);
        assert_eq!(redistributable_kind("game.exe"), None);
    }

    #[test]
    fn finds_installers_inside_the_game_folder_only() {
        let folder = tempfile::tempdir().unwrap();
        let root = folder.path();
        for path in [
            "_CommonRedist/vcredist/2019/VC_redist.x64.exe",
            "_CommonRedist/DirectX/Jun2010/DXSETUP.exe",
            "Game.exe",
            ".patina/vcredist_x64.exe",
            "a/b/c/d/e/vcredist_deep.exe",
        ] {
            let file = root.join(path);
            std::fs::create_dir_all(file.parent().unwrap()).unwrap();
            std::fs::write(file, b"MZ").unwrap();
        }
        let steps = detect_redistributables(root);
        let paths: Vec<&str> = steps
            .iter()
            .map(|step| match step {
                SetupStep::Run { path, .. } => path.as_str(),
                _ => "",
            })
            .collect();
        assert_eq!(
            paths,
            vec![
                "_CommonRedist/DirectX/Jun2010/DXSETUP.exe",
                "_CommonRedist/vcredist/2019/VC_redist.x64.exe",
            ]
        );
    }

    #[test]
    fn step_programs_stay_in_the_game_folder() {
        let parent = tempfile::tempdir().unwrap();
        let game = parent.path().join("game");
        std::fs::create_dir_all(game.join("redist")).unwrap();
        std::fs::write(game.join("redist/setup.exe"), b"MZ").unwrap();
        std::fs::write(parent.path().join("outside.exe"), b"MZ").unwrap();

        assert!(resolve_step_path(&game, "redist/setup.exe").is_ok());
        assert!(resolve_step_path(&game, "../outside.exe").is_err());
        assert!(resolve_step_path(&game, "/etc/passwd").is_err());
        assert!(resolve_step_path(&game, "redist/missing.exe").is_err());
        #[cfg(unix)]
        {
            std::os::unix::fs::symlink(parent.path().join("outside.exe"), game.join("link.exe"))
                .unwrap();
            assert!(resolve_step_path(&game, "link.exe").is_err());
        }
    }
}
