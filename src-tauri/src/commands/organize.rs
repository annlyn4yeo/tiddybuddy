//! Organize by type: preview it (`plan_organize`), do it (`organize`), take it
//! back (`undo_run`). Every change goes through `logged_ops`, which is
//! where the safety rules live: path check on both ends, a `pending` row in the
//! undo log, the change itself, then `done` or `failed`. The duplicate
//! and junk finders (`commands::duplicates`, `commands::junk`) use the same `logged_ops` and Undo.

use std::collections::{BTreeSet, HashSet};
use std::path::Path;
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

use rusqlite::{Connection, params};
use serde::Serialize;
use tauri::ipc::Channel;
use tauri::{AppHandle, Manager};

use crate::core::organize::{OrganizePlan, plan_by_type};
use crate::core::win::{has_recycle_bin, move_no_replace};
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

/// How far a run has got, for the "312 of 1,204" count on screen.
#[derive(Debug, Clone, Copy, PartialEq, Serialize)]
pub struct Progress {
    pub done: usize,
    pub total: usize,
}

/// Sends progress to the window. Best effort: if the window is gone, the work still finishes.
fn report_to(channel: Channel<Progress>) -> impl FnMut(Progress) {
    move |progress| {
        let _ = channel.send(progress);
    }
}

/// The preview: what "Organize" would do. Changes nothing.
#[tauri::command]
pub async fn plan_organize(path: String) -> AppResult<OrganizePlan> {
    blocking(move || plan(Path::new(&path))).await
}

/// Move the files the user left ticked. `approved` = their source paths.
#[tauri::command]
pub async fn organize(
    app: AppHandle,
    root: String,
    approved: Vec<String>,
    on_progress: Channel<Progress>,
) -> AppResult<RunResult> {
    blocking(move || {
        let db = app.state::<Db>();
        let conn = db.conn.lock().expect("database mutex poisoned");
        run_organize(&conn, Path::new(&root), &approved, &mut report_to(on_progress))
    })
    .await
}

/// Put every file of a run back where it was.
#[tauri::command]
pub async fn undo_run(app: AppHandle, run_id: String, on_progress: Channel<Progress>) -> AppResult<UndoResult> {
    blocking(move || {
        let db = app.state::<Db>();
        let conn = db.conn.lock().expect("database mutex poisoned");
        run_undo(&conn, &run_id, &mut report_to(on_progress))
    })
    .await
}

/// One past tidy-up, for the History page.
#[derive(Debug, Clone, Serialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct RunSummary {
    pub run_id: String,
    /// "tidy" (moved into folders), "duplicates" or "junk" (items sent to the Recycle Bin).
    pub kind: String,
    /// The folder that was tidied.
    pub folder: String,
    /// When it ran: UTC, ISO 8601.
    pub started: String,
    /// Items still where the run put them: what Undo would put back.
    pub moved: i64,
    /// Items already put back.
    pub put_back: i64,
}

/// Every past tidy-up, newest first.
#[tauri::command]
pub async fn list_runs(app: AppHandle) -> AppResult<Vec<RunSummary>> {
    blocking(move || {
        let db = app.state::<Db>();
        let conn = db.conn.lock().expect("database mutex poisoned");
        runs(&conn)
    })
    .await
}

/// Run disk work on a background thread so the window doesn't freeze.
pub(crate) async fn blocking<T: Send + 'static>(work: impl FnOnce() -> AppResult<T> + Send + 'static) -> AppResult<T> {
    tauri::async_runtime::spawn_blocking(work)
        .await
        .map_err(|e| AppError::Other(format!("background task crashed: {e}")))?
}

fn plan(root: &Path) -> AppResult<OrganizePlan> {
    safety::check_path(root)?;
    // Canonical = full and clean, which `move_no_replace` relies on.
    let root = dunce::canonicalize(root)?;
    // Folders inside the chosen one get the same fast check the scan uses.
    let policy = SafetyPolicy::for_current_system();
    Ok(plan_by_type(&root, |folder| policy.check_subfolder(folder, &RealFs).is_ok())?)
}

