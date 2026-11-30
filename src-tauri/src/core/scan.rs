//! Read-only folder scanning. Never modifies anything on disk.

use std::path::{Path, PathBuf};

use serde::Serialize;
use walkdir::WalkDir;

/// What the UI gets back from a scan. `rename_all` turns `file_count` into
/// `fileCount` so it matches the TypeScript type in `src/types/scan.ts`.
#[derive(Debug, Clone, Default, Serialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct FolderSummary {
    pub path: String,
    pub file_count: u64,
    pub folder_count: u64,
    pub total_bytes: u64,
    /// OneDrive "online-only" files. Counted from metadata only; their content
    /// is never read, so no download is triggered.
    pub cloud_only_count: u64,
    /// Subfolders we deliberately didn't enter (code projects, AppData, ...).
    pub skipped_folders: Vec<SkippedFolder>,
    /// Entries we couldn't read (permission denied, vanished mid-scan, ...).
    pub unreadable_count: u64,
}

#[derive(Debug, Clone, Serialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct SkippedFolder {
    pub path: String,
    pub reason: String,
}

/// Walk `root` recursively and add up files and sizes.
///
/// `check_folder` is asked about every subfolder before we go into it; return
/// `Err(reason)` to skip it. Passing it in (instead of calling the safety
/// module directly) keeps this function easy to test.
///
/// Symlinks and junctions are *not* followed, so a link can't lead the scan
/// outside `root`.
pub fn summarize_folder<F, E>(root: &Path, check_folder: F) -> std::io::Result<FolderSummary>
where
    F: Fn(&Path) -> Result<(), E>,
    E: ToString,
{
    // Fail early with a clear error if the root itself is missing or a file.
    if !std::fs::metadata(root)?.is_dir() {
        return Err(std::io::Error::new(std::io::ErrorKind::NotADirectory, "not a folder"));
    }

    let mut summary = FolderSummary { path: root.display().to_string(), ..Default::default() };
    let mut skipped: Vec<(PathBuf, String)> = Vec::new();

    let walker = WalkDir::new(root)
        .follow_links(false)
        .into_iter()
        // `filter_entry` runs before descending, so a rejected folder's
        // contents are never even listed.
        .filter_entry(|entry| {
            if entry.depth() == 0 || !entry.file_type().is_dir() {
                return true;
            }
            match check_folder(entry.path()) {
                Ok(()) => true,
                Err(reason) => {
                    skipped.push((entry.path().to_path_buf(), reason.to_string()));
                    false
                }
            }
        });

    for entry in walker {
        let entry = match entry {
            Ok(entry) => entry,
            Err(_) => {
                summary.unreadable_count += 1;
                continue;
            }
        };
        if entry.depth() == 0 {
            continue; // the root folder itself
        }

        let file_type = entry.file_type();
        if file_type.is_dir() {
            summary.folder_count += 1;
        } else if file_type.is_file() {
            // `entry.metadata()` reuses what Windows returned while listing
            // the folder, so this doesn't open the file.
            match entry.metadata() {
                Ok(meta) => {
                    summary.file_count += 1;
                    summary.total_bytes += meta.len();
                    if crate::core::win::is_cloud_placeholder(&meta) {
                        summary.cloud_only_count += 1;
                    }
                }
                Err(_) => summary.unreadable_count += 1,
            }
        }
        // Symlinks/junctions themselves are ignored.
    }

    summary.skipped_folders = skipped
        .into_iter()
        .map(|(path, reason)| SkippedFolder { path: path.display().to_string(), reason })
        .collect();
    Ok(summary)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs;

    fn allow_all(_: &Path) -> Result<(), String> {
        Ok(())
    }

    #[test]
    fn counts_files_folders_and_bytes_recursively() {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path();
        fs::write(root.join("a.txt"), b"hello").unwrap(); // 5 bytes
        fs::create_dir_all(root.join("sub/deeper")).unwrap();
        fs::write(root.join("sub/b.bin"), vec![0u8; 1000]).unwrap();
        fs::write(root.join("sub/deeper/c d é.txt"), b"12345678").unwrap(); // 8 bytes
        fs::create_dir(root.join("empty")).unwrap();

        let s = summarize_folder(root, allow_all).unwrap();
        assert_eq!(s.file_count, 3);
        assert_eq!(s.folder_count, 3); // sub, sub/deeper, empty
        assert_eq!(s.total_bytes, 1013);
        assert!(s.skipped_folders.is_empty());
        assert_eq!(s.unreadable_count, 0);
    }

    #[test]
    fn skips_folders_the_check_rejects() {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path();
        fs::write(root.join("keep.txt"), b"x").unwrap();
        fs::create_dir_all(root.join("project/.git")).unwrap();
        fs::write(root.join("project/main.rs"), b"fn main() {}").unwrap();

        let s = summarize_folder(root, |p: &Path| {
            if p.join(".git").exists() { Err("code project") } else { Ok(()) }
        })
        .unwrap();

        assert_eq!(s.file_count, 1, "files inside the skipped project aren't counted");
        assert_eq!(s.skipped_folders.len(), 1);
        assert!(s.skipped_folders[0].path.ends_with("project"));
        assert_eq!(s.skipped_folders[0].reason, "code project");
    }

    #[test]
    fn handles_paths_longer_than_260_chars() {
        let dir = tempfile::tempdir().unwrap();
        // 6 levels x 50 chars = well over the old MAX_PATH limit.
        let mut deep = dir.path().to_path_buf();
        for i in 0..6 {
            deep.push(format!("{i}-{}", "x".repeat(48)));
        }
        fs::create_dir_all(&deep).unwrap();
        fs::write(deep.join("deep file.txt"), b"abc").unwrap();
        assert!(deep.join("deep file.txt").as_os_str().len() > 260);

        let s = summarize_folder(dir.path(), allow_all).unwrap();
        assert_eq!(s.file_count, 1);
        assert_eq!(s.total_bytes, 3);
        assert_eq!(s.unreadable_count, 0);
    }

    #[test]
    fn errors_on_missing_folder() {
        let dir = tempfile::tempdir().unwrap();
        assert!(summarize_folder(&dir.path().join("nope"), allow_all).is_err());
    }
}
