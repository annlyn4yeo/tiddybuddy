use std::path::PathBuf;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};

use tauri::State;
use tauri::ipc::Channel;

use crate::core::scan::{FolderSummary, summarize_folder};
use crate::error::{AppError, AppResult};
use crate::safety::{self, RealFs, SafetyPolicy};

/// The "stop" switch for the running scan, shared between `scan_folder`
/// and `cancel_scan`. Registered with `app.manage` in lib.rs.
#[derive(Default)]
pub struct ScanCancel(Arc<AtomicBool>);

/// Summarize everything under `path`. Read-only.
/// `on_progress` receives the number of files scanned so far, a few times a second.
#[tauri::command]
pub async fn scan_folder(
    path: String,
    on_progress: Channel<u64>,
    cancel: State<'_, ScanCancel>,
) -> AppResult<FolderSummary> {
    cancel.0.store(false, Ordering::Relaxed); // reset from any earlier Stop
    let flag = cancel.0.clone();
    // Progress is best effort: if the window is gone, sending fails and we ignore it.
    run_scan(PathBuf::from(path), flag, move |n| {
        let _ = on_progress.send(n);
    })
    .await
}

/// Ask the running scan to stop. It then fails with `AppError::Cancelled`.
#[tauri::command]
pub fn cancel_scan(cancel: State<'_, ScanCancel>) {
    cancel.0.store(true, Ordering::Relaxed);
}

/// The actual work, without Tauri types so tests can call it.
///
/// `spawn_blocking`: walking a big folder can take seconds, so it runs on a
/// background thread meant for blocking disk work instead of freezing the window.
async fn run_scan(
    root: PathBuf,
    cancel: Arc<AtomicBool>,
    on_progress: impl FnMut(u64) + Send + 'static,
) -> AppResult<FolderSummary> {
    // The chosen folder gets the full check; subfolders get the fast one.
    safety::check_path(&root)?;
    let policy = SafetyPolicy::for_current_system();

    tauri::async_runtime::spawn_blocking(move || {
        let check = |p: &std::path::Path| policy.check_subfolder(p, &RealFs);
        match summarize_folder(&root, check, &cancel, on_progress) {
            Err(_) if cancel.load(Ordering::Relaxed) => Err(AppError::Cancelled),
            result => result.map_err(AppError::from),
        }
    })
    .await
    .map_err(|e| AppError::Other(format!("scan task crashed: {e}")))?
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::path::Path;

    fn scan(path: impl Into<PathBuf>) -> AppResult<FolderSummary> {
        tauri::async_runtime::block_on(run_scan(path.into(), Arc::default(), |_| {}))
    }

    /// End-to-end check (safety + scan) against the real fixture folder.
    /// Skips quietly if `npm run make-fixtures` hasn't been run.
    /// The expected numbers are printed by the fixture script.
    #[test]
    fn scans_test_playground() {
        let _guard = crate::commands::test_support::lock_playground();
        let playground = Path::new(env!("CARGO_MANIFEST_DIR")).join("..").join("test-playground");
        if !playground.exists() {
            eprintln!("skipping: run `npm run make-fixtures` first");
            return;
        }
        let playground = dunce::canonicalize(&playground).unwrap();
        let summary = scan(&playground).unwrap();

        assert_eq!(summary.file_count, 65);
        assert_eq!(summary.folder_count, 28);
        assert_eq!(summary.total_bytes, 2_769_367);
        assert_eq!(summary.unreadable_count, 0, "long paths must be readable");
        let mut skipped: Vec<_> = summary.skipped_folders.iter().map(|f| f.path.as_str()).collect();
        skipped.sort();
        assert_eq!(skipped.len(), 3);
        assert!(skipped[0].ends_with(r"Downloads\Old projects\site"));
        assert!(skipped[1].ends_with(r"Projects\js-tool"));
        assert!(skipped[2].ends_with(r"Projects\my-website"));

        // Per-type counts, worked out by hand from scripts/make-fixtures.mjs.
        let counts: std::collections::HashMap<_, _> =
            summary.categories.iter().map(|c| (c.category, c.file_count)).collect();
        let expected = [
            ("Documents", 21),
            ("Images", 19),
            ("Other", 10),
            ("Installers", 6),
            ("Archives", 2),
            ("Videos", 1),
            ("Audio", 2),
            ("Spreadsheets", 1),
            ("Code", 3),
        ];
        assert_eq!(counts, expected.into_iter().collect());

        assert_eq!(summary.largest_files.len(), 10);
        assert!(summary.largest_files[0].path.ends_with("movie_trailer.mp4"));
        assert!(summary.largest_files[1].path.ends_with("song.mp3"));

        // The oldest file is the photo the fixture script dates 2018-02-14.
        let oldest = std::fs::metadata(playground.join(r"Photos\no-exif-photo.jpg")).unwrap().modified().unwrap();
        let oldest_ms = oldest.duration_since(std::time::UNIX_EPOCH).unwrap().as_millis() as u64;
        assert_eq!(summary.oldest_modified_ms, Some(oldest_ms));
    }

    /// Speed check, not run by default: `npm run bench`.
    /// Builds 20,000 files in ~2,200 folders inside a temporary folder in
    /// test-playground/, times a full scan, then removes the temporary folder.
    #[test]
    #[ignore]
    fn bench_big_folder() {
        use std::time::Instant;
        let _guard = crate::commands::test_support::lock_playground();
        let dir = crate::commands::test_support::playground_tempdir("bench-");
        for a in 0..20 {
            for b in 0..10 {
                for c in 0..10 {
                    let leaf = dir.path().join(format!("a{a}/b{b}/c{c}"));
                    std::fs::create_dir_all(&leaf).unwrap();
                    for f in 0..10 {
                        std::fs::write(leaf.join(format!("photo {f}.jpg")), [0u8; 100]).unwrap();
                    }
                }
            }
        }
        let root = dunce::canonicalize(dir.path()).unwrap();

        let t = Instant::now();
        let no_safety = |_: &Path| Ok::<(), String>(());
        let raw = summarize_folder(&root, no_safety, &AtomicBool::new(false), |_| {}).unwrap();
        let raw_time = t.elapsed();

        let t = Instant::now();
        let full = scan(&root).unwrap();
        let full_time = t.elapsed();

        assert_eq!(raw.file_count, 20_000);
        assert_eq!(full.file_count, 20_000);
        println!("BENCH walk only: {raw_time:?} | full scan with safety checks: {full_time:?}");
    }

    #[test]
    fn refuses_blocked_folders() {
        assert!(matches!(scan(r"C:\Windows"), Err(AppError::Blocked(_))));
        // The repo itself is a code project.
        assert!(matches!(scan(env!("CARGO_MANIFEST_DIR")), Err(AppError::Blocked(_))));
    }

    #[test]
    fn stop_switch_cancels_the_scan() {
        let playground = Path::new(env!("CARGO_MANIFEST_DIR")).join("..").join("test-playground");
        if !playground.exists() {
            return;
        }
        let stop = Arc::new(AtomicBool::new(true)); // already pressed
        let result = tauri::async_runtime::block_on(run_scan(dunce::canonicalize(playground).unwrap(), stop, |_| {}));
        assert!(matches!(result, Err(AppError::Cancelled)));
    }
}
