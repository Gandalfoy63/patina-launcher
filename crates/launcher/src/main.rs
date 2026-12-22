// Release builds on Windows open no console window next to the launcher.
#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

fn main() -> anyhow::Result<()> {
    // First, while the process has one thread: entering the namespace that
    // shows a game its mods needs that.
    #[cfg(target_os = "linux")]
    run_with_mods_if_asked()?;
    patina_launcher::run()
}

/// `patina --with-mods <plan> -- <command>`: the Steam launch option that
/// starts a game with its mods. Replaces this process with the game.
#[cfg(target_os = "linux")]
fn run_with_mods_if_asked() -> anyhow::Result<()> {
    let arguments: Vec<std::ffi::OsString> = std::env::args_os().skip(1).collect();
    if arguments
        .first()
        .is_none_or(|flag| flag != patina_mods::WITH_MODS_FLAG)
    {
        return Ok(());
    }
    let [_, plan, separator, program, rest @ ..] = arguments.as_slice() else {
        anyhow::bail!("usage: patina --with-mods <plan> -- <command>");
    };
    if separator != "--" {
        anyhow::bail!("usage: patina --with-mods <plan> -- <command>");
    }
    let error = patina_mods::linux::exec_with(std::path::Path::new(plan), program, rest);
    Err(error.into())
}
