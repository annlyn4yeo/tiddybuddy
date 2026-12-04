//! Organize by type: preview it (`plan_organize`), do it (`organize`), take it
//! back (`undo_run`). Every move goes through `logged_moves`, which is
//! where the safety rules live: path check on both ends, a `pending` row in the
//! undo log, the move itself, then `done` or `failed`.

use std::collections::{BTreeSet, HashSet};
use std::path::{Path, PathBuf};
use std::time::{SystemTime, UNIX_EPOCH};

use rusqlite::{Connection, params};
use serde::Serialize;
use tauri::{AppHandle, Manager};

use crate::core::organize::{OrganizePlan, plan_by_type};
use crate::core::win::move_no_replace;
use crate::db::Db;
use crate::error::{AppError, AppResult};
use crate::safety::{self, CachedFs, RealFs, SafetyPolicy};

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct RunResult {
    /// Pass this to `undo_run` to take the whole run back.
    pub run_id: String,
    pub moved: u64,
    pub failed: Vec<FailedMove>,
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct UndoResult {
    pub restored: u64,
    pub failed: Vec<FailedMove>,
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct FailedMove {
    pub path: String,
    pub reason: String,
}

/// The preview: what "Organize" would do. Changes nothing.
#[tauri::command]
pub async fn plan_organize(path: String) -> AppResult<OrganizePlan> {
    blocking(move || plan(Path::new(&path))).await
}

/// Move the files the user left ticked. `approved` = their source paths.
#[tauri::command]
pub async fn organize(app: AppHandle, root: String, approved: Vec<String>) -> AppResult<RunResult> {
    blocking(move || {
        let db = app.state::<Db>();
        let conn = db.conn.lock().expect("database mutex poisoned");
        run_organize(&conn, Path::new(&root), &approved)
    })
    .await
}

/// Put every file of a run back where it was.
#[tauri::command]
pub async fn undo_run(app: AppHandle, run_id: String) -> AppResult<UndoResult> {
    blocking(move || {
        let db = app.state::<Db>();
        let conn = db.conn.lock().expect("database mutex poisoned");
        run_undo(&conn, &run_id)
    })
    .await
}

/// Run disk work on a background thread so the window doesn't freeze.
async fn blocking<T: Send + 'static>(work: impl FnOnce() -> AppResult<T> + Send + 'static) -> AppResult<T> {
    tauri::async_runtime::spawn_blocking(work)
        .await
        .map_err(|e| AppError::Other(format!("background task crashed: {e}")))?
}

fn plan(root: &Path) -> AppResult<OrganizePlan> {
    safety::check_path(root)?;
    // Canonical = full and clean, which `move_no_replace` relies on.
    let root = dunce::canonicalize(root)?;
    Ok(plan_by_type(&root)?)
}

fn run_organize(conn: &Connection, root: &Path, approved: &[String]) -> AppResult<RunResult> {
    // Trust boundary: the UI only chooses WHICH planned files move. We plan
    // again here, so every destination is one we just worked out ourselves.
    let approved: HashSet<&str> = approved.iter().map(String::as_str).collect();
    let moves: Vec<_> = plan(root)?.moves.into_iter().filter(|m| approved.contains(m.source.as_str())).collect();
    let policy = SafetyPolicy::for_current_system();
    let run_id = format!("run-{}", SystemTime::now().duration_since(UNIX_EPOCH).unwrap_or_default().as_nanos());

    // Type folders that don't exist yet: log each one, then create it.
    let folders: BTreeSet<PathBuf> =
        moves.iter().filter_map(|m| Path::new(&m.dest).parent().map(Path::to_path_buf)).collect();
    for folder in folders.into_iter().filter(|f| !f.exists()) {
        policy.check(&folder, &RealFs)?;
        conn.execute(
            "INSERT INTO created_folders (run_id, path) VALUES (?1, ?2)",
            params![run_id, folder.display().to_string()],
        )?;
        std::fs::create_dir(&folder)?;
    }

    let pairs: Vec<(String, String)> = moves.into_iter().map(|m| (m.source, m.dest)).collect();
    let outcomes = logged_moves(conn, &policy, &run_id, &pairs)?;
    let mut result = RunResult { run_id, moved: 0, failed: Vec::new() };
    for ((source, _), outcome) in pairs.into_iter().zip(outcomes) {
        match outcome {
            Ok(()) => result.moved += 1,
            Err(reason) => result.failed.push(FailedMove { path: source, reason }),
        }
    }
    Ok(result)
}

fn run_undo(conn: &Connection, run_id: &str) -> AppResult<UndoResult> {
    let policy = SafetyPolicy::for_current_system();
    // Newest first, so the folder ends up exactly as it was. `pending` too: if
    // the app died mid-run, some of those files moved. For one that didn't,
    // moving it back just fails ("no longer there") and nothing is touched.
    let rows: Vec<(i64, String, String)> = conn
        .prepare(
            "SELECT id, source_path, dest_path FROM operations
             WHERE run_id = ?1 AND action = 'move' AND status IN ('done', 'pending') ORDER BY id DESC",
        )?
        .query_map([run_id], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)))?
        .collect::<rusqlite::Result<_>>()?;

    let back: Vec<(String, String)> = rows.iter().map(|(_, source, dest)| (dest.clone(), source.clone())).collect();
    let outcomes = logged_moves(conn, &policy, &format!("{run_id}-undo"), &back)?; // the moves back are logged too

    let mut result = UndoResult { restored: 0, failed: Vec::new() };
    let tx = conn.unchecked_transaction()?;
    for ((id, _, dest), outcome) in rows.into_iter().zip(outcomes) {
        match outcome {
            Ok(()) => {
                tx.execute("UPDATE operations SET status = 'undone' WHERE id = ?1", [id])?;
                result.restored += 1;
            }
            Err(reason) => result.failed.push(FailedMove { path: dest, reason }),
        }
    }
    tx.commit()?;

    // Remove the type folders this run made. `remove_dir` only removes an EMPTY
    // folder (it fails otherwise), so no file can ever be lost here.
    let folders: Vec<String> = conn
        .prepare("SELECT path FROM created_folders WHERE run_id = ?1")?
        .query_map([run_id], |r| r.get(0))?
        .collect::<rusqlite::Result<_>>()?;
    for folder in folders {
        if policy.check(Path::new(&folder), &RealFs).is_ok() {
            let _ = std::fs::remove_dir(&folder); // not empty or already gone: leave it
        }
    }
    Ok(result)
}

