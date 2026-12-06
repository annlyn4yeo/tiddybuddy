//! Path guards. **Every** file operation must pass `is_path_allowed` first.
//!
//! The rules (see CLAUDE.md) block:
//! - the drive root itself (`C:\`)
//! - Windows system folders: `Windows`, `Program Files`, `Program Files (x86)`,
//!   `ProgramData` (on any drive), plus `$Recycle.Bin` and `System Volume Information`
//! - anything inside an `AppData` folder
//! - code projects: any folder that contains `.git` or `node_modules`, anything
//!   *inside* such a folder, and anything inside a `.git` / `node_modules` folder
//!
//! Design note for future work: the decision logic lives in `SafetyPolicy::check`,
//! which takes the file system as a parameter (`&impl FileSystem`). That keeps the
//! rules unit-testable with a fake file system, so tests never touch real folders.

use std::path::{Component, Path, PathBuf, Prefix};

/// Why a path was blocked. Sent to the UI, so keep the messages human-readable.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum BlockReason {
    #[error("Only full paths like C:\\Users\\you\\Downloads are allowed")]
    NotAbsolute,
    #[error("A whole drive can't be organized; pick a folder inside it")]
    DriveRoot,
    #[error("{0} is a protected Windows system folder")]
    SystemFolder(String),
    #[error("AppData folders hold app settings and are never touched")]
    AppData,
    #[error("This looks like a code project ({0}), which is never touched")]
    CodeProject(String),
}

/// Folder names that are blocked when they sit directly under a drive root
/// (e.g. `C:\Windows`, `D:\Program Files`). Compared case-insensitively.
const SYSTEM_FOLDERS_AT_ROOT: &[&str] = &[
    "windows",
    "program files",
    "program files (x86)",
    "programdata",
    "$recycle.bin",
    "system volume information",
];

/// Folder names whose presence marks a code project.
const CODE_PROJECT_MARKERS: &[&str] = &[".git", "node_modules"];

/// The bits of the file system the policy needs. A trait so tests can fake it.
pub trait FileSystem {
    /// Does `path` exist (file or folder)? Must not follow cloud placeholders
    /// into a download; a plain existence check is fine.
    fn exists(&self, path: &Path) -> bool;
    /// Resolve symlinks/junctions to the real path, or `None` if the path
    /// doesn't exist yet (e.g. a destination folder we're about to create).
    fn canonicalize(&self, path: &Path) -> Option<PathBuf>;
}

/// The real Windows file system.
pub struct RealFs;

impl FileSystem for RealFs {
    fn exists(&self, path: &Path) -> bool {
        // `try_exists` distinguishes "no" from "couldn't check"; if we can't
        // check (permission denied), treat the marker as present: fail closed.
        path.try_exists().unwrap_or(true)
    }

    fn canonicalize(&self, path: &Path) -> Option<PathBuf> {
        // `dunce` returns `C:\foo` instead of std's `\\?\C:\foo` form where it's
        // safe to do so, which keeps paths readable and comparable.
        dunce::canonicalize(path).ok()
    }
}

/// The real file system, but it remembers its answers. Every file in one
/// Organize run shares the same few parent folders, so the full check stops
/// asking the disk the same question (is there a `.git` here? where does the
/// destination folder really lead?) for each file.
/// Make a fresh one per batch so answers never go stale.
#[derive(Default)]
pub struct CachedFs {
    exists: std::cell::RefCell<std::collections::HashMap<PathBuf, bool>>,
    /// Real paths found so far. Only "found" answers: a destination that doesn't
    /// exist yet is asked about once, then its (cached) folder is used.
    real: std::cell::RefCell<std::collections::HashMap<PathBuf, PathBuf>>,
}

impl FileSystem for CachedFs {
    fn exists(&self, path: &Path) -> bool {
        *self.exists.borrow_mut().entry(path.to_path_buf()).or_insert_with(|| RealFs.exists(path))
    }

