//! Duplicate finder: preview the groups (`find_duplicates`), then send the
//! ticked extra copies to the Recycle Bin (`trash_duplicates`). Undo and
//! History are shared with Organize (`commands::organize`).

use std::collections::HashSet;
use std::path::Path;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};

use tauri::{AppHandle, Manager, State};

use crate::commands::organize::{RunResult, blocking, trash_approved};
use crate::core::duplicates::{DuplicatePlan, find_duplicates as find};
use crate::db::Db;
use crate::error::{AppError, AppResult};
use crate::safety::{self, RealFs, SafetyPolicy};

/// The "stop" switch for the running search. Not the scan's switch: a recount can run at the same time.
#[derive(Default)]
pub struct FindCancel(Arc<AtomicBool>);

/// The preview: groups of identical files, and which copy of each stays. Changes nothing.
#[tauri::command]
pub async fn find_duplicates(path: String, cancel: State<'_, FindCancel>) -> AppResult<DuplicatePlan> {
    cancel.0.store(false, Ordering::Relaxed); // reset from any earlier Stop
    let flag = cancel.0.clone();
    blocking(move || match plan(Path::new(&path), &flag) {
        Err(_) if flag.load(Ordering::Relaxed) => Err(AppError::Cancelled),
        result => result,
    })
    .await
}

/// Ask the running search to stop. It then fails with `AppError::Cancelled`.
#[tauri::command]
pub fn cancel_find_duplicates(cancel: State<'_, FindCancel>) {
    cancel.0.store(true, Ordering::Relaxed);
}

/// Send the extra copies the user left ticked to the Recycle Bin. Logged, so it can be undone.
#[tauri::command]
pub async fn trash_duplicates(app: AppHandle, root: String, approved: Vec<String>) -> AppResult<RunResult> {
    blocking(move || {
        let db = app.state::<Db>();
        let conn = db.conn.lock().expect("database mutex poisoned");
        run_trash(&conn, Path::new(&root), &approved)
    })
    .await
}

fn plan(root: &Path, cancel: &AtomicBool) -> AppResult<DuplicatePlan> {
    safety::check_path(root)?;
    let root = dunce::canonicalize(root)?;
    let policy = SafetyPolicy::for_current_system();
    Ok(find(&root, |folder| policy.check_subfolder(folder, &RealFs).is_ok(), cancel)?)
}

fn run_trash(conn: &rusqlite::Connection, root: &Path, approved: &[String]) -> AppResult<RunResult> {
    // The files are compared again here, so a file that changed since the preview
    // is no longer a duplicate and stays, and the copy kept from each group never goes.
    let plan = plan(root, &AtomicBool::new(false))?; // once confirmed, there is no Stop
    let extras: HashSet<String> = plan.groups.into_iter().flat_map(|group| group.extras).collect();
    trash_approved(conn, "duplicates", Path::new(&plan.root), extras, approved)
}

#[cfg(test)]
mod tests {
    /// Read-only: the planted duplicates in the fixture Downloads (scripts/make-fixtures.mjs).
    #[test]
    fn finds_playground_downloads_duplicates() {
        let downloads = Path::new(env!("CARGO_MANIFEST_DIR")).join(r"..\test-playground\Downloads");
        if !downloads.exists() {
            return;
        }
        let plan = plan(&downloads, &AtomicBool::new(false)).unwrap();
        let rel = |p: &str| p.strip_prefix(&plan.root).unwrap().trim_start_matches('\\').to_string();
        let groups: Vec<(String, Vec<String>)> =
            plan.groups.iter().map(|g| (rel(&g.keep), g.extras.iter().map(|e| rel(e)).collect())).collect();
        // The beach photo: the album copy stays, loose copies go. Nothing from inside
        // PortableTool (a program), Saved page_files or Old projects (code) is touched.
        assert_eq!(groups[0].0, r"Bali trip\IMG_001.jpg");
        assert!(groups[0].1.contains(&"beach copy.jpg".to_string()));
        assert!(groups.iter().any(|(keep, extras)| keep == "invoice_1042.pdf" && extras == &["Invoice #1042 (final) FINAL.pdf"]));
        let all = groups.iter().flat_map(|(keep, extras)| std::iter::once(keep).chain(extras));
        assert!(all.clone().all(|p| !p.starts_with("PortableTool") && !p.starts_with("Saved page") && !p.starts_with("Old projects")));
    }

    use super::*;
    use crate::commands::organize::{new_run_id, run_undo};
    use crate::commands::test_support::{lock_playground, playground_tempdir};
    use crate::db;
    use std::fs;