fn run_organize(
    conn: &Connection,
    root: &Path,
    approved: &[String],
    on_progress: &mut dyn FnMut(Progress),
) -> AppResult<RunResult> {
    // Trust boundary: the UI only chooses WHICH planned files move. We plan
    // again here, so every destination is one we just worked out ourselves.
    let mut approved: HashSet<&str> = approved.iter().map(String::as_str).collect();
    // `remove` is true for a ticked file, and leaves behind the ones no longer in the plan.
    let moves: Vec<_> = plan(root)?.moves.into_iter().filter(|m| approved.remove(m.source.as_str())).collect();
    let policy = SafetyPolicy::for_current_system();
    let run_id = new_run_id();

    // Folders that don't exist yet (`Images`, `Images\2023`, `Images\2023\04 April`):
    // log each one, then create it. Sorted, so a parent comes before its children.
    let parents: BTreeSet<&Path> = moves.iter().filter_map(|m| Path::new(&m.dest).parent()).collect();
    let mut folders = BTreeSet::new();
    for parent in parents {
        folders.extend(parent.ancestors().take_while(|f| !f.exists()).map(Path::to_path_buf));
    }
    for folder in folders {
        policy.check(&folder, &RealFs)?;
        conn.execute(
            "INSERT INTO created_folders (run_id, path) VALUES (?1, ?2)",
            params![run_id, folder.display().to_string()],
        )?;
        std::fs::create_dir(&folder)?;
    }

    let ops: Vec<Op> = moves.into_iter().map(|m| Op::Move(m.source, m.dest)).collect();
    let mut result = finish_run(conn, &policy, run_id, "tidy", root, &ops, on_progress)?;
    result.failed.extend(changed_since_preview(approved));
    Ok(result)
}

/// The report for ticked items a fresh plan no longer lists: they stay where they are.
fn changed_since_preview(paths: HashSet<&str>) -> Vec<FailedMove> {
    let mut paths: Vec<&str> = paths.into_iter().collect();
    paths.sort();
    let reason = "stays: it changed since the preview, or couldn't be read";
    paths.into_iter().map(|path| FailedMove { path: path.into(), reason: reason.into() }).collect()
}

/// Record the run (for History), do its changes through `logged_ops`, and report.
pub(crate) fn finish_run(
    conn: &Connection,
    policy: &SafetyPolicy,
    run_id: String,
    kind: &str,
    root: &Path,
    ops: &[Op],
    on_progress: &mut dyn FnMut(Progress),
) -> AppResult<RunResult> {
    conn.execute(
        "INSERT INTO runs (run_id, kind, root) VALUES (?1, ?2, ?3)",
        params![run_id, kind, root.display().to_string()],
    )?;
    let outcomes = logged_ops(conn, policy, &run_id, ops, on_progress)?;
    // A new folder whose files all failed to move (in use, say) is still empty: don't leave it behind.
    remove_empty_created_folders(conn, policy, &run_id)?;
    let mut result = RunResult { run_id, moved: 0, failed: Vec::new() };
    for (op, outcome) in ops.iter().zip(outcomes) {
        match outcome {
            Ok(()) => result.moved += 1,
            Err(reason) => result.failed.push(FailedMove { path: op.log_row().0, reason }),
        }
    }
    Ok(result)
}

/// Send to the Recycle Bin the items the user ticked (`approved`) that a fresh
/// plan (`planned`, made just now) still lists. Ticked items the fresh plan no
/// longer lists stay, and are reported. Used by the duplicate and junk finders.
pub(crate) fn trash_approved(
    conn: &Connection,
    kind: &str,
    root: &Path,
    planned: HashSet<String>,
    approved: &[String],
) -> AppResult<RunResult> {
    // Trust boundary: the UI only chooses WHICH planned items go, never adds one.
    let mut approved: HashSet<&str> = approved.iter().map(String::as_str).collect();
    let ops: Vec<Op> = planned.into_iter().filter(|p| approved.remove(p.as_str())).map(Op::Trash).collect();
    let policy = SafetyPolicy::for_current_system();
    // No progress: Windows takes the whole batch as one request, so there is nothing to count.
    let mut result = finish_run(conn, &policy, new_run_id(), kind, root, &ops, &mut |_| {})?;
    result.failed.extend(changed_since_preview(approved));
    Ok(result)
}

/// New id for a run: the time in nanoseconds, so they sort by age.
pub(crate) fn new_run_id() -> String {
    format!("run-{}", SystemTime::now().duration_since(UNIX_EPOCH).unwrap_or_default().as_nanos())
}

/// The runs in the undo log (not Undo's own moves back), newest first. A run
/// counts once at least one of its changes happened. Runs from before the `runs`
/// table have no row there: they were tidy-ups of their moved items' parent folder.
fn runs(conn: &Connection) -> AppResult<Vec<RunSummary>> {
    let rows: Vec<(String, String, String, Option<String>, Option<String>, i64, i64)> = conn
        .prepare(
            "SELECT o.run_id, MIN(o.timestamp), MIN(o.source_path), r.kind, r.root,
                    SUM(o.status IN ('done', 'pending')), SUM(o.status = 'undone')
             FROM operations o LEFT JOIN runs r ON r.run_id = o.run_id
             WHERE o.action IN ('move', 'trash') AND o.run_id NOT LIKE '%-undo'
             GROUP BY o.run_id
             HAVING SUM(o.status != 'failed') > 0
             ORDER BY MIN(o.id) DESC",
        )?
        .query_map([], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?, r.get(4)?, r.get(5)?, r.get(6)?)))?
        .collect::<rusqlite::Result<_>>()?;
    Ok(rows
        .into_iter()
        .map(|(run_id, started, source, kind, root, moved, put_back)| RunSummary {
            run_id,
            kind: kind.unwrap_or_else(|| "tidy".into()),
            folder: root.unwrap_or_else(|| Path::new(&source).parent().map_or(source.clone(), |p| p.display().to_string())),
            started,
            moved,
            put_back,
        })
        .collect())
}