    fn canonicalize(&self, path: &Path) -> Option<PathBuf> {
        if let Some(real) = self.real.borrow().get(path) {
            return Some(real.clone());
        }
        let real = RealFs.canonicalize(path)?;
        self.real.borrow_mut().insert(path.to_path_buf(), real.clone());
        Some(real)
    }
}

/// The set of rules to apply. Built once from the current machine's
/// environment, or by hand in tests.
#[derive(Debug, Clone)]
pub struct SafetyPolicy {
    /// Extra blocked folders from environment variables (e.g. `%SystemRoot%`
    /// if Windows lives somewhere unusual). Already normalized.
    extra_system_dirs: Vec<NormPath>,
    /// Dev builds only: the repo's own `test-playground/`. It lives inside this
    /// git repo, so the "inside a code project" rule would otherwise block it.
    /// Only the *ancestor* check is skipped for it; everything inside the
    /// playground is still checked normally.
    dev_playground: Option<NormPath>,
}

impl SafetyPolicy {
    /// Policy for the machine we're running on.
    pub fn for_current_system() -> Self {
        let extra_system_dirs = ["SystemRoot", "ProgramFiles", "ProgramFiles(x86)", "ProgramData"]
            .iter()
            .filter_map(|var| std::env::var_os(var))
            .filter_map(|dir| NormPath::new(Path::new(&dir)))
            .collect();

        // `cfg!(debug_assertions)` is true for `tauri dev` and `cargo test`,
        // false for release builds, so shipped apps have no playground exemption.
        let dev_playground = if cfg!(debug_assertions) {
            // CARGO_MANIFEST_DIR is `<repo>/src-tauri`, baked in at compile time.
            let playground = Path::new(env!("CARGO_MANIFEST_DIR")).join("..").join("test-playground");
            NormPath::new(&playground)
        } else {
            None
        };

        Self { extra_system_dirs, dev_playground }
    }

    /// Policy with no machine-specific extras. Used by tests.
    #[cfg(test)]
    fn bare() -> Self {
        Self { extra_system_dirs: Vec::new(), dev_playground: None }
    }

    /// Check one path. `Ok(())` means it's safe to operate on.
    pub fn check(&self, path: &Path, fs: &impl FileSystem) -> Result<(), BlockReason> {
        if !path.is_absolute() {
            return Err(BlockReason::NotAbsolute);
        }

        // Resolve junctions/symlinks so `C:\MyLink -> C:\Windows` can't sneak through.
        let resolved = resolve(path, fs);
        let norm = NormPath::new(&resolved).ok_or(BlockReason::NotAbsolute)?;

        // 1. Drive root (`C:\`) or network share root (`\\server\share`).
        if norm.parts.is_empty() {
            return Err(BlockReason::DriveRoot);
        }

        // 2. System folders directly under a drive root.
        if SYSTEM_FOLDERS_AT_ROOT.contains(&norm.parts[0].as_str()) {
            return Err(BlockReason::SystemFolder(original_name(&resolved, 0)));
        }
        if self.extra_system_dirs.iter().any(|dir| norm.starts_with(dir)) {
            return Err(BlockReason::SystemFolder(resolved.display().to_string()));
        }

        // 3. Anything with an `AppData` folder in its path.
        if norm.parts.iter().any(|p| p == "appdata") {
            return Err(BlockReason::AppData);
        }

        // 4a. Inside a `.git` or `node_modules` folder.
        if let Some(marker) = norm.parts.iter().find(|p| CODE_PROJECT_MARKERS.contains(&p.as_str())) {
            return Err(BlockReason::CodeProject(format!("inside {marker}")));
        }

        // 4b. The folder itself, or any folder above it, contains a marker.
        //     Walk upwards: `C:\a\b\c`, then `C:\a\b`, then `C:\a`, then `C:\`.
        let playground = self.dev_playground.as_ref().filter(|pg| norm.starts_with(pg));
        for ancestor in resolved.ancestors() {
            // Inside the dev playground, stop once we climb above its root:
            // the folder above it is this repo, which has `.git` and `node_modules`.
            if let Some(pg) = playground {
                let above_playground = NormPath::new(ancestor).is_none_or(|a| !a.starts_with(pg));
                if above_playground {
                    break;
                }
            }
            for marker in CODE_PROJECT_MARKERS {
                if fs.exists(&ancestor.join(marker)) {
                    return Err(BlockReason::CodeProject(format!(
                        "{} contains {marker}",
                        ancestor.display()
                    )));
                }
            }
        }

        Ok(())
    }
}

