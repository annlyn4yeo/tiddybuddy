//! Junk finder: leftovers nobody needs. Half-finished downloads, temporary
//! files and empty folders. It only looks (folder listings and file dates, no
//! file is opened); the ticked items go to the Recycle Bin in `commands::junk`.
//!
//! Where it looks: the chosen folder and its subfolders, except programs, saved
//! web pages and code projects (an "empty" folder inside a program may be one it
//! needs; see `organize::is_hands_off`). Installers are not junk: Tidy files them.

use std::collections::HashSet;
use std::fs::{self, Metadata};
use std::io;
use std::path::{Path, PathBuf};
use std::time::{Duration, SystemTime};

use serde::Serialize;

use crate::core::organize::is_hands_off;
use crate::core::win;

pub const DOWNLOAD: &str = "half-finished download";
pub const TEMPORARY: &str = "temporary file";
pub const EMPTY_FOLDER: &str = "empty folder";

/// A download or temp file changed more recently than this may still be in use.
const QUIET_FOR: Duration = Duration::from_secs(24 * 60 * 60);

#[derive(Debug, Clone, Serialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct JunkPlan {
    pub root: String,
    /// Sorted by path.
    pub items: Vec<JunkItem>,
}

#[derive(Debug, Clone, Serialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct JunkItem {
    pub path: String,
    /// One of `DOWNLOAD`, `TEMPORARY`, `EMPTY_FOLDER`.
    pub kind: &'static str,
    /// Bytes; 0 for a folder.
    pub size: u64,
}

pub fn find_junk(root: &Path, folder_allowed: impl Fn(&Path) -> bool, now: SystemTime) -> io::Result<JunkPlan> {
    let mut items = Vec::new();
    walk(root, true, &folder_allowed, now, &mut items)?;
    items.sort_by(|a, b| a.path.cmp(&b.path));
    Ok(JunkPlan { root: root.display().to_string(), items })
}

/// Adds the junk inside `dir` to `out`. Returns true when `dir` holds nothing
/// but empty folders: then the caller lists `dir` itself, not each folder inside it.
/// The chosen folder (`top`) is never listed, even when empty.
fn walk(dir: &Path, top: bool, folder_allowed: &impl Fn(&Path) -> bool, now: SystemTime, out: &mut Vec<JunkItem>) -> io::Result<bool> {
    let entries = fs::read_dir(dir)?.collect::<io::Result<Vec<_>>>()?;
    // Only needed at the top, to spot saved web pages (`page.html` next to `page_files`).
    let file_names: HashSet<String> = match top {
        true => entries.iter().filter(|e| e.file_type().is_ok_and(|t| !t.is_dir())).map(|e| e.file_name().to_string_lossy().to_lowercase()).collect(),
        false => HashSet::new(),
    };

    let mut empty_folders = Vec::new();
    let mut only_empty_folders = true;
    for entry in entries {
        let path = entry.path();
        // Names that aren't exact Unicode can't travel to the UI and back: leave them, and their folder, be.
        let (Ok(meta), Some(name)) = (entry.metadata(), path.file_name().and_then(|n| n.to_str())) else {
            only_empty_folders = false;
            continue;
        };
        // Hidden or system items (desktop.ini, say) belong to Windows: never junk, and their folder isn't empty.
        // Links aren't followed: on Windows a folder link is neither a file nor a folder here.
        if win::is_hidden_or_system(&meta) || !(meta.is_dir() || meta.is_file()) {
            only_empty_folders = false;
        } else if meta.is_dir() {
            let look_inside = folder_allowed(&path) && !(top && is_hands_off(&path, name, &file_names, folder_allowed));
            // A subfolder that can't be read isn't called empty.
            if look_inside && walk(&path, false, folder_allowed, now, out).unwrap_or(false) {
                empty_folders.push(path);
            } else {
                only_empty_folders = false;
            }
        } else {
            only_empty_folders = false;
            if let Some(kind) = junk_kind(name, &meta, now) {
                out.push(JunkItem { path: path.display().to_string(), kind, size: meta.len() });
            }
        }
    }
    if top || !only_empty_folders {
        out.extend(empty_folders.into_iter().map(|p: PathBuf| JunkItem { path: p.display().to_string(), kind: EMPTY_FOLDER, size: 0 }));
    }
    Ok(only_empty_folders)
}

fn junk_kind(name: &str, meta: &Metadata, now: SystemTime) -> Option<&'static str> {
    let ext = Path::new(name).extension()?.to_str()?.to_lowercase();
    let kind = match ext.as_str() {
        "crdownload" | "part" | "partial" => DOWNLOAD, // Chrome/Edge, Firefox, old Internet Explorer
        "tmp" => TEMPORARY,
        _ => return None,
    };
    // A download in progress looks exactly like an abandoned one, except for its date.
    let quiet = meta.modified().ok().and_then(|m| now.duration_since(m).ok()).is_some_and(|age| age >= QUIET_FOR);
    (quiet && !win::is_cloud_placeholder(meta)).then_some(kind)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::time::UNIX_EPOCH;

    #[test]
    fn finds_old_leftovers_and_empty_folders() {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path();
        let now = UNIX_EPOCH + Duration::from_secs(1_700_000_000);
        let file = |rel: &str, hours_old: u64| {
            let p = root.join(rel);
            fs::create_dir_all(p.parent().unwrap()).unwrap();
            fs::write(&p, "x").unwrap();
            fs::File::options().write(true).open(&p).unwrap().set_modified(now - Duration::from_secs(hours_old * 3600)).unwrap();
        };
        file("old.TMP", 30);
        file("new.tmp", 2); // may still be in use
        file("film.mp4.crdownload", 48);
        file("film2.mp4.part", 1); // still downloading
        file("notes.txt", 500);
        file(r"Keep\file.txt", 500);
        file(r"Keep\deep\old.tmp", 500);
        fs::create_dir_all(root.join(r"Keep\Inner")).unwrap();
        fs::create_dir_all(root.join("Empty")).unwrap();
        fs::create_dir_all(root.join(r"Nest\a\b")).unwrap(); // listed once, as Nest
        file(r"Tool\helper.dll", 500); // a program: nothing inside is touched
        file(r"Tool\cache.tmp", 500);
        fs::create_dir_all(root.join(r"Tool\plugins")).unwrap();
        fs::create_dir_all(root.join(r"Blocked\empty")).unwrap();

        let plan = find_junk(root, |p| !p.ends_with("Blocked"), now).unwrap();
        let found: Vec<(String, &str)> =
            plan.items.iter().map(|i| (i.path.strip_prefix(&plan.root).unwrap()[1..].to_string(), i.kind)).collect();
        let expected = [
            ("Empty", EMPTY_FOLDER),
            (r"Keep\Inner", EMPTY_FOLDER),
            (r"Keep\deep\old.tmp", TEMPORARY),
            ("Nest", EMPTY_FOLDER),
            ("film.mp4.crdownload", DOWNLOAD),
            ("old.TMP", TEMPORARY),
        ];
        assert_eq!(found, expected.map(|(p, k)| (p.to_string(), k)));

        // The chosen folder itself is never junk.
        let empty = tempfile::tempdir().unwrap();
        assert!(find_junk(empty.path(), |_| true, now).unwrap().items.is_empty());
    }
}
