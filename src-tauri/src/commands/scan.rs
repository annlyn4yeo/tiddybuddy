use std::path::PathBuf;

use crate::core::scan::{FolderSummary, summarize_folder};
use crate::error::{AppError, AppResult};
use crate::safety;

/// Count files and add up sizes under `path`. Read-only.
///
/// `async` + `spawn_blocking`: walking a big folder can take seconds. Sync
/// Tauri commands run on the main thread and would freeze the window, so we
/// move the work to a background thread meant for blocking I/O.
#[tauri::command]
pub async fn scan_folder(path: String) -> AppResult<FolderSummary> {
    let root = PathBuf::from(path);
    safety::check_path(&root)?;

    tauri::async_runtime::spawn_blocking(move || {
        // Every subfolder goes through the same guard before we enter it.
        summarize_folder(&root, safety::check_path).map_err(AppError::from)
    })
    .await
    .map_err(|e| AppError::Other(format!("scan task crashed: {e}")))?
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::path::Path;

    /// End-to-end check of the command (safety + scan) against the real
    /// fixture folder. Skips quietly if `npm run make-fixtures` hasn't been run.
    /// The expected numbers are printed by the fixture script.
    #[test]
    fn scans_test_playground() {
        let playground = Path::new(env!("CARGO_MANIFEST_DIR")).join("..").join("test-playground");
        if !playground.exists() {
            eprintln!("skipping: run `npm run make-fixtures` first");
            return;
        }
        let path = dunce::canonicalize(&playground).unwrap().display().to_string();
        let summary = tauri::async_runtime::block_on(scan_folder(path)).unwrap();

        assert_eq!(summary.file_count, 49);
        assert_eq!(summary.folder_count, 22);
        assert_eq!(summary.total_bytes, 2_746_119);
        assert_eq!(summary.unreadable_count, 0, "long paths must be readable");
        let mut skipped: Vec<_> = summary.skipped_folders.iter().map(|f| f.path.as_str()).collect();
        skipped.sort();
        assert_eq!(skipped.len(), 2);
        assert!(skipped[0].ends_with(r"Projects\js-tool"));
        assert!(skipped[1].ends_with(r"Projects\my-website"));
    }

    #[test]
    fn refuses_blocked_folders() {
        let result = tauri::async_runtime::block_on(scan_folder(r"C:\Windows".into()));
        assert!(matches!(result, Err(AppError::Blocked(_))));
        // The repo itself is a code project.
        let repo = env!("CARGO_MANIFEST_DIR").to_string();
        assert!(matches!(tauri::async_runtime::block_on(scan_folder(repo)), Err(AppError::Blocked(_))));
    }
}