impl SafetyPolicy {
    /// Fast check for a folder met *while walking* a folder that already
    /// passed `check`. Its parents were already checked on the way down, and
    /// the walker never follows links, so only the folder's own name and
    /// contents need checking: no ancestor walk, no link resolving.
    /// Made a 20,000-file scan ~3x faster than using `check` (see `npm run bench`).
    pub fn check_subfolder(&self, path: &Path, fs: &impl FileSystem) -> Result<(), BlockReason> {
        let name = path
            .file_name()
            .map(|n| n.to_string_lossy().trim_end_matches(['.', ' ']).to_lowercase())
            .unwrap_or_default();
        if name == "appdata" {
            return Err(BlockReason::AppData);
        }
        if CODE_PROJECT_MARKERS.contains(&name.as_str()) {
            return Err(BlockReason::CodeProject(format!("inside {name}")));
        }
        if let Some(norm) = NormPath::new(path)
            && self.extra_system_dirs.iter().any(|dir| norm.starts_with(dir))
        {
            return Err(BlockReason::SystemFolder(path.display().to_string()));
        }
        for marker in CODE_PROJECT_MARKERS {
            if fs.exists(&path.join(marker)) {
                return Err(BlockReason::CodeProject(format!("{} contains {marker}", path.display())));
            }
        }
        Ok(())
    }
}

/// The one-liner the rest of the app uses: real file system, current machine.
/// (Phase 0 code calls `check_path` because it shows the reason to the user.)
#[allow(dead_code)]
pub fn is_path_allowed(path: &Path) -> bool {
    check_path(path).is_ok()
}

/// Like `is_path_allowed`, but tells you *why* a path was blocked.
pub fn check_path(path: &Path) -> Result<(), BlockReason> {
    SafetyPolicy::for_current_system().check(path, &RealFs)
}

/// Where `path` really leads, following links. A path that doesn't exist yet
/// (a move's destination) is resolved through its nearest existing folder:
/// `Downloads\Documents\a.pdf`, where `Documents` is a junction into AppData,
/// must come out as the AppData path, not as written.
fn resolve(path: &Path, fs: &impl FileSystem) -> PathBuf {
    let clean = lexical_clean(path);
    for existing in clean.ancestors() {
        if let Some(real) = fs.canonicalize(existing) {
            // The part below the existing folder, e.g. `a.pdf`. Empty if the whole path exists.
            let rest = clean.strip_prefix(existing).unwrap_or(Path::new(""));
            return if rest.as_os_str().is_empty() { real } else { real.join(rest) };
        }
    }
    clean // nothing on disk at all (or a fake file system in tests)
}

/// Resolve `.` and `..` without touching the disk: `C:\a\.\b\..\c` -> `C:\a\c`.
/// Keeps the original casing (unlike `NormPath`) so it can still be used as a path.
fn lexical_clean(path: &Path) -> PathBuf {
    let mut out = PathBuf::new();
    for component in path.components() {
        match component {
            Component::CurDir => {}
            Component::ParentDir => {
                // `pop` refuses to remove the drive/root, so `C:\..` stays `C:\`.
                out.pop();
            }
            other => out.push(other),
        }
    }
    out
}

/// The `n`th folder name after the drive, with its original casing, for messages.
fn original_name(path: &Path, n: usize) -> String {
    path.components()
        .filter_map(|c| match c {
            Component::Normal(s) => Some(s.to_string_lossy().into_owned()),
            _ => None,
        })
        .nth(n)
        .unwrap_or_default()
}

