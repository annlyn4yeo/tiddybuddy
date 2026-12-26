//! tiddybuddy backend. See CLAUDE.md for the module layout and safety rules.

mod background;
mod commands;
mod core;
mod db;
mod error;
mod safety;

use std::sync::Mutex;

use tauri::Manager;
use tauri::webview::PageLoadEvent;

#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
    tauri::Builder::default()
        // First on purpose: a second copy must stop here, before `setup` below. Its crash
        // recovery would otherwise settle changes the first copy is still making.
        .plugin(tauri_plugin_single_instance::init(|app, args, _cwd| background::second_copy_started(app, args)))
        .plugin(tauri_plugin_dialog::init())
        .plugin(tauri_plugin_notification::init())
        .plugin(tauri_plugin_autostart::Builder::new().arg(background::BACKGROUND_ARG).build())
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
            background::start(app)?; // opens the window (`"create": false` in tauri.conf.json)
            Ok(())
        })
        // The window starts hidden (tauri.conf.json) and shows once the page is drawn,
        // so there's no white flash first. Also after a failed load: a window with an
        // error beats no window.
        .on_page_load(|webview, payload| {
            if payload.event() == PageLoadEvent::Finished {
                let _ = webview.window().show();
            }
        })
        .manage(background::Background::default())
        .manage(commands::scan::ScanCancel::default())
        .manage(commands::duplicates::FindCancel::default())
        .invoke_handler(tauri::generate_handler![
            commands::app::app_info,
            background::folder_to_open,
            commands::scan::scan_folder,
            commands::scan::cancel_scan,
            commands::organize::plan_organize,
            commands::organize::organize,
            commands::organize::undo_run,
            commands::organize::list_runs,
            commands::duplicates::find_duplicates,
            commands::duplicates::cancel_find_duplicates,
            commands::duplicates::trash_duplicates,
            commands::junk::find_junk,
            commands::junk::trash_junk,
        ])
        .build(tauri::generate_context!())
        .expect("error while starting tiddybuddy")
        .run(background::on_run_event);
}
