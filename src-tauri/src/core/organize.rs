//! Organize by type: work out where each file in a folder would go.
//! Planning only lists the folder and reads metadata. It never opens a file
//! and never changes anything on disk; the move happens in `commands::organize`.

use std::io;
use std::path::{Path, PathBuf};

use serde::Serialize;

use crate::core::categories::category_of;
use crate::core::win;

#[derive(Debug, Clone, Serialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct OrganizePlan {
    pub root: String,
    pub moves: Vec<PlannedMove>,
    /// Files left where they are, with a human-readable reason.
    pub skipped: Vec<SkippedFile>,
}

#[derive(Debug, Clone, Serialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct PlannedMove {
    pub source: String,
    pub dest: String,
    pub category: &'static str,
}

#[derive(Debug, Clone, Serialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct SkippedFile {
    pub path: String,
    pub reason: &'static str,
}

/// Plan moving each file directly inside `root` into `root\<Type>\`.
/// Files already in subfolders are left alone, and nothing is ever planned
/// onto an existing file: a clash gets a " (2)", " (3)", ... suffix instead.
pub fn plan_by_type(root: &Path) -> io::Result<OrganizePlan> {
    let mut entries = std::fs::read_dir(root)?.collect::<io::Result<Vec<_>>>()?;
    entries.sort_by_key(|e| e.file_name());

    let mut moves = Vec::new();
    let mut skipped = Vec::new();
    for entry in entries {
        // Not following links: a shortcut-like link to a folder is not a file.
        if !entry.file_type()?.is_file() {
            continue;
        }
        let source = entry.path();
        let mut skip = |reason| skipped.push(SkippedFile { path: source.display().to_string(), reason });

        // Paths travel to the UI and back as text, so they must be exact Unicode.
        let Some(name) = entry.file_name().to_str().map(str::to_owned) else {
            skip("name has characters tiddybuddy can't handle safely");
            continue;
        };
        let meta = entry.metadata()?; // from the folder listing, no file is opened
        let category = category_of(&source);
        let reason = if win::is_cloud_placeholder(&meta) {
            Some("online-only in OneDrive (moving it could download it)")
        } else if win::is_hidden_or_system(&meta) {
            Some("hidden or system file")
        } else if name.starts_with("~$") {
            Some("Office temporary file")
        } else if category == "Other" {
            Some("unknown type, left where it is")
        } else {
            None
        };
        if let Some(reason) = reason {
            skip(reason);
            continue;
        }

        let dest = free_name(&root.join(category), &name);
        moves.push(PlannedMove { source: source.display().to_string(), dest: dest.display().to_string(), category });
    }
    Ok(OrganizePlan { root: root.display().to_string(), moves, skipped })
}

/// `folder\name`, or `folder\stem (2).ext`, `(3)`, ... if that name is taken.
fn free_name(folder: &Path, name: &str) -> PathBuf {
    let taken = |p: &Path| p.try_exists().unwrap_or(true); // can't tell = treat as taken
    let first = folder.join(name);
    if !taken(&first) {
        return first;
    }
    let path = Path::new(name);
    let stem = path.file_stem().and_then(|s| s.to_str()).unwrap_or(name);
    let ext = path.extension().and_then(|e| e.to_str()).map(|e| format!(".{e}")).unwrap_or_default();
    (2..)
        .map(|n| folder.join(format!("{stem} ({n}){ext}")))
        .find(|p| !taken(p))
        .expect("some numbered name is free")
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs;

    #[test]
    fn plans_top_level_files_by_type() {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path();
        for name in ["beach.jpg", "report.pdf", "song.mp3", "unknown.xyz", "~$draft.docx"] {
            fs::write(root.join(name), "x").unwrap();
        }
        fs::create_dir(root.join("Sub")).unwrap();
        fs::write(root.join("Sub").join("nested.jpg"), "x").unwrap();
        let hidden = root.join("secret.txt");
        fs::write(&hidden, "x").unwrap();
        std::process::Command::new("attrib").arg("+h").arg(&hidden).status().unwrap();

        let plan = plan_by_type(root).unwrap();
        let moved: Vec<_> = plan.moves.iter().map(|m| (m.category, m.dest.as_str())).collect();
        let img = root.join(r"Images\beach.jpg").display().to_string();
        let doc = root.join(r"Documents\report.pdf").display().to_string();
        let aud = root.join(r"Audio\song.mp3").display().to_string();
        assert_eq!(moved, [("Images", img.as_str()), ("Documents", doc.as_str()), ("Audio", aud.as_str())]);

        let mut reasons: Vec<_> = plan.skipped.iter().map(|s| s.reason).collect();
        reasons.sort();
        assert_eq!(reasons, ["Office temporary file", "hidden or system file", "unknown type, left where it is"]);
        assert!(!root.join("Images").exists(), "planning must not create anything");
    }

    #[test]
    fn never_plans_onto_an_existing_file() {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path();
        fs::create_dir(root.join("Images")).unwrap();
        fs::write(root.join(r"Images\beach.jpg"), "old").unwrap();
        fs::write(root.join(r"Images\beach (2).jpg"), "old").unwrap();
        fs::write(root.join("beach.jpg"), "new").unwrap();

        let plan = plan_by_type(root).unwrap();
        assert_eq!(plan.moves[0].dest, root.join(r"Images\beach (3).jpg").display().to_string());
    }
}
