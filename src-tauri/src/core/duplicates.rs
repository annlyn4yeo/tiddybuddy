//! Duplicate finder: files with exactly the same content, whatever their names.
//! It reads files to compare them, but never changes anything on disk; the
//! extra copies go to the Recycle Bin in `commands::duplicates`.
//!
//! Where it looks: loose files in the chosen folder, and files inside its
//! subfolders, except programs, saved web pages and code projects (taking a
//! "duplicate" out of those can break them; see `organize::is_hands_off`).

use std::collections::{HashMap, HashSet};
use std::fs::{File, Metadata};
use std::io::{self, Read};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::SystemTime;

use serde::Serialize;
use sha2::{Digest, Sha256};
use walkdir::WalkDir;

use crate::core::organize::{is_hands_off, is_saved_web_page};
use crate::core::win;

#[derive(Debug, Clone, Serialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct DuplicatePlan {
    pub root: String,
    /// Biggest space saving first.
    pub groups: Vec<DuplicateGroup>,
}

/// Two or more files with the same content.
#[derive(Debug, Clone, Serialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct DuplicateGroup {
    /// Size of one copy, in bytes.
    pub size: u64,
    /// The copy that stays.
    pub keep: String,
    /// The other copies: these can go to the Recycle Bin.
    pub extras: Vec<String>,
}

struct Candidate {
    path: PathBuf,
    size: u64,
    modified: Option<SystemTime>,
    /// Directly in the chosen folder, not in a subfolder.
    loose: bool,
}

/// `cancel`: set it to `true` from another thread to stop early, with an `Interrupted` error.
pub fn find_duplicates(
    root: &Path,
    folder_allowed: impl Fn(&Path) -> bool,
    cancel: &AtomicBool,
) -> io::Result<DuplicatePlan> {
    let candidates = collect(root, &folder_allowed, cancel)?;

    // Only files of the same size can be the same, so most files are never read.
    let mut by_size: HashMap<u64, Vec<Candidate>> = HashMap::new();
    for c in candidates {
        by_size.entry(c.size).or_default().push(c);
    }
    let mut by_content: HashMap<[u8; 32], Vec<Candidate>> = HashMap::new();
    for same_size in by_size.into_values().filter(|group| group.len() > 1) {
        for c in same_size {
            // Can't read it (in use without sharing, say): it just isn't compared.
            if let Ok(hash) = fingerprint(&c.path, cancel) {
                by_content.entry(hash).or_default().push(c);
            }
            stop_if(cancel)?;
        }
    }

    let mut groups: Vec<DuplicateGroup> = by_content
        .into_values()
        .filter(|copies| copies.len() > 1)
        .map(|mut copies| {
            // Which copy stays: one inside a subfolder beats a loose one (loose files
            // in Downloads/Desktop are the clutter), then the oldest, then the shortest path.
            copies.sort_by(|a, b| {
                (a.loose, a.modified, a.path.as_os_str().len(), &a.path)
                    .cmp(&(b.loose, b.modified, b.path.as_os_str().len(), &b.path))
            });
            let mut paths = copies.iter().map(|c| c.path.display().to_string());
            let keep = paths.next().expect("a group has 2+ copies");
            DuplicateGroup { size: copies[0].size, keep, extras: paths.collect() }
        })
        .collect();
    groups.sort_by(|a, b| {
        let saved = |g: &DuplicateGroup| g.size * g.extras.len() as u64;
        saved(b).cmp(&saved(a)).then_with(|| a.keep.cmp(&b.keep))
    });
    Ok(DuplicatePlan { root: root.display().to_string(), groups })
}

fn stop_if(cancel: &AtomicBool) -> io::Result<()> {
    if cancel.load(Ordering::Relaxed) { Err(io::ErrorKind::Interrupted.into()) } else { Ok(()) }
}

