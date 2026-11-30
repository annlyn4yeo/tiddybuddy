use serde::Serialize;
use tauri::State;

use crate::db::{self, Db};
use crate::error::AppResult;

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct AppInfo {
    pub version: String,
    pub db_path: String,
    pub operation_count: u64,
}

/// Basic app facts for the footer. Proves the DB is open and readable.
#[tauri::command]
pub fn app_info(db: State<'_, Db>) -> AppResult<AppInfo> {
    // `lock()` only fails if another thread panicked while holding it.
    let conn = db.conn.lock().expect("database mutex poisoned");
    Ok(AppInfo {
        version: env!("CARGO_PKG_VERSION").to_string(),
        db_path: db.path.display().to_string(),
        operation_count: db::operation_count(&conn)?,
    })
}