/// Move each `(from, to)` pair, by the rules:
/// 1. full safety check on both ends (a blocked pair is reported, never touched);
/// 2. ONE save writes a `pending` row for every move, so the whole batch is in
///    the undo log on disk before any file is touched;
/// 3. the moves; 4. ONE save marks each row `done` or `failed`.
/// One save per step instead of two per file: that took 1.9 ms per file.
/// Outer error = stop (the undo log failed). Inner = this file's reason to show.
fn logged_moves(
    conn: &Connection,
    policy: &SafetyPolicy,
    run_id: &str,
    pairs: &[(String, String)],
) -> AppResult<Vec<Result<(), String>>> {
    let fs = CachedFs::default();
    let mut outcomes: Vec<Result<(), String>> = pairs
        .iter()
        .map(|(from, to)| {
            policy.check(Path::new(from), &fs).and_then(|()| policy.check(Path::new(to), &fs))
                .map_err(|blocked| blocked.to_string())
        })
        .collect();

    // `unchecked_transaction` = a transaction on a shared `&Connection`; fine
    // because the database mutex already gives us the connection to ourselves.
    let tx = conn.unchecked_transaction()?;
    let mut ids = vec![None; pairs.len()];
    for (i, (from, to)) in pairs.iter().enumerate() {
        if outcomes[i].is_ok() {
            tx.execute(
                "INSERT INTO operations (run_id, source_path, dest_path, action) VALUES (?1, ?2, ?3, 'move')",
                params![run_id, from, to],
            )?;
            ids[i] = Some(tx.last_insert_rowid());
        }
    }
    tx.commit()?;

    for (i, (from, to)) in pairs.iter().enumerate() {
        if ids[i].is_some() {
            outcomes[i] = move_no_replace(Path::new(from), Path::new(to)).map_err(|e| why(&e));
        }
    }

    let tx = conn.unchecked_transaction()?;
    for (id, outcome) in ids.iter().zip(&outcomes) {
        if let Some(id) = id {
            let status = if outcome.is_ok() { "done" } else { "failed" };
            tx.execute("UPDATE operations SET status = ?1 WHERE id = ?2", params![status, id])?;
        }
    }
    tx.commit()?;
    Ok(outcomes)
}

