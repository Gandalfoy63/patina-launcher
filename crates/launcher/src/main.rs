// Release builds on Windows open no console window next to the launcher.
#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

fn main() -> anyhow::Result<()> {
    patina_launcher::run()?;
    Ok(())
}
