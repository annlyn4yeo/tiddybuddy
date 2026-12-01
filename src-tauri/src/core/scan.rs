//! Read-only folder scanning. Never modifies anything on disk, and never
//! opens a file: everything comes from the folder listing Windows returns.

use std::cmp::Reverse;
use std::collections::{BinaryHeap, HashMap};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::{Duration, Instant, UNIX_EPOCH};

use serde::Serialize;
use walkdir::WalkDir;

use crate::core::categories::category_of;

/// How many of the biggest files to report.
const LARGEST_COUNT: usize = 10;
/// How often to report progress while scanning.
const PROGRESS_EVERY: Duration = Duration::from_millis(200);

/// What the UI gets back from a scan. `rename_all` turns `file_count` into
/// `fileCount` so it matches the TypeScript type in `src/types/scan.ts`.
#[derive(Debug, Clone, Default, Serialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct FolderSummary {
    pub path: String,
    pub file_count: u64,
    pub folder_count: u64,
    pub total_bytes: u64,
    /// Per file type, biggest total size first.
    pub categories: Vec<CategoryTotal>,
    /// Biggest files first, at most `LARGEST_COUNT`.
    pub largest_files: Vec<FileInfo>,
    /// "Date modified" range, in milliseconds since 1970 (what JS `new Date()` takes).
    pub oldest_modified_ms: Option<u64>,
    pub newest_modified_ms: Option<u64>,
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
pub struct CategoryTotal {
    pub category: &'static str,
    pub file_count: u64,
    pub total_bytes: u64,
}

#[derive(Debug, Clone, Serialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct FileInfo {
    pub path: String,
    pub bytes: u64,
}

#[derive(Debug, Clone, Serialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct SkippedFolder {
    pub path: String,
    pub reason: String,
}

