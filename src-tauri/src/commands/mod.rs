//! Tauri commands: the only functions the frontend can call.
//!
//! Keep these thin. They validate input (always via `safety`), hand off to
//! `core` / `db`, and convert errors into `AppError`. Every command here must
//! also be listed in `generate_handler!` in `lib.rs` and get a typed wrapper
//! in `src/lib/commands.ts`.

pub mod app;
pub mod scan;
pub mod organize;
pub mod duplicates;
pub mod junk;

#[cfg(test)]
pub mod test_support {
    use std::path::Path;
    use std::sync::{Mutex, MutexGuard};

    /// Tests that add files inside test-playground/ hold this lock, so the
    /// exact-count scan test never sees their temporary files.
    static PLAYGROUND_LOCK: Mutex<()> = Mutex::new(());

    pub fn lock_playground() -> MutexGuard<'static, ()> {
        // A failed test "poisons" the lock; the lock itself is still fine to use.
        PLAYGROUND_LOCK.lock().unwrap_or_else(|e| e.into_inner())
    }

    /// A temporary folder inside test-playground/ (safe to organize in dev
    /// builds), deleted again when the returned value is dropped.
    pub fn playground_tempdir(prefix: &str) -> tempfile::TempDir {
        let playground = Path::new(env!("CARGO_MANIFEST_DIR")).join("..").join("test-playground");
        std::fs::create_dir_all(&playground).unwrap();
        tempfile::Builder::new().prefix(prefix).tempdir_in(&playground).unwrap()
    }
}
