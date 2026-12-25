//! Tauri shell for the miniBI desktop app: a thin adapter between the
//! Angular frontend and `minibi-engine`.

mod commands;

/// Builds and runs the miniBI desktop app.
///
/// # Panics
///
/// Panics if the Tauri application fails to start.
#[cfg_attr(mobile, tauri::mobile_entry_point)]
#[allow(clippy::expect_used)] // app can't start without this; panicking is correct
pub fn run() {
    tauri::Builder::default()
        .plugin(tauri_plugin_opener::init())
        .plugin(tauri_plugin_dialog::init())
        .invoke_handler(tauri::generate_handler![
            commands::preview_file,
            commands::run_query
        ])
        .run(tauri::generate_context!())
        .expect("error while running tauri application");
}