/// A path broken into lowercase pieces so comparisons are case-insensitive
/// (Windows paths are) and ignore `\\?\` prefixes, `.` and `..`.
///
/// `C:\Users\Ann\..\Bob` becomes `{ root: "c:", parts: ["users", "bob"] }`.
#[derive(Debug, Clone, PartialEq, Eq)]
struct NormPath {
    root: String,
    parts: Vec<String>,
}

impl NormPath {
    /// Returns `None` for paths without a drive or share (i.e. relative paths).
    fn new(path: &Path) -> Option<Self> {
        let mut root = None;
        let mut parts: Vec<String> = Vec::new();
        for component in path.components() {
            match component {
                Component::Prefix(prefix) => {
                    // `C:` and `\\?\C:` are the same drive; same for UNC shares.
                    root = Some(match prefix.kind() {
                        Prefix::Disk(letter) | Prefix::VerbatimDisk(letter) => {
                            format!("{}:", (letter as char).to_ascii_lowercase())
                        }
                        Prefix::UNC(server, share) | Prefix::VerbatimUNC(server, share) => format!(
                            r"\\{}\{}",
                            server.to_string_lossy().to_lowercase(),
                            share.to_string_lossy().to_lowercase()
                        ),
                        other => format!("{other:?}").to_lowercase(),
                    });
                }
                Component::RootDir | Component::CurDir => {}
                Component::ParentDir => {
                    parts.pop();
                }
                Component::Normal(name) => {
                    // Windows ignores trailing dots/spaces in names, so
                    // `C:\Windows.` would open `C:\Windows`. Strip them too.
                    let name = name.to_string_lossy();
                    parts.push(name.trim_end_matches(['.', ' ']).to_lowercase());
                }
            }
        }
        Some(Self { root: root?, parts })
    }