/// Windows error codes -> words a person understands.
fn why(e: &std::io::Error) -> String {
    match e.raw_os_error() {
        Some(32 | 33) => "in use by another program".into(), // sharing / lock violation
        Some(80 | 183) => "a file with that name is already there".into(),
        Some(2 | 3) => "no longer there".into(),
        _ => e.to_string(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::commands::test_support::{lock_playground, playground_tempdir};
    use crate::db;
    use std::fs;

    fn listing(root: &Path) -> Vec<(String, String)> {
        let mut out: Vec<_> = walkdir::WalkDir::new(root)
            .min_depth(1)
            .into_iter()
            .map(|e| {
                let e = e.unwrap();
                let rel = e.path().strip_prefix(root).unwrap().display().to_string();
                let content = if e.file_type().is_file() { fs::read_to_string(e.path()).unwrap() } else { "<dir>".into() };
                (rel, content)
            })
            .collect();
        out.sort();
        out
    }

    fn memory_db() -> Connection {
        let mut conn = Connection::open_in_memory().unwrap();
        db::migrate(&mut conn).unwrap();
        conn
    }

    #[test]
    fn organize_then_undo_puts_everything_back() {
        use std::os::windows::fs::OpenOptionsExt;
        let _guard = lock_playground();
        let dir = playground_tempdir("organize-");
        let root = dunce::canonicalize(dir.path()).unwrap();
        let write = |name: &str, text: &str| {
            let p = root.join(name);
            fs::create_dir_all(p.parent().unwrap()).unwrap();
            fs::write(&p, text).unwrap();
            p
        };
        write(r"Images\beach.jpg", "old beach"); // the user's own Images folder
        write("beach.jpg", "new beach");
        write("report.pdf", "report");
        let unticked = write("letter.pdf", "letter");
        let locked = write("open.pdf", "open");
        let before = listing(&root);

        let conn = memory_db();
        let mut approved: Vec<String> =
            plan(&root).unwrap().moves.into_iter().map(|m| m.source).filter(|s| !s.ends_with("letter.pdf")).collect();
        approved.push(r"C:\Windows\win.ini".into()); // not in the plan: must be ignored

        // Another program holds open.pdf without sharing, like Word does.
        let handle = fs::OpenOptions::new().read(true).share_mode(0).open(&locked).unwrap();
        let run = run_organize(&conn, &root, &approved).unwrap();
        drop(handle);

        assert_eq!(run.moved, 2);
        assert_eq!(run.failed.len(), 1);
        assert_eq!(run.failed[0].reason, "in use by another program");
        assert_eq!(fs::read_to_string(root.join(r"Images\beach (2).jpg")).unwrap(), "new beach");
        assert_eq!(fs::read_to_string(root.join(r"Images\beach.jpg")).unwrap(), "old beach");
        assert!(root.join(r"Documents\report.pdf").exists());
        assert!(unticked.exists() && locked.exists());

        let undo = run_undo(&conn, &run.run_id).unwrap();
        assert_eq!(undo.restored, 2);
        assert!(undo.failed.is_empty());
        assert_eq!(listing(&root), before, "everything back, and the new Documents folder is gone");

        let statuses: Vec<String> = conn
            .prepare("SELECT status FROM operations WHERE run_id = ?1 ORDER BY id")
            .unwrap()
            .query_map([&run.run_id], |r| r.get(0))
            .unwrap()
            .map(Result::unwrap)
            .collect();
        assert_eq!(statuses, ["undone", "failed", "undone"]); // beach, open, report
        assert_eq!(run_undo(&conn, &run.run_id).unwrap().restored, 0, "undoing twice does nothing");
    }

    /// Read-only: the plan for the fixture Downloads folder (scripts/make-fixtures.mjs).
    #[test]
    fn plans_playground_downloads() {
        let downloads = Path::new(env!("CARGO_MANIFEST_DIR")).join(r"..\test-playground\Downloads");
        if !downloads.exists() {
            return;
        }
        let plan = plan(&downloads).unwrap();
        let mut per_type = std::collections::BTreeMap::new();
        for m in &plan.moves {
            *per_type.entry(m.category).or_insert(0) += 1;
        }
        let expected = [
            ("Archives", 1),
            ("Audio", 1),
            ("Documents", 6),
            ("Images", 4),
            ("Installers", 3),
            ("Spreadsheets", 1),
            ("Videos", 1),
        ];
        assert_eq!(per_type, expected.into_iter().collect());
        // 2 unfinished downloads + 2 .tmp files ("unknown type") + the Office lock file.
        assert_eq!(plan.skipped.len(), 5);
        assert!(plan.skipped.iter().any(|s| s.path.ends_with("~$draft.docx") && s.reason == "Office temporary file"));
    }

    #[test]
    fn refuses_blocked_folders() {
        assert!(matches!(plan(Path::new(r"C:\Windows")), Err(AppError::Blocked(_))));
        let conn = memory_db();
        assert!(matches!(run_organize(&conn, Path::new(r"C:\Windows"), &[]), Err(AppError::Blocked(_))));
    }

    /// Speed check, not run by default: `npm run bench`.
    #[test]
    #[ignore]
    fn bench_organize_20k() {
        use std::time::Instant;
        let _guard = lock_playground();
        let dir = playground_tempdir("bench-");
        let root = dunce::canonicalize(dir.path()).unwrap();
        for i in 0..20_000 {
            let ext = ["jpg", "pdf", "mp3", "zip"][i % 4];
            fs::write(root.join(format!("file {i}.{ext}")), [0u8; 100]).unwrap();
        }
        let db_dir = tempfile::tempdir().unwrap();
        let conn = db::open(db_dir.path()).unwrap(); // a real file on disk, like the app

        let t = Instant::now();
        let approved: Vec<String> = plan(&root).unwrap().moves.into_iter().map(|m| m.source).collect();
        let plan_time = t.elapsed();
        let t = Instant::now();
        let run = run_organize(&conn, &root, &approved).unwrap();
        let organize_time = t.elapsed();
        let t = Instant::now();
        let undo = run_undo(&conn, &run.run_id).unwrap();
        let undo_time = t.elapsed();

        assert_eq!(run.moved, 20_000);
        assert_eq!(undo.restored, 20_000);
        println!("BENCH 20,000 files: preview {plan_time:?} | organize {organize_time:?} | undo {undo_time:?}");
    }
}