/// Every file that may be compared.
fn collect(root: &Path, folder_allowed: &impl Fn(&Path) -> bool, cancel: &AtomicBool) -> io::Result<Vec<Candidate>> {
    let entries = std::fs::read_dir(root)?.collect::<io::Result<Vec<_>>>()?;
    let (mut file_names, mut folder_names) = (HashSet::new(), HashSet::new());
    for entry in &entries {
        let name = entry.file_name().to_string_lossy().to_lowercase();
        if entry.file_type()?.is_dir() { folder_names.insert(name) } else { file_names.insert(name) };
    }

    let mut out = Vec::new();
    for entry in entries {
        let file_type = entry.file_type()?;
        let path = entry.path();
        // Links aren't followed; names that aren't exact Unicode can't travel to the UI and back.
        let Some(name) = entry.file_name().to_str().map(str::to_owned) else { continue };
        let Ok(meta) = entry.metadata() else { continue };
        if win::is_hidden_or_system(&meta) {
            continue;
        }
        if file_type.is_file() {
            if !is_saved_web_page(&name, &folder_names) {
                consider(path, &meta, true, &mut out);
            }
        } else if file_type.is_dir() && !is_hands_off(&path, &name, &file_names, folder_allowed) {
            let walk = WalkDir::new(&path).min_depth(1).follow_links(false).into_iter().filter_entry(|e| {
                // Skip hidden folders and protected ones (a code project inside our own `Documents`, say).
                !e.file_type().is_dir()
                    || (folder_allowed(e.path()) && e.metadata().is_ok_and(|m| !win::is_hidden_or_system(&m)))
            });
            for e in walk.flatten() {
                stop_if(cancel)?;
                if e.file_type().is_file()
                    && e.path().to_str().is_some()
                    && let Ok(meta) = e.metadata()
                {
                    consider(e.into_path(), &meta, false, &mut out);
                }
            }
        }
    }
    Ok(out)
}

fn consider(path: PathBuf, meta: &Metadata, loose: bool, out: &mut Vec<Candidate>) {
    let name = path.file_name().and_then(|n| n.to_str()).unwrap_or("");
    let skip = win::is_hidden_or_system(meta)
        || win::is_cloud_placeholder(meta) // never opened: reading it would download it
        || name.starts_with("~$") // Office lock file
        || meta.len() == 0; // every empty file is "the same"; the junk finder handles those
    if !skip {
        out.push(Candidate { path, size: meta.len(), modified: meta.modified().ok(), loose });
    }
}

/// SHA-256 of the whole file. Two files with the same one have the same content.
fn fingerprint(path: &Path, cancel: &AtomicBool) -> io::Result<[u8; 32]> {
    let mut file = File::open(path)?;
    let mut hasher = Sha256::new();
    let mut buf = vec![0; 64 * 1024];
    loop {
        stop_if(cancel)?; // here too: one big video can take a minute to read
        let n = file.read(&mut buf)?;
        if n == 0 {
            return Ok(hasher.finalize().into());
        }
        hasher.update(&buf[..n]);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs;
    use std::time::{Duration, UNIX_EPOCH};

    fn write(root: &Path, rel: &str, text: &str, days: u64) {
        let p = root.join(rel);
        fs::create_dir_all(p.parent().unwrap()).unwrap();
        fs::write(&p, text).unwrap();
        let when = UNIX_EPOCH + Duration::from_secs(1_600_000_000 + days * 86_400);
        fs::File::options().write(true).open(&p).unwrap().set_modified(when).unwrap();
    }

    #[test]
    fn finds_same_content_under_any_name() {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path();
        write(root, "beach.jpg", "photo", 1);
        write(root, "beach copy.jpg", "photo", 2);
        write(root, r"Holiday\IMG_1.jpg", "photo", 3); // in a subfolder: this one stays
        write(root, "report.pdf", "report v1", 1);
        write(root, "report (1).pdf", "report v1", 0); // older: stays
        write(root, "other.pdf", "report v2", 1); // same size, different content
        write(root, "empty1.txt", "", 1);
        write(root, "empty2.txt", "", 1);
        write(root, r"Tool\a.dat", "photo", 1); // inside a program: never touched
        write(root, r"Tool\helper.dll", "x", 1);

        let plan = find_duplicates(root, |_| true, &AtomicBool::new(false)).unwrap();
        let p = |rel: &str| root.join(rel).display().to_string();
        assert_eq!(
            plan.groups,
            [
                // 2 extra copies x 5 bytes saves more than 1 x 9, so it's listed first.
                DuplicateGroup { size: 5, keep: p(r"Holiday\IMG_1.jpg"), extras: vec![p("beach.jpg"), p("beach copy.jpg")] },
                DuplicateGroup { size: 9, keep: p("report (1).pdf"), extras: vec![p("report.pdf")] },
            ]
        );
        let stopped = find_duplicates(root, |_| true, &AtomicBool::new(true)).unwrap_err();
        assert_eq!(stopped.kind(), io::ErrorKind::Interrupted, "Stop ends the search, not just one file");
    }
}