    /// Is `self` equal to or inside `other`?
    fn starts_with(&self, other: &NormPath) -> bool {
        self.root == other.root && self.parts.starts_with(&other.parts)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::HashSet;

    /// An in-memory file system: just a set of paths that "exist".
    /// No symlinks, so `canonicalize` always says "not found" and the policy
    /// falls back to lexical cleanup.
    struct FakeFs(HashSet<String>);

    impl FakeFs {
        fn with(paths: &[&str]) -> Self {
            Self(paths.iter().map(|p| p.to_lowercase()).collect())
        }
        fn empty() -> Self {
            Self::with(&[])
        }
    }

    impl FileSystem for FakeFs {
        fn exists(&self, path: &Path) -> bool {
            self.0.contains(&path.to_string_lossy().to_lowercase())
        }
        fn canonicalize(&self, _path: &Path) -> Option<PathBuf> {
            None
        }
    }

    fn check(path: &str, fs: &FakeFs) -> Result<(), BlockReason> {
        SafetyPolicy::bare().check(Path::new(path), fs)
    }

    #[test]
    fn allows_normal_user_folders() {
        let fs = FakeFs::empty();
        assert_eq!(check(r"C:\Users\ann\Downloads", &fs), Ok(()));
        assert_eq!(check(r"C:\Users\ann\Desktop\Old stuff", &fs), Ok(()));
        assert_eq!(check(r"D:\Photos\2024", &fs), Ok(()));
        assert_eq!(check(r"C:\Users\ann\Documents\Résumé 📄", &fs), Ok(()));
    }

    #[test]
    fn blocks_relative_paths() {
        assert_eq!(check(r"Downloads", &FakeFs::empty()), Err(BlockReason::NotAbsolute));
        assert_eq!(check(r"..\Windows", &FakeFs::empty()), Err(BlockReason::NotAbsolute));
    }

    #[test]
    fn blocks_drive_roots() {
        let fs = FakeFs::empty();
        assert_eq!(check(r"C:\", &fs), Err(BlockReason::DriveRoot));
        assert_eq!(check(r"D:\", &fs), Err(BlockReason::DriveRoot));
        assert_eq!(check(r"\\?\C:\", &fs), Err(BlockReason::DriveRoot));
        assert_eq!(check(r"\\nas\share", &fs), Err(BlockReason::DriveRoot));
        // `..` can't climb back up to the root.
        assert_eq!(check(r"C:\Users\..", &fs), Err(BlockReason::DriveRoot));
    }

    #[test]
    fn blocks_windows_folder_and_everything_inside() {
        let fs = FakeFs::empty();
        for path in [
            r"C:\Windows",
            r"C:\Windows\System32",
            r"c:\windows\system32\drivers",
            r"C:\WINDOWS\Temp",
            r"\\?\C:\Windows\System32", // verbatim long-path prefix
        ] {
            assert!(matches!(check(path, &fs), Err(BlockReason::SystemFolder(_))), "{path}");
        }
    }

    #[test]
    fn blocks_program_files_and_program_data() {
        let fs = FakeFs::empty();
        for path in [
            r"C:\Program Files",
            r"C:\Program Files\Mozilla Firefox",
            r"C:\Program Files (x86)",
            r"C:\Program Files (x86)\Steam\steamapps",
            r"C:\ProgramData",
            r"C:\ProgramData\Microsoft",
            r"D:\Program Files\Something", // second drive too
            r"C:\$Recycle.Bin",
        ] {
            assert!(matches!(check(path, &fs), Err(BlockReason::SystemFolder(_))), "{path}");
        }
    }

    #[test]
    fn does_not_block_lookalike_names() {
        // Only exact folder names at the drive root are system folders.
        let fs = FakeFs::empty();
        assert_eq!(check(r"C:\Users\ann\Windows Wallpapers", &fs), Ok(()));
        assert_eq!(check(r"C:\Users\ann\Documents\Windows", &fs), Ok(()));
        assert_eq!(check(r"C:\Program Files Backup", &fs), Ok(()));
    }

    #[test]
    fn cannot_sneak_into_system_folders_with_dot_dot_or_trailing_dots() {
        let fs = FakeFs::empty();
        assert!(matches!(
            check(r"C:\Users\ann\..\..\Windows\System32", &fs),
            Err(BlockReason::SystemFolder(_))
        ));
        assert!(matches!(check(r"C:\Windows.\System32", &fs), Err(BlockReason::SystemFolder(_))));
        assert!(matches!(check(r"C:\Windows \System32", &fs), Err(BlockReason::SystemFolder(_))));
    }

    #[test]
    fn blocks_env_var_system_dirs() {
        // e.g. Windows installed at E:\WinOS: `%SystemRoot%` catches it.
        let policy = SafetyPolicy {
            extra_system_dirs: vec![NormPath::new(Path::new(r"E:\WinOS")).unwrap()],
            dev_playground: None,
        };
        let result = policy.check(Path::new(r"E:\WinOS\System32"), &FakeFs::empty());
        assert!(matches!(result, Err(BlockReason::SystemFolder(_))));
    }

    #[test]
    fn blocks_appdata() {
        let fs = FakeFs::empty();
        for path in [
            r"C:\Users\ann\AppData",
            r"C:\Users\ann\AppData\Local",
            r"C:\Users\ann\AppData\Roaming\Code",
            r"C:\Users\ann\appdata\local\temp",
        ] {
            assert_eq!(check(path, &fs), Err(BlockReason::AppData), "{path}");
        }
    }

    #[test]
    fn blocks_folder_that_contains_git_or_node_modules() {
        let fs = FakeFs::with(&[r"C:\code\myapp\.git", r"C:\code\website\node_modules"]);
        assert!(matches!(check(r"C:\code\myapp", &fs), Err(BlockReason::CodeProject(_))));
        assert!(matches!(check(r"C:\code\website", &fs), Err(BlockReason::CodeProject(_))));
        // The parent of a project is fine; its scan will skip the project.
        assert_eq!(check(r"C:\code", &fs), Ok(()));
    }

    #[test]
    fn blocks_subfolders_of_a_code_project() {
        let fs = FakeFs::with(&[r"C:\code\myapp\.git"]);
        assert!(matches!(check(r"C:\code\myapp\src", &fs), Err(BlockReason::CodeProject(_))));
        assert!(matches!(
            check(r"C:\code\myapp\assets\images\logo.png", &fs),
            Err(BlockReason::CodeProject(_))
        ));
    }

    #[test]
    fn blocks_paths_inside_git_or_node_modules() {
        // Even if the marker check on disk can't see them.
        let fs = FakeFs::empty();
        assert!(matches!(check(r"C:\x\.git\objects", &fs), Err(BlockReason::CodeProject(_))));
        assert!(matches!(check(r"C:\x\node_modules\react", &fs), Err(BlockReason::CodeProject(_))));
        assert!(matches!(check(r"C:\x\NODE_MODULES", &fs), Err(BlockReason::CodeProject(_))));
    }

    #[test]
    fn dev_playground_is_exempt_from_repo_ancestor_check_only() {
        // The playground sits inside the repo, which has .git and node_modules.
        let fs = FakeFs::with(&[
            r"C:\dev\some-repo\.git",
            r"C:\dev\some-repo\node_modules",
            r"C:\dev\some-repo\test-playground\fake-project\.git",
        ]);
        let policy = SafetyPolicy {
            extra_system_dirs: Vec::new(),
            dev_playground: NormPath::new(Path::new(r"C:\dev\some-repo\test-playground")),
        };
        let check = |p: &str| policy.check(Path::new(p), &fs);

        assert_eq!(check(r"C:\dev\some-repo\test-playground"), Ok(()));
        assert_eq!(check(r"C:\dev\some-repo\test-playground\Downloads"), Ok(()));
        // A code project *inside* the playground is still blocked...
        assert!(matches!(
            check(r"C:\dev\some-repo\test-playground\fake-project\src"),
            Err(BlockReason::CodeProject(_))
        ));
        // ...and the rest of the repo is still blocked.
        assert!(matches!(check(r"C:\dev\some-repo\src"), Err(BlockReason::CodeProject(_))));
    }

    #[test]
    fn subfolder_check_agrees_with_full_check() {
        // For folders under an allowed parent, the fast check must give the
        // same yes/no as the full one.
        let fs = FakeFs::with(&[
            r"C:\Users\ann\Downloads\site\.git",
            r"C:\Users\ann\Downloads\tool\node_modules",
        ]);
        let policy = SafetyPolicy {
            extra_system_dirs: vec![NormPath::new(Path::new(r"C:\Users\ann\Downloads\WinOS")).unwrap()],
            dev_playground: None,
        };
        for child in [
            r"C:\Users\ann\Downloads\Photos",
            r"C:\Users\ann\Downloads\site",
            r"C:\Users\ann\Downloads\tool",
            r"C:\Users\ann\Downloads\.git",
            r"C:\Users\ann\Downloads\NODE_MODULES",
            r"C:\Users\ann\Downloads\AppData",
            r"C:\Users\ann\Downloads\WinOS",
            r"C:\Users\ann\Downloads\Windows", // a normal folder this deep
        ] {
            let full = policy.check(Path::new(child), &fs).is_ok();
            let fast = policy.check_subfolder(Path::new(child), &fs).is_ok();
            assert_eq!(full, fast, "{child}");
        }
    }

    #[test]
    fn real_system_folders_are_blocked_on_this_machine() {
        // Uses the real file system and environment, read-only.
        assert!(!is_path_allowed(Path::new(r"C:\Windows")));
        assert!(!is_path_allowed(Path::new(r"C:\")));
        if let Some(local) = std::env::var_os("LOCALAPPDATA") {
            assert!(!is_path_allowed(Path::new(&local)));
        }
        // This repo itself is a code project.
        assert!(!is_path_allowed(Path::new(env!("CARGO_MANIFEST_DIR"))));
    }
}
