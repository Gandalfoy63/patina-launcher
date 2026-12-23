// Release builds on Windows open no console window next to the launcher.
#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

use std::ffi::OsString;
use std::path::PathBuf;

fn main() -> anyhow::Result<()> {
    if patina_launcher::answers_self_check() {
        return Ok(());
    }
    #[cfg(target_os = "linux")]
    if let Some(code) = patina_launcher::update_supervisor::run_if_asked() {
        std::process::exit(code?);
    }
    // First, while the process has one thread: entering the namespace that
    // shows a game its mods needs that on Linux.
    if let Some(command) = with_mods_command()? {
        return run_with_mods(command);
    }
    #[cfg(target_os = "linux")]
    patina_launcher::relaunch::forget_start_variables();
    patina_launcher::update_guard::begin();
    #[cfg(target_os = "linux")]
    patina_launcher::web_engine::prepare();
    patina_launcher::run()
}

/// `patina --with-mods <plan> -- <command>`: starts a game with its mods,
/// for the launcher itself on Windows and for Steam's launch option.
struct WithMods {
    plan: PathBuf,
    program: OsString,
    arguments: Vec<OsString>,
}

fn with_mods_command() -> anyhow::Result<Option<WithMods>> {
    let arguments: Vec<OsString> = std::env::args_os().skip(1).collect();
    if arguments
        .first()
        .is_none_or(|flag| flag != patina_mods::WITH_MODS_FLAG)
    {
        return Ok(None);
    }
    let [_, plan, separator, program, rest @ ..] = arguments.as_slice() else {
        anyhow::bail!("usage: patina --with-mods <plan> -- <command>");
    };
    if separator != "--" {
        anyhow::bail!("usage: patina --with-mods <plan> -- <command>");
    }
    Ok(Some(WithMods {
        plan: PathBuf::from(plan),
        program: program.clone(),
        arguments: rest.to_vec(),
    }))
}

/// Replaces this process with the game, inside its overlay.
#[cfg(target_os = "linux")]
fn run_with_mods(command: WithMods) -> anyhow::Result<()> {
    let error = patina_mods::linux::exec_with(&command.plan, &command.program, &command.arguments);
    Err(error.into())
}

/// Runs the game through usvfs and exits with its exit code.
#[cfg(windows)]
fn run_with_mods(command: WithMods) -> anyhow::Result<()> {
    let usvfs_dir = patina_launcher::usvfs_dir()?;
    let code = patina_mods::windows::run_with(
        &usvfs_dir,
        &command.plan,
        &command.program,
        &command.arguments,
    )?;
    std::process::exit(code.cast_signed());
}

#[cfg(not(any(target_os = "linux", windows)))]
fn run_with_mods(_command: WithMods) -> anyhow::Result<()> {
    anyhow::bail!("Patina applies mods on Linux and Windows only")
}