/// Crash recovery, run once at start-up. A row still `pending` means the app
/// stopped (crash, power cut) between logging a change and recording how it went.
/// Look at the disk and settle it: it happened = `done`, it didn't = `failed`,
/// can't tell = stays `pending` (Undo still tries it). Touches no file except a
/// run's own new folders left empty. Returns the runs with a change settled now.
pub(crate) fn settle_interrupted(conn: &Connection) -> AppResult<Vec<RunSummary>> {
    let rows: Vec<(i64, String, String, Option<String>)> = conn
        .prepare("SELECT id, run_id, source_path, dest_path FROM operations WHERE status = 'pending' ORDER BY id")?
        .query_map([], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?)))?
        .collect::<rusqlite::Result<_>>()?;
    let is_there = |p: &str| Path::new(p).try_exists().ok();
    let mut interrupted = BTreeSet::new();
    let tx = conn.unchecked_transaction()?;
    for (id, run_id, source, dest) in rows {
        let undo_of = run_id.strip_suffix("-undo");
        // `dest` is empty (NULL) for the Recycle Bin: gone from its place = recycled.
        let status = match (is_there(&source), dest.as_deref().map(is_there)) {
            (Some(false), None | Some(Some(true))) => "done",
            (Some(true), None | Some(Some(false))) => "failed",
            _ => continue,
        };
        // Only runs settled now are announced, so a "can't tell" row doesn't nag at every start.
        interrupted.insert(undo_of.unwrap_or(&run_id).to_string());
        tx.execute("UPDATE operations SET status = ?1 WHERE id = ?2", params![status, id])?;
        // An Undo that got this far before stopping: the change it took back is undone.
        // (Its row's source is the original's destination, or the Recycle Bin item.)
        if let (Some(original_run), "done") = (undo_of, status) {
            tx.execute(
                "UPDATE operations SET status = 'undone'
                 WHERE run_id = ?1 AND status = 'done' AND source_path = ?2 AND (dest_path = ?3 OR dest_path IS NULL)",
                params![original_run, dest, source],
            )?;
        }
    }
    tx.commit()?;
    if interrupted.is_empty() {
        return Ok(Vec::new()); // the usual start: skip loading all of History
    }
    let policy = SafetyPolicy::for_current_system();
    for run_id in &interrupted {
        remove_empty_created_folders(conn, &policy, run_id)?;
    }
    Ok(runs(conn)?.into_iter().filter(|run| interrupted.contains(&run.run_id)).collect())
}

pub(crate) fn run_undo(
    conn: &Connection,
    run_id: &str,
    on_progress: &mut dyn FnMut(Progress),
) -> AppResult<UndoResult> {
    let policy = SafetyPolicy::for_current_system();
    // Newest first, so the folder ends up exactly as it was. `pending` too: the
    // ones crash recovery (`settle_interrupted`) couldn't tell may have happened.
    // `dest_path` is empty (NULL) for a file sent to the Recycle Bin.
    let rows: Vec<(i64, String, Option<String>)> = conn
        .prepare(
            "SELECT id, source_path, dest_path FROM operations
             WHERE run_id = ?1 AND action IN ('move', 'trash') AND status IN ('done', 'pending') ORDER BY id DESC",
        )?
        .query_map([run_id], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)))?
        .collect::<rusqlite::Result<_>>()?;

    // Recycled files come back from the Recycle Bin: look them up there once.
    let bin = if rows.iter().any(|(_, _, dest)| dest.is_none()) {
        trash::os_limited::list().map_err(|e| AppError::Other(why_trash(&e)))?
    } else {
        Vec::new()
    };
    let mut result = UndoResult { restored: 0, failed: Vec::new() };
    let (mut ops, mut op_rows) = (Vec::new(), Vec::new()); // the change, and (row id, path to report)
    for (id, source, dest) in rows {
        match dest {
            Some(dest) => {
                ops.push(Op::Move(dest.clone(), source));
                op_rows.push((id, dest));
            }
            // The latest one, if a file of that name was recycled more than once.
            None => match bin
                .iter()
                .filter(|item| item.original_path().as_os_str().eq_ignore_ascii_case(&source))
                .max_by_key(|item| item.time_deleted)
            {
                Some(item) => {
                    ops.push(Op::Restore(item.clone()));
                    op_rows.push((id, source));
                }
                None => result.failed.push(FailedMove { path: source, reason: "no longer in the Recycle Bin".into() }),
            },
        }
    }
    let outcomes = logged_ops(conn, &policy, &format!("{run_id}-undo"), &ops, on_progress)?; // the way back is logged too

    let tx = conn.unchecked_transaction()?;
    for ((id, path), outcome) in op_rows.into_iter().zip(outcomes) {
        match outcome {
            Ok(()) => {
                tx.execute("UPDATE operations SET status = 'undone' WHERE id = ?1", [id])?;
                result.restored += 1;
            }
            Err(reason) => result.failed.push(FailedMove { path, reason }),
        }
    }
    tx.commit()?;

    remove_empty_created_folders(conn, &policy, run_id)?;
    Ok(result)
}

