//! Junk finder: preview the leftovers (`find_junk`), then send the ticked ones
//! to the Recycle Bin (`trash_junk`). Undo and History are shared with Organize
//! (`commands::organize`).

use std::path::Path;
use std::time::SystemTime;

use tauri::{AppHandle, Manager};

use crate::commands::organize::{RunResult, blocking, trash_approved};
use crate::core::junk::{JunkPlan, find_junk as find};
use crate::db::Db;
use crate::error::AppResult;
use crate::safety::{self, RealFs, SafetyPolicy};

/// The preview: what looks like junk. Changes nothing.
#[tauri::command]
pub async fn find_junk(path: String) -> AppResult<JunkPlan> {
    blocking(move || plan(Path::new(&path))).await
}

/// Send the items the user left ticked to the Recycle Bin. Logged, so it can be undone.
#[tauri::command]
pub async fn trash_junk(app: AppHandle, root: String, approved: Vec<String>) -> AppResult<RunResult> {
    blocking(move || {
        let db = app.state::<Db>();
        let conn = db.conn.lock().expect("database mutex poisoned");
        run_trash(&conn, Path::new(&root), &approved)
    })
    .await
}

fn plan(root: &Path) -> AppResult<JunkPlan> {
    safety::check_path(root)?;
    let root = dunce::canonicalize(root)?;
    let policy = SafetyPolicy::for_current_system();
    Ok(find(&root, |folder| policy.check_subfolder(folder, &RealFs).is_ok(), SystemTime::now())?)
}

fn run_trash(conn: &rusqlite::Connection, root: &Path, approved: &[String]) -> AppResult<RunResult> {
    // Looked at again here, so a folder that got a file since the preview, or a
    // download that started moving again, stays.
    let plan = plan(root)?;
    let planned = plan.items.into_iter().map(|item| item.path).collect();
    trash_approved(conn, "junk", Path::new(&plan.root), planned, approved)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::commands::organize::run_undo;
    use crate::commands::test_support::{lock_playground, playground_tempdir};
    use crate::db;
    use std::fs;
    use std::time::Duration;

    fn age(path: &Path, days: u64) {
        let when = SystemTime::now() - Duration::from_secs(days * 86_400);
        fs::File::options().write(true).open(path).unwrap().set_modified(when).unwrap();
    }

    /// The planted junk in the fixture Downloads (scripts/make-fixtures.mjs).
    #[test]
    fn finds_playground_downloads_junk() {
        let _guard = lock_playground();
        let downloads = Path::new(env!("CARGO_MANIFEST_DIR")).join(r"..\test-playground\Downloads");
        if !downloads.exists() {
            return;
        }
        // Dated "now" when the fixtures were made; keep it fresh, or this fails a day later.
        age(&downloads.join("big-video.mp4.crdownload"), 0);
        let plan = plan(&downloads).unwrap();
        let found: Vec<&str> = plan.items.iter().map(|i| &i.path[plan.root.len() + 1..]).collect();
        // big-video.mp4.crdownload is dated "now": it could still be downloading.
        assert_eq!(found, ["New folder", "New folder (2)", "Unconfirmed 482911.crdownload", "temp_1234.tmp", "~WRL0001.tmp"]);

        // Nested empty folders are offered once, as the outermost empty one.
        let desktop = super::plan(&downloads.with_file_name("Desktop")).unwrap();
        let found: Vec<&str> = desktop.items.iter().map(|i| &i.path[desktop.root.len() + 1..]).collect();
        assert_eq!(found, [r"Old Stuff\2020"]);
    }

    #[test]
    fn junk_goes_to_the_recycle_bin_and_undo_brings_it_back() {
        let _guard = lock_playground();
        let dir = playground_tempdir("junk-");
        let root = dunce::canonicalize(dir.path()).unwrap();
        fs::write(root.join("old.tmp"), "leftover").unwrap();
        age(&root.join("old.tmp"), 3);
        fs::write(root.join("new.tmp"), "in use").unwrap();
        fs::create_dir_all(root.join(r"Empty\inside")).unwrap();
        fs::create_dir(root.join("Was empty")).unwrap();
        fs::write(root.join("keep.txt"), "mine").unwrap();

        let mut conn = rusqlite::Connection::open_in_memory().unwrap();
        db::migrate(&mut conn).unwrap();
        let mut approved: Vec<String> = plan(&root).unwrap().items.into_iter().map(|i| i.path).collect();
        assert_eq!(approved.len(), 3, "{approved:?}");
        approved.push(root.join("keep.txt").display().to_string()); // not junk: must stay
        fs::write(root.join(r"Was empty\new file.txt"), "added after the preview").unwrap();

        let run = run_trash(&conn, &root, &approved).unwrap();
        assert_eq!(run.moved, 2);
        let mut stays: Vec<String> = run.failed.iter().map(|f| f.path.clone()).collect();
        stays.sort();
        assert_eq!(stays, [root.join("Was empty").display().to_string(), root.join("keep.txt").display().to_string()]);
        assert!(!root.join("old.tmp").exists() && !root.join("Empty").exists());
        assert!(root.join("new.tmp").exists() && root.join(r"Was empty\new file.txt").exists());

        let undo = run_undo(&conn, &run.run_id, &mut |_| {}).unwrap();
        assert_eq!((undo.restored, undo.failed.len()), (2, 0), "{:?}", undo.failed);
        assert_eq!(fs::read_to_string(root.join("old.tmp")).unwrap(), "leftover");
        assert!(root.join(r"Empty\inside").is_dir());
    }

    /// Speed check, not run by default: `npm run bench`. 20,000 ordinary files in
    /// 200 folders, plus 100 old temp files and 100 empty folders that go and come back.
    #[test]
    #[ignore]
    fn bench_junk_20k() {
        use std::time::Instant;
        let _guard = lock_playground();
        let dir = playground_tempdir("bench-");
        let root = dunce::canonicalize(dir.path()).unwrap();
        for f in 0..200 {
            let folder = root.join(format!("folder {f}"));
            fs::create_dir(&folder).unwrap();
            for i in 0..100 {
                fs::write(folder.join(format!("file {i}.txt")), "x").unwrap();
            }
            if f % 2 == 0 {
                fs::write(folder.join("old.tmp"), "x").unwrap();
                age(&folder.join("old.tmp"), 3);
            } else {
                fs::create_dir(folder.join("empty")).unwrap();
            }
        }
        let mut conn = rusqlite::Connection::open_in_memory().unwrap();
        db::migrate(&mut conn).unwrap();

        let t = Instant::now();
        let approved: Vec<String> = plan(&root).unwrap().items.into_iter().map(|i| i.path).collect();
        let find_time = t.elapsed();
        let t = Instant::now();
        let run = run_trash(&conn, &root, &approved).unwrap();
        let trash_time = t.elapsed();
        let t = Instant::now();
        let undo = run_undo(&conn, &run.run_id, &mut |_| {}).unwrap();
        let undo_time = t.elapsed();

        assert_eq!((approved.len() as u64, run.moved, undo.restored), (200, 200, 200));
        println!("BENCH junk in 20,200 files / 200 folders: find {find_time:?} | 200 to Recycle Bin {trash_time:?} | undo {undo_time:?}");
    }
}
