//! SQLite storage. The `operations` table is the undo log: every move/rename
//! is written here (status `pending`) BEFORE it touches disk, then updated to
//! `done` or `failed` afterwards.

use std::path::Path;
use std::sync::Mutex;

use rusqlite::Connection;

use crate::error::AppResult;

/// File name inside the app's local data folder
/// (`%LOCALAPPDATA%\com.tiddybuddy.app\`).
pub const DB_FILE_NAME: &str = "tiddybuddy.db";

/// Shared handle stored in Tauri's state. `rusqlite::Connection` can't be used
/// from two threads at once, so it sits behind a `Mutex`.
pub struct Db {
    pub conn: Mutex<Connection>,
    /// Full path of the database file, shown in the UI for transparency.
    pub path: std::path::PathBuf,
    /// Runs a crash interrupted last time, found at start-up (shown once in the UI).
    pub interrupted: Vec<crate::commands::organize::RunSummary>,
}

/// Schema migrations, applied in order. The number of migrations already
/// applied is stored in SQLite's built-in `PRAGMA user_version`.
///
/// To change the schema later: ADD a new string to the end of this list.
/// Never edit one that has already shipped.
const MIGRATIONS: &[&str] = &[
    // 1: the undo log.
    r#"
    CREATE TABLE operations (
        id          INTEGER PRIMARY KEY AUTOINCREMENT,
        run_id      TEXT    NOT NULL,              -- groups the moves of one "Organize" click
        source_path TEXT    NOT NULL,
        dest_path   TEXT,                          -- NULL when sent to the Recycle Bin
        action      TEXT    NOT NULL CHECK (action IN ('move', 'rename', 'trash')),
        timestamp   TEXT    NOT NULL DEFAULT (strftime('%Y-%m-%dT%H:%M:%fZ', 'now')), -- UTC, ISO 8601
        status      TEXT    NOT NULL DEFAULT 'pending'
                    CHECK (status IN ('pending', 'done', 'failed', 'undone'))
    );
    CREATE INDEX idx_operations_run_id ON operations (run_id);
    "#,
    // 2: folders an "Organize" run created, so undo can remove them again
    // (only if empty) without touching folders the user already had.
    r#"
    CREATE TABLE created_folders (
        run_id TEXT NOT NULL,
        path   TEXT NOT NULL
    );
    CREATE INDEX idx_created_folders_run_id ON created_folders (run_id);
    "#,
    // 3: what each run was, for the History page. Runs from before this have
    // no row: they were all "tidy" runs of their moved items' parent folder.
    r#"
    CREATE TABLE runs (
        run_id TEXT PRIMARY KEY,
        kind   TEXT NOT NULL CHECK (kind IN ('tidy', 'duplicates')),
        root   TEXT NOT NULL               -- the folder the user chose
    );
    "#,
    // 4: a new run kind, 'junk'. SQLite can't change a CHECK in place, so the
    // table is copied into a new one (inside the migration's transaction).
    r#"
    CREATE TABLE runs_new (
        run_id TEXT PRIMARY KEY,
        kind   TEXT NOT NULL CHECK (kind IN ('tidy', 'duplicates', 'junk')),
        root   TEXT NOT NULL
    );
    INSERT INTO runs_new (run_id, kind, root) SELECT run_id, kind, root FROM runs;
    DROP TABLE runs;
    ALTER TABLE runs_new RENAME TO runs;
    "#,
];

/// Open (creating if needed) the database file in `data_dir` and bring its
/// schema up to date.
pub fn open(data_dir: &Path) -> AppResult<Connection> {
    std::fs::create_dir_all(data_dir)?;
    let mut conn = Connection::open(data_dir.join(DB_FILE_NAME))?;
    // WAL = crash-safe writes that don't block reads.
    conn.pragma_update(None, "journal_mode", "WAL")?;
    // With WAL, NORMAL still survives an app crash; only a power cut can lose
    // the last few status updates. Saves a disk flush per logged move.
    conn.pragma_update(None, "synchronous", "NORMAL")?;
    migrate(&mut conn)?;
    Ok(conn)
}

/// Apply any migrations this database hasn't seen yet, in one transaction.
pub fn migrate(conn: &mut Connection) -> rusqlite::Result<()> {
    let current = schema_version(conn)?;
    if current >= MIGRATIONS.len() {
        return Ok(());
    }
    let tx = conn.transaction()?;
    for sql in &MIGRATIONS[current..] {
        tx.execute_batch(sql)?;
    }
    // SQLite integers are signed 64-bit, hence the `as i64`.
    tx.pragma_update(None, "user_version", MIGRATIONS.len() as i64)?;
    tx.commit()
}

/// How many migrations this database has applied.
fn schema_version(conn: &Connection) -> rusqlite::Result<usize> {
    let version: i64 = conn.pragma_query_value(None, "user_version", |row| row.get(0))?;
    Ok(version.max(0) as usize)
}

/// Number of rows in the undo log. Used by the app-info command.
pub fn operation_count(conn: &Connection) -> rusqlite::Result<u64> {
    let count: i64 = conn.query_row("SELECT COUNT(*) FROM operations", [], |row| row.get(0))?;
    Ok(count.max(0) as u64)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn columns(conn: &Connection, table: &str) -> Vec<String> {
        let mut stmt = conn.prepare(&format!("PRAGMA table_info({table})")).unwrap();
        stmt.query_map([], |row| row.get::<_, String>(1)).unwrap().map(Result::unwrap).collect()
    }

    #[test]
    fn creates_operations_table() {
        let mut conn = Connection::open_in_memory().unwrap();
        migrate(&mut conn).unwrap();
        assert_eq!(
            columns(&conn, "operations"),
            ["id", "run_id", "source_path", "dest_path", "action", "timestamp", "status"]
        );
        let count: i64 = conn.query_row("SELECT COUNT(*) FROM operations", [], |r| r.get(0)).unwrap();
        assert_eq!(count, 0);
    }

    #[test]
    fn migrating_twice_is_harmless() {
        let mut conn = Connection::open_in_memory().unwrap();
        migrate(&mut conn).unwrap();
        migrate(&mut conn).unwrap();
        assert_eq!(schema_version(&conn).unwrap(), MIGRATIONS.len());
    }

    #[test]
    fn rejects_unknown_action_or_status() {
        let mut conn = Connection::open_in_memory().unwrap();
        migrate(&mut conn).unwrap();
        let bad_action = conn.execute(
            "INSERT INTO operations (run_id, source_path, action) VALUES ('r1', 'C:\\a', 'delete')",
            [],
        );
        assert!(bad_action.is_err(), "permanent delete is not a valid action");
        let ok = conn.execute(
            "INSERT INTO operations (run_id, source_path, dest_path, action) VALUES ('r1', 'C:\\a', 'C:\\b', 'move')",
            [],
        );
        assert_eq!(ok.unwrap(), 1);
        let status: String =
            conn.query_row("SELECT status FROM operations", [], |r| r.get(0)).unwrap();
        assert_eq!(status, "pending");
    }

    #[test]
    fn open_creates_file_on_disk() {
        let dir = tempfile::tempdir().unwrap();
        let data_dir = dir.path().join("nested").join("app");
        open(&data_dir).unwrap();
        assert!(data_dir.join(DB_FILE_NAME).exists());
    }
}