/// Remove the folders a run made, newest first (month, then year, then type),
/// but only the ones that are empty. `remove_dir` fails on a folder with
/// anything in it, so no file can ever be lost here.
fn remove_empty_created_folders(conn: &Connection, policy: &SafetyPolicy, run_id: &str) -> AppResult<()> {
    let folders: Vec<String> = conn
        .prepare("SELECT path FROM created_folders WHERE run_id = ?1 ORDER BY rowid DESC")?
        .query_map([run_id], |r| r.get(0))?
        .collect::<rusqlite::Result<_>>()?;
    for folder in folders {
        if policy.check(Path::new(&folder), &RealFs).is_ok() {
            let _ = std::fs::remove_dir(&folder); // not empty or already gone: leave it
        }
    }
    Ok(())
}

/// One change on disk. Every one goes through `logged_ops`.
pub(crate) enum Op {
    /// Move `from` to `to`, never replacing anything.
    Move(String, String),
    /// Send a file to the Recycle Bin (never deleted for good: rule 1).
    Trash(String),
    /// Put a Recycle Bin item back where it came from (Undo of `Trash`).
    Restore(trash::TrashItem),
}

impl Op {
    /// Safety check (rule 4) before anything is logged or touched.
    fn check(&self, policy: &SafetyPolicy, fs: &CachedFs) -> Result<(), String> {
        let check = |p: &str| policy.check(Path::new(p), fs).map_err(|blocked| blocked.to_string());
        match self {
            Op::Move(from, to) => check(from).and_then(|()| check(to)),
            Op::Trash(path) => {
                check(path)?;
                if has_recycle_bin(Path::new(path)) {
                    Ok(())
                } else {
                    Err("not on this PC's own drive, so it can't go to the Recycle Bin".into())
                }
            }
            // It sits inside the Recycle Bin, which the safety rules block on
            // purpose; only the place it goes back to is checked.
            Op::Restore(item) => check(&item.original_path().display().to_string()),
        }
    }

    /// What the undo log records: source, destination (none for the Recycle Bin), action.
    fn log_row(&self) -> (String, Option<String>, &'static str) {
        match self {
            Op::Move(from, to) => (from.clone(), Some(to.clone()), "move"),
            Op::Trash(path) => (path.clone(), None, "trash"),
            Op::Restore(item) => {
                (item.id.to_string_lossy().into_owned(), Some(item.original_path().display().to_string()), "move")
            }
        }
    }

    fn run(&self) -> Result<(), String> {
        match self {
            Op::Move(from, to) => move_no_replace(Path::new(from), Path::new(to)).map_err(|e| why(&e)),
            Op::Trash(path) => trash::delete(path).map_err(|e| why_trash(&e)),
            // Refuses (RestoreCollision) if something is already at the original place.
            Op::Restore(item) => trash::os_limited::restore_all([item.clone()]).map_err(|e| why_trash(&e)),
        }
    }
}