/// Walk `root` recursively and summarize what's in it.
///
/// - `check_folder` is asked about every subfolder before we go into it;
///   return `Err(reason)` to skip it. Passing it in (instead of calling the
///   safety module directly) keeps this function easy to test.
/// - `cancel`: set it to `true` from another thread to stop early. The scan
///   then returns an `Interrupted` error.
/// - `on_progress` gets the number of files scanned so far, a few times a second.
///
/// Symlinks and junctions are *not* followed, so a link can't lead the scan
/// outside `root`.
pub fn summarize_folder<F, E>(
    root: &Path,
    check_folder: F,
    cancel: &AtomicBool,
    mut on_progress: impl FnMut(u64),
) -> std::io::Result<FolderSummary>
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
    let mut by_category: HashMap<&'static str, (u64, u64)> = HashMap::new();
    // A min-heap of the biggest files seen so far: the smallest of them sits
    // on top, so it's cheap to check whether a new file beats it.
    let mut largest: BinaryHeap<Reverse<(u64, PathBuf)>> = BinaryHeap::new();
    let mut last_progress = Instant::now();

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
        if cancel.load(Ordering::Relaxed) {
            return Err(std::io::Error::new(std::io::ErrorKind::Interrupted, "scan cancelled"));
        }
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
            // On Windows `entry.metadata()` reuses what the folder listing
            // already returned, so this costs no extra disk access.
            let Ok(meta) = entry.metadata() else {
                summary.unreadable_count += 1;
                continue;
            };
            let bytes = meta.len();
            summary.file_count += 1;
            summary.total_bytes += bytes;

            let totals = by_category.entry(category_of(entry.path())).or_default();
            totals.0 += 1;
            totals.1 += bytes;

            if largest.len() < LARGEST_COUNT {
                largest.push(Reverse((bytes, entry.path().to_path_buf())));
            } else if largest.peek().is_some_and(|Reverse((smallest, _))| bytes > *smallest) {
                largest.pop();
                largest.push(Reverse((bytes, entry.path().to_path_buf())));
            }

            if let Some(ms) = meta.modified().ok().and_then(|t| t.duration_since(UNIX_EPOCH).ok()) {
                let ms = ms.as_millis() as u64;
                summary.oldest_modified_ms = Some(summary.oldest_modified_ms.map_or(ms, |o| o.min(ms)));
                summary.newest_modified_ms = Some(summary.newest_modified_ms.map_or(ms, |n| n.max(ms)));
            }

            if crate::core::win::is_cloud_placeholder(&meta) {
                summary.cloud_only_count += 1;
            }

            if last_progress.elapsed() >= PROGRESS_EVERY {
                on_progress(summary.file_count);
                last_progress = Instant::now();
            }
        }
        // Symlinks/junctions themselves are ignored.
    }

    summary.categories = by_category
        .into_iter()
        .map(|(category, (file_count, total_bytes))| CategoryTotal { category, file_count, total_bytes })
        .collect();
    summary.categories.sort_by(|a, b| b.total_bytes.cmp(&a.total_bytes).then(a.category.cmp(b.category)));

    // `into_sorted_vec` sorts ascending by `Reverse`, i.e. biggest file first.
    summary.largest_files = largest
        .into_sorted_vec()
        .into_iter()
        .map(|Reverse((bytes, path))| FileInfo { path: path.display().to_string(), bytes })
        .collect();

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

    /// Scan with no cancel and no progress reporting.
    fn scan(root: &Path) -> FolderSummary {
        summarize_folder(root, allow_all, &AtomicBool::new(false), |_| {}).unwrap()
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

        let s = scan(root);
        assert_eq!(s.file_count, 3);
        assert_eq!(s.folder_count, 3); // sub, sub/deeper, empty
        assert_eq!(s.total_bytes, 1013);
        assert!(s.skipped_folders.is_empty());
        assert_eq!(s.unreadable_count, 0);
    }

    #[test]
    fn groups_by_type_and_finds_largest_and_dates() {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path();
        // 12 files of increasing size, so the 10 largest are known.
        for i in 1..=12u64 {
            let name = if i % 2 == 0 { format!("img{i}.jpg") } else { format!("doc{i}.pdf") };
            fs::write(root.join(name), vec![0u8; (i * 100) as usize]).unwrap();
        }
        let s = scan(root);

        assert_eq!(
            s.categories,
            [
                CategoryTotal { category: "Images", file_count: 6, total_bytes: 4200 },
                CategoryTotal { category: "Documents", file_count: 6, total_bytes: 3600 },
            ]
        );
        assert_eq!(s.largest_files.len(), 10);
        assert!(s.largest_files[0].path.ends_with("img12.jpg"));
        assert_eq!(s.largest_files[0].bytes, 1200);
        assert_eq!(s.largest_files[9].bytes, 300, "the two smallest files are left out");
        assert!(s.oldest_modified_ms.unwrap() <= s.newest_modified_ms.unwrap());
    }

    #[test]
    fn empty_folder_has_no_dates() {
        let dir = tempfile::tempdir().unwrap();
        let s = scan(dir.path());
        assert_eq!(s.file_count, 0);
        assert!(s.categories.is_empty() && s.largest_files.is_empty());
        assert_eq!(s.oldest_modified_ms, None);
    }

    #[test]
    fn skips_folders_the_check_rejects() {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path();
        fs::write(root.join("keep.txt"), b"x").unwrap();
        fs::create_dir_all(root.join("project/.git")).unwrap();
        fs::write(root.join("project/main.rs"), b"fn main() {}").unwrap();

        let check = |p: &Path| if p.join(".git").exists() { Err("code project") } else { Ok(()) };
        let s = summarize_folder(root, check, &AtomicBool::new(false), |_| {}).unwrap();

        assert_eq!(s.file_count, 1, "files inside the skipped project aren't counted");
        assert_eq!(s.skipped_folders.len(), 1);
        assert!(s.skipped_folders[0].path.ends_with("project"));
        assert_eq!(s.skipped_folders[0].reason, "code project");
    }

    #[test]
    fn stops_when_cancelled() {
        let dir = tempfile::tempdir().unwrap();
        fs::write(dir.path().join("a.txt"), b"x").unwrap();
        let cancelled = AtomicBool::new(true);
        let err = summarize_folder(dir.path(), allow_all, &cancelled, |_| {}).unwrap_err();
        assert_eq!(err.kind(), std::io::ErrorKind::Interrupted);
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

        let s = scan(dir.path());
        assert_eq!(s.file_count, 1);
        assert_eq!(s.total_bytes, 3);
        assert_eq!(s.unreadable_count, 0);
    }

    #[test]
    fn errors_on_missing_folder() {
        let dir = tempfile::tempdir().unwrap();
        let missing = dir.path().join("nope");
        assert!(summarize_folder(&missing, allow_all, &AtomicBool::new(false), |_| {}).is_err());
    }
}
