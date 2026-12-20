//! Patina launcher backend.

/// Builds and runs the launcher window until the user quits.
pub fn run() -> tauri::Result<()> {
    tauri::Builder::default().run(tauri::generate_context!())
}