/// Do each change, by the rules:
/// 1. safety check (a blocked one is reported, never touched);
/// 2. ONE save writes a `pending` row for every change, so the whole batch is in
///    the undo log on disk before any file is touched;
/// 3. the changes; 4. ONE save marks each row `done` or `failed`.
/// One save per step instead of two per file: that took 1.9 ms per file.
/// Outer error = stop (the undo log failed). Inner = this file's reason to show.
pub(crate) fn logged_ops(
    conn: &Connection,
    policy: &SafetyPolicy,
    run_id: &str,
    ops: &[Op],
    on_progress: &mut dyn FnMut(Progress),
) -> AppResult<Vec<Result<(), String>>> {
    let fs = CachedFs::default();
    let mut outcomes: Vec<Result<(), String>> = ops.iter().map(|op| op.check(policy, &fs)).collect();

    // `unchecked_transaction` = a transaction on a shared `&Connection`; fine
    // because the database mutex already gives us the connection to ourselves.
    let tx = conn.unchecked_transaction()?;
    let mut ids = vec![None; ops.len()];
    for (i, op) in ops.iter().enumerate() {
        if outcomes[i].is_ok() {
            let (source, dest, action) = op.log_row();
            tx.execute(
                "INSERT INTO operations (run_id, source_path, dest_path, action) VALUES (?1, ?2, ?3, ?4)",
                params![run_id, source, dest, action],
            )?;
            ids[i] = Some(tx.last_insert_rowid());
        }
    }
    tx.commit()?;

    // Recycle Bin: one Windows request for all the files (one by one took 30 ms
    // each). Its errors don't say which files failed, so each one is checked below.
    let to_trash: Vec<&str> = ops
        .iter()
        .zip(&ids)
        .filter_map(|(op, id)| match (op, id) {
            (Op::Trash(path), Some(_)) => Some(path.as_str()),
            _ => None,
        })
        .collect();
    if !to_trash.is_empty() {
        let _ = trash::delete_all(&to_trash);
    }

    let mut last_report = Instant::now();
    on_progress(Progress { done: 0, total: ops.len() });
    for (i, op) in ops.iter().enumerate() {
        // At most ~10 reports a second: more would only slow the moves down.
        if last_report.elapsed() >= Duration::from_millis(100) {
            on_progress(Progress { done: i, total: ops.len() });
            last_report = Instant::now();
        }
        if ids[i].is_some() {
            outcomes[i] = match op {
                // Gone = recycled (the library never deletes for good, and has_recycle_bin
                // was checked). Still there: try it alone, which gives Windows' reason.
                Op::Trash(path) if Path::new(path).try_exists().ok() == Some(false) => Ok(()),
                // shortcut: restores go one by one (~20 ms each); batch them like the
                // Recycle Bin above if undoing thousands of duplicates gets common.
                op => op.run(),
            };
        }
    }

    on_progress(Progress { done: ops.len(), total: ops.len() });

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
        // A folder with an open file inside fails with "access denied", not "in use".
        Some(5) => "in use by another program, or Windows doesn't allow moving it".into(),
        Some(80 | 183) => "a file with that name is already there".into(),
        Some(2 | 3) => "no longer there".into(),
        _ => e.to_string(),
    }
}

