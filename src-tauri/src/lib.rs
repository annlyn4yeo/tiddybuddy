//! tiddybuddy backend. See CLAUDE.md for the module layout and safety rules.

mod commands;
mod core;
mod db;
mod error;
mod safety;

use std::sync::Mutex;

use tauri::Manager;

#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
    tauri::Builder::default()
        .plugin(tauri_plugin_dialog::init())
        .setup(|app| {
            // %LOCALAPPDATA%\com.tiddybuddy.app\ — per-machine, not synced
            // (file paths in the undo log only make sense on this PC).
            let data_dir = app.path().app_local_data_dir()?;
            let conn = db::open(&data_dir)?;
            // Crash recovery: before anything else, make the undo log match the disk.
            let interrupted = commands::organize::settle_interrupted(&conn)?;
            app.manage(db::Db {
                conn: Mutex::new(conn),
                path: data_dir.join(db::DB_FILE_NAME),
                interrupted,
            });
            Ok(())
        })
        .manage(commands::scan::ScanCancel::default())
        .invoke_handler(tauri::generate_handler![
            commands::app::app_info,
            commands::scan::scan_folder,
            commands::scan::cancel_scan,
            commands::organize::plan_organize,
            commands::organize::organize,
            commands::organize::undo_run,
            commands::organize::list_runs,
            commands::duplicates::find_duplicates,
            commands::duplicates::trash_duplicates,
            commands::junk::find_junk,
            commands::junk::trash_junk,
        ])
        .run(tauri::generate_context!())
        .expect("error while running tauri application");
}