    /// Speed check, not run by default: `npm run bench`. Worst case: every file is
    /// the same size, so every one is read. 200 copies go to the Recycle Bin and back.
    #[test]
    #[ignore]
    fn bench_duplicates_20k() {
        use std::time::Instant;
        let _guard = lock_playground();
        let dir = playground_tempdir("bench-");
        let root = dunce::canonicalize(dir.path()).unwrap();
        let salt = new_run_id(); // so no other file anywhere matches
        for i in 0..20_000 {
            fs::write(root.join(format!("file {i}.dat")), format!("{salt}{i:>100}")).unwrap();
        }
        for i in 0..200 {
            fs::write(root.join(format!("copy {i}.dat")), format!("{salt}{i:>100}")).unwrap();
        }
        let mut conn = rusqlite::Connection::open_in_memory().unwrap();
        db::migrate(&mut conn).unwrap();

        let t = Instant::now();
        let plan = plan(&root, &AtomicBool::new(false)).unwrap();
        let find_time = t.elapsed();
        let extras: Vec<String> = plan.groups.iter().flat_map(|g| g.extras.clone()).collect();
        let t = Instant::now();
        let run = run_trash(&conn, &root, &extras).unwrap();
        let trash_time = t.elapsed();
        let t = Instant::now();
        let undo = run_undo(&conn, &run.run_id, &mut |_| {}).unwrap();
        let undo_time = t.elapsed();

        assert_eq!((plan.groups.len(), run.moved, undo.restored), (200, 200, 200));
        println!("BENCH duplicates in 20,200 same-size files: find {find_time:?} | 200 to Recycle Bin {trash_time:?} | undo {undo_time:?}");
    }

    #[test]
    fn extras_go_to_the_recycle_bin_and_undo_brings_them_back() {
        let _guard = lock_playground();
        let dir = playground_tempdir("dupes-");
        let root = dunce::canonicalize(dir.path()).unwrap();
        let unique = format!("{} tiddybuddy test", new_run_id()); // content no other file has
        for name in ["a.txt", "b.txt", "c.txt", "keep me too.txt"] {
            fs::write(root.join(name), &unique).unwrap();
        }
        fs::create_dir(root.join("Album")).unwrap();
        fs::write(root.join(r"Album\a.txt"), &unique).unwrap(); // in a subfolder: the one that stays

        let mut conn = rusqlite::Connection::open_in_memory().unwrap();
        db::migrate(&mut conn).unwrap();
        let plan = plan(&root, &AtomicBool::new(false)).unwrap();
        assert_eq!(plan.groups.len(), 1);
        assert_eq!(plan.groups[0].keep, root.join(r"Album\a.txt").display().to_string());
        let mut approved: Vec<String> =
            plan.groups[0].extras.iter().filter(|e| !e.ends_with("keep me too.txt")).cloned().collect();
        approved.push(plan.groups[0].keep.clone()); // the kept copy: must be ignored
        approved.push(r"C:\Windows\win.ini".into()); // not a duplicate here: must be ignored

        // Another program has c.txt open, like Word does: others may read it, not move it.
        use std::os::windows::fs::OpenOptionsExt;
        const FILE_SHARE_READ: u32 = 1;
        let handle = fs::OpenOptions::new().read(true).share_mode(FILE_SHARE_READ).open(root.join("c.txt")).unwrap();
        let run = run_trash(&conn, &root, &approved).unwrap();
        drop(handle);
        assert_eq!(run.moved, 2);
        let mut failed: Vec<_> = run.failed.iter().map(|f| (f.path.clone(), f.reason.as_str())).collect();
        failed.sort();
        let stays = "stays: it changed since the preview, or couldn't be read";
        let expected = [
            (r"C:\Windows\win.ini".to_string(), stays),
            (root.join(r"Album\a.txt").display().to_string(), stays),
            (root.join("c.txt").display().to_string(), "in use by another program"),
        ];
        let mut expected = expected.to_vec();
        expected.sort();
        assert_eq!(failed, expected);
        for name in ["a.txt", "b.txt"] {
            assert!(!root.join(name).exists(), "{name} is in the Recycle Bin");
        }
        assert!(root.join(r"Album\a.txt").exists() && root.join("keep me too.txt").exists() && root.join("c.txt").exists());

        let undo = run_undo(&conn, &run.run_id, &mut |_| {}).unwrap();
        assert_eq!((undo.restored, undo.failed.len()), (2, 0), "{:?}", undo.failed);
        for name in ["a.txt", "b.txt", "c.txt"] {
            assert_eq!(fs::read_to_string(root.join(name)).unwrap(), unique, "{name} is back");
        }
    }
}