/// Recycle Bin errors -> the same plain words.
fn why_trash(e: &trash::Error) -> String {
    match e {
        trash::Error::RestoreCollision { .. } => "a file with that name is already there".into(),
        // 0x8007xxxx = an ordinary Windows error code xxxx, wrapped by the shell.
        trash::Error::Os { code, .. } if (*code as u32) >> 16 == 0x8007 => {
            why(&std::io::Error::from_raw_os_error(code & 0xFFFF))
        }
        // The shell's own "copy engine" codes for the same two situations.
        trash::Error::Os { code, description } => match *code as u32 {
            0x8027_0027 | 0x8027_0028 => why(&std::io::Error::from_raw_os_error(32)), // sharing violation
            0x8027_0021 | 0x8027_0022 => why(&std::io::Error::from_raw_os_error(5)), // access denied
            _ => description.clone(),
        },
        other => other.to_string(),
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
        let photo = write("beach.jpg", "new beach");
        // Dated April 2023, so it goes into new `Images\2023\04 April` folders.
        let april_2023 = UNIX_EPOCH + std::time::Duration::from_secs(1_681_300_000);
        fs::File::options().write(true).open(&photo).unwrap().set_modified(april_2023).unwrap();
        write("report.pdf", "report");
        let unticked = write("letter.pdf", "letter");
        let locked = write("open.pdf", "open");
        write(r"Bali trip\a.jpg", "a"); // a whole folder moves
        write(r"Bali trip\day 2\b.jpg", "b");
        let locked_inside = write(r"Concert\c.jpg", "c"); // a folder with a file in use
        let before = listing(&root);

        let conn = memory_db();
        let mut approved: Vec<String> =
            plan(&root).unwrap().moves.into_iter().map(|m| m.source).filter(|s| !s.ends_with("letter.pdf")).collect();
        approved.push(r"C:\Windows\win.ini".into()); // not in the plan (like a file gone since the preview): stays, and is reported

        // Another program holds these open without sharing, like Word does.
        let open_exclusively = |p: &Path| fs::OpenOptions::new().read(true).share_mode(0).open(p).unwrap();
        let handles = (open_exclusively(&locked), open_exclusively(&locked_inside));
        let run = run_organize(&conn, &root, &approved, &mut |_| {}).unwrap();
        drop(handles);

        assert_eq!(run.moved, 3);
        let failed: Vec<_> = run.failed.iter().map(|f| (Path::new(&f.path).file_name().unwrap(), f.reason.as_str())).collect();
        assert_eq!(
            failed,
            [
                ("Concert".as_ref(), "in use by another program, or Windows doesn't allow moving it"),
                ("open.pdf".as_ref(), "in use by another program"),
                ("win.ini".as_ref(), "stays: it changed since the preview, or couldn't be read"),
            ]
        );
        assert_eq!(fs::read_to_string(root.join(r"Images\2023\04 April\beach.jpg")).unwrap(), "new beach");
        assert_eq!(fs::read_to_string(root.join(r"Images\beach.jpg")).unwrap(), "old beach");
        assert_eq!(fs::read_to_string(root.join(r"Images\Bali trip\day 2\b.jpg")).unwrap(), "b");
        assert!(root.join(r"Documents\report.pdf").exists());
        assert!(unticked.exists() && locked.exists() && locked_inside.exists());

        let summary = |moved, put_back| RunSummary {
            kind: "tidy".into(),
            run_id: run.run_id.clone(),
            folder: root.display().to_string(),
            started: runs(&conn).unwrap()[0].started.clone(),
            moved,
            put_back,
        };
        assert_eq!(runs(&conn).unwrap(), [summary(3, 0)]);

        let undo = run_undo(&conn, &run.run_id, &mut |_| {}).unwrap();
        assert_eq!(undo.restored, 3);
        assert_eq!(runs(&conn).unwrap(), [summary(0, 3)], "one entry: Undo's own moves aren't listed");
        assert!(undo.failed.is_empty());
        assert_eq!(listing(&root), before, "everything back; the new Documents, 2023 and April folders are gone");

        let statuses: Vec<String> = conn
            .prepare("SELECT status FROM operations WHERE run_id = ?1 ORDER BY id")
            .unwrap()
            .query_map([&run.run_id], |r| r.get(0))
            .unwrap()
            .map(Result::unwrap)
            .collect();
        // Plan order: folders "Bali trip", "Concert", then files beach, open, report.
        assert_eq!(statuses, ["undone", "failed", "undone", "failed", "undone"]);
        assert_eq!(run_undo(&conn, &run.run_id, &mut |_| {}).unwrap().restored, 0, "undoing twice does nothing");
    }

    #[test]
    fn failed_moves_leave_no_empty_folders_behind() {
        use std::os::windows::fs::OpenOptionsExt;
        let _guard = lock_playground();
        let dir = playground_tempdir("empty-");
        let root = dunce::canonicalize(dir.path()).unwrap();
        let photo = root.join("beach.jpg");
        fs::write(&photo, "pic").unwrap();
        let before = listing(&root);

        let conn = memory_db();
        let approved: Vec<String> = plan(&root).unwrap().moves.into_iter().map(|m| m.source).collect();
        let handle = fs::OpenOptions::new().read(true).share_mode(0).open(&photo).unwrap(); // "in use"
        let run = run_organize(&conn, &root, &approved, &mut |_| {}).unwrap();
        drop(handle);

        assert_eq!((run.moved, run.failed.len()), (0, 1));
        assert!(runs(&conn).unwrap().is_empty(), "nothing moved, so nothing to list");
        assert_eq!(listing(&root), before, "no empty Images / year / month folders left");
    }

    /// `Documents` here is a junction (a folder link) into an AppData folder. The
    /// destination doesn't exist yet, but the check must still see where it leads.
    #[test]
    fn never_moves_a_file_through_a_folder_link() {
        let _guard = lock_playground();
        let dir = playground_tempdir("junction-");
        let base = dunce::canonicalize(dir.path()).unwrap();
        let app_folder = base.join(r"AppData\Roaming\SomeApp");
        let root = base.join("Downloads");
        fs::create_dir_all(&app_folder).unwrap();
        fs::create_dir(&root).unwrap();
        fs::write(root.join("report.pdf"), "report").unwrap();
        let made = std::process::Command::new("cmd")
            .args(["/C", "mklink", "/J"])
            .arg(root.join("Documents"))
            .arg(&app_folder)
            .output()
            .unwrap();
        assert!(made.status.success(), "couldn't make the junction: {made:?}");

        let conn = memory_db();
        let approved: Vec<String> = plan(&root).unwrap().moves.into_iter().map(|m| m.source).collect();
        assert_eq!(approved.len(), 1);
        let run = run_organize(&conn, &root, &approved, &mut |_| {}).unwrap();

        assert_eq!(run.moved, 0);
        assert_eq!(run.failed[0].reason, safety::BlockReason::AppData.to_string());
        assert!(root.join("report.pdf").exists());
        assert_eq!(fs::read_dir(&app_folder).unwrap().count(), 0, "nothing landed in AppData");
    }

    /// Crash recovery: start-up settles what a crash left `pending` (a tidy-up and an Undo), then Undo works as usual.
    #[test]
    fn crash_leftovers_are_settled_at_start_up() {
        let _guard = lock_playground();
        let dir = playground_tempdir("crash-");
        let root = dunce::canonicalize(dir.path()).unwrap();
        fs::create_dir(root.join("Documents")).unwrap();
        // The app crashed after moving report.pdf, before moving letter.pdf.
        let (report, report_moved) = (root.join("report.pdf"), root.join(r"Documents\report.pdf"));
        let (letter, letter_dest) = (root.join("letter.pdf"), root.join(r"Documents\letter.pdf"));
        fs::write(&report_moved, "report").unwrap();
        fs::write(&letter, "letter").unwrap();

        let conn = memory_db();
        for (from, to) in [(&report, &report_moved), (&letter, &letter_dest)] {
            conn.execute(
                "INSERT INTO operations (run_id, source_path, dest_path, action) VALUES ('run-crash', ?1, ?2, 'move')",
                params![from.display().to_string(), to.display().to_string()],
            )
            .unwrap(); // status defaults to 'pending'
        }

        // And another run whose Undo stopped after moving notes.txt back (logged later, so listed first).
        let (notes, notes_moved) = (root.join("notes.txt"), root.join(r"Documents\notes.txt"));
        fs::write(&notes, "notes").unwrap();
        let (notes, notes_moved) = (notes.display().to_string(), notes_moved.display().to_string());
        conn.execute(
            "INSERT INTO operations (run_id, source_path, dest_path, action, status) VALUES ('run-0', ?1, ?2, 'move', 'done')",
            params![notes, notes_moved],
        )
        .unwrap();
        conn.execute(
            "INSERT INTO operations (run_id, source_path, dest_path, action) VALUES ('run-0-undo', ?1, ?2, 'move')",
            params![notes_moved, notes],
        )
        .unwrap();

        // The Recycle Bin side (no dest), and a row that can't be settled.
        let log = |run: &str, from: &Path, to: Option<&Path>, action: &str, status: &str| {
            conn.execute(
                "INSERT INTO operations (run_id, source_path, dest_path, action, status) VALUES (?1, ?2, ?3, ?4, ?5)",
                params![run, from.display().to_string(), to.map(|p| p.display().to_string()), action, status],
            )
            .unwrap();
        };
        // The user deleted gone.txt before restarting: neither place has it, so it stays pending, not announced.
        log("run-gone", &root.join("gone.txt"), Some(&root.join(r"Documents\gone.txt")), "move", "pending");
        // A junk run stopped after recycling old.tmp: gone from its place = recycled.
        log("run-junk", &root.join("old.tmp"), None, "trash", "pending");
        // A duplicates run whose Undo stopped after bringing copy.txt back from the Recycle Bin.
        fs::write(root.join("copy.txt"), "copy").unwrap();
        log("run-bin", &root.join("copy.txt"), None, "trash", "done");
        log("run-bin-undo", &root.join("$RABC123.txt"), Some(&root.join("copy.txt")), "move", "pending");

        // Start-up after the crash: the log is made to match the disk.
        let interrupted = settle_interrupted(&conn).unwrap();
        let summary = |r: &RunSummary| (r.run_id.clone(), r.moved, r.put_back);
        assert_eq!(
            interrupted.iter().map(summary).collect::<Vec<_>>(),
            [("run-bin".into(), 0, 1), ("run-junk".into(), 1, 0), ("run-0".into(), 0, 1), ("run-crash".into(), 1, 0)]
        );
        let status = |like: &str| -> String {
            conn.query_row("SELECT status FROM operations WHERE source_path LIKE ?1", [like], |r| r.get(0)).unwrap()
        };
        assert_eq!((status("%letter.pdf"), status("%report.pdf")), ("failed".into(), "done".into()));
        assert_eq!((status("%old.tmp"), status("%copy.txt"), status("%gone.txt")), ("done".into(), "undone".into(), "pending".into()));
        assert!(settle_interrupted(&conn).unwrap().is_empty(), "nothing left to settle, and gone.txt isn't announced again");

        let undo = run_undo(&conn, "run-crash", &mut |_| {}).unwrap();
        assert_eq!(undo.restored, 1);
        assert_eq!(fs::read_to_string(&report).unwrap(), "report", "the moved file is back");
        assert_eq!(fs::read_to_string(&letter).unwrap(), "letter", "the unmoved file is untouched");
        assert!(undo.failed.is_empty(), "letter.pdf never moved: nothing to report");
        assert_eq!(
            runs(&conn).unwrap().iter().map(summary).collect::<Vec<_>>(),
            [
                ("run-bin".into(), 0, 1),
                ("run-junk".into(), 1, 0),
                ("run-gone".into(), 1, 0),
                ("run-0".into(), 0, 1),
                ("run-crash".into(), 0, 1)
            ]
        );
    }

    /// Read-only: the plan for the fixture Downloads folder (scripts/make-fixtures.mjs).
    #[test]
    fn plans_playground_downloads() {
        let downloads = Path::new(env!("CARGO_MANIFEST_DIR")).join(r"..\test-playground\Downloads");
        if !downloads.exists() {
            return;
        }
        let plan = plan(&downloads).unwrap();
        let name = |p: &str| Path::new(p).file_name().unwrap().to_string_lossy().into_owned();
        let mut per_type = std::collections::BTreeMap::new();
        for m in plan.moves.iter().filter(|m| !m.is_folder) {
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
        // Taken April 2023 (EXIF), though the file says February 2024: date taken wins.
        let copy = plan.moves.iter().find(|m| m.source.ends_with("beach copy.jpg")).unwrap();
        assert!(copy.dest.ends_with(r"Images\2023\04 April\beach copy.jpg"), "{}", copy.dest);

        let folders: Vec<_> = plan.moves.iter().filter(|m| m.is_folder).map(|m| (name(&m.source), m.category)).collect();
        assert_eq!(folders, [("Bali trip".to_string(), "Images"), ("Old installers".to_string(), "Installers")]);

        let mut left: Vec<_> = plan.skipped.iter().map(|s| (name(&s.path), s.reason)).collect();
        left.sort();
        let expected_left = [
            ("Mixed stuff", "mixed contents (open it to tidy it on its own)"),
            ("New folder", "empty"),
            ("New folder (2)", "empty"),
            ("Old projects", "contains a code project or protected folder"),
            ("PortableTool", "looks like a program"),
            ("Saved page.html", "part of a saved web page"),
            ("Saved page_files", "part of a saved web page"),
            ("Unconfirmed 482911.crdownload", "unknown type"),
            ("big-video.mp4.crdownload", "unknown type"),
            ("temp_1234.tmp", "unknown type"),
            ("~$draft.docx", "Office temporary file"),
            ("~WRL0001.tmp", "unknown type"),
        ];
        assert_eq!(left, expected_left.map(|(n, r)| (n.to_string(), r)));
    }

    /// Read-only: the fixture Photos have a "date taken" that differs from their file date.
    #[test]
    fn plans_playground_photos_by_date_taken() {
        let photos = Path::new(env!("CARGO_MANIFEST_DIR")).join(r"..\test-playground\Photos");
        if !photos.exists() {
            return;
        }
        let plan = plan(&photos).unwrap();
        let dests: Vec<_> = plan.moves.iter().map(|m| m.dest.strip_prefix(&plan.root).unwrap()).collect();
        assert_eq!(
            dests,
            [
                r"\Images\2019\07 July\DSC_0001.JPG",
                r"\Images\2019\07 July\DSC_0002.JPG",
                r"\Images\2023\04 April\IMG_0420.jpeg",
                r"\Images\2024\07 July\IMG_1234.HEIC", // not a real HEIC: its file date
                r"\Images\2021\12 December\PXL_20211224_190000.jpg",
                r"\Images\2018\02 February\no-exif-photo.jpg", // no date taken: its file date
            ]
        );
    }

    #[test]
    fn refuses_blocked_folders() {
        assert!(matches!(plan(Path::new(r"C:\Windows")), Err(AppError::Blocked(_))));
        let conn = memory_db();
        assert!(matches!(run_organize(&conn, Path::new(r"C:\Windows"), &[], &mut |_| {}), Err(AppError::Blocked(_))));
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
        let run = run_organize(&conn, &root, &approved, &mut |_| {}).unwrap();
        let organize_time = t.elapsed();
        let t = Instant::now();
        let undo = run_undo(&conn, &run.run_id, &mut |_| {}).unwrap();
        let undo_time = t.elapsed();

        assert_eq!(run.moved, 20_000);
        assert_eq!(undo.restored, 20_000);
        println!("BENCH 20,000 files: preview {plan_time:?} | organize {organize_time:?} | undo {undo_time:?}");
    }

    /// Speed check for whole-folder moves: 200 photo folders of 100 files each.
    #[test]
    #[ignore]
    fn bench_tidy_200_folders() {
        use std::time::Instant;
        let _guard = lock_playground();
        let dir = playground_tempdir("bench-");
        let root = dunce::canonicalize(dir.path()).unwrap();
        for a in 0..200 {
            let album = root.join(format!("album {a}"));
            fs::create_dir(&album).unwrap();
            for f in 0..100 {
                fs::write(album.join(format!("photo {f}.jpg")), [0u8; 100]).unwrap();
            }
        }
        let db_dir = tempfile::tempdir().unwrap();
        let conn = db::open(db_dir.path()).unwrap();

        let t = Instant::now();
        let approved: Vec<String> = plan(&root).unwrap().moves.into_iter().map(|m| m.source).collect();
        let plan_time = t.elapsed();
        let t = Instant::now();
        let run = run_organize(&conn, &root, &approved, &mut |_| {}).unwrap();
        let organize_time = t.elapsed();
        let t = Instant::now();
        let undo = run_undo(&conn, &run.run_id, &mut |_| {}).unwrap();
        let undo_time = t.elapsed();

        assert_eq!(run.moved, 200);
        assert_eq!(undo.restored, 200);
        println!("BENCH 200 folders / 20,000 files: preview {plan_time:?} | tidy {organize_time:?} | undo {undo_time:?}");
    }
}
