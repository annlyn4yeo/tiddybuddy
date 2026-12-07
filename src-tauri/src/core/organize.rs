//! "Tidy up": work out where everything directly inside a folder would go.
//! - Loose files go into a folder for their type (`Images\`, `Documents\`, ...);
//!   loose pictures one level deeper, by month taken (`Images\2023\04 April\`).
//! - Each subfolder is treated as ONE item: if it's mostly one type, the whole
//!   folder moves into that type folder (`Bali trip` -> `Images\Bali trip`).
//!   Its contents are never taken apart. Anything unclear is left alone, with a reason.
//!
//! Planning lists folders and reads metadata; the only files it opens are loose
//! JPEG/HEIC photos, to read their "date taken" (see `photo_date`). It never
//! changes anything on disk; the moves happen in `commands::organize`.

use std::collections::{HashMap, HashSet};
use std::io;
use std::path::{Path, PathBuf};

use serde::Serialize;
use walkdir::WalkDir;

use crate::core::categories::{FOLDER_NAMES, category_of};
use crate::core::{photo_date, win};

/// A subfolder counts as "mostly one type" at this share of its files (80%).
const MOSTLY_PERCENT: u64 = 80;

#[derive(Debug, Clone, Serialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct OrganizePlan {
    pub root: String,
    pub moves: Vec<PlannedMove>,
    /// Files and folders left where they are, with a human-readable reason.
    pub skipped: Vec<SkippedItem>,
}

#[derive(Debug, Clone, Serialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct PlannedMove {
    pub source: String,
    pub dest: String,
    pub category: &'static str,
    /// True when a whole subfolder moves (with everything in it).
    pub is_folder: bool,
}

#[derive(Debug, Clone, Serialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct SkippedItem {
    pub path: String,
    pub reason: &'static str,
}

/// What to do with one subfolder.
enum Verdict {
    /// Move the whole folder into this type folder.
    Move(&'static str),
    /// Leave it, and tell the user why.
    LeaveAlone(&'static str),
    /// Leave it without mentioning it (one of the type folders themselves).
    Ignore,
}

/// Plan the tidy-up of everything directly inside `root`.
/// `folder_allowed` is the safety check for folders (code projects, AppData, ...);
/// it's asked about every folder inside a subfolder before that subfolder may move.
/// Nothing is ever planned onto an existing name: a clash gets " (2)", " (3)", ...
pub fn plan_by_type(root: &Path, folder_allowed: impl Fn(&Path) -> bool) -> io::Result<OrganizePlan> {
    let mut entries = std::fs::read_dir(root)?.collect::<io::Result<Vec<_>>>()?;
    entries.sort_by_key(|e| e.file_name());

    // Lowercase names of the files and folders here, to spot saved web pages:
    // "page.html" with its "page_files" folder must stay together.
    let mut file_names = HashSet::new();
    let mut folder_names = HashSet::new();
    for entry in &entries {
        let name = entry.file_name().to_string_lossy().to_lowercase();
        let file_type = entry.file_type()?;
        if file_type.is_dir() {
            folder_names.insert(name);
        } else if file_type.is_file() {
            file_names.insert(name);
        }
    }

    let mut moves = Vec::new();
    let mut skipped = Vec::new();
    let mut whole_folders = Vec::new(); // (source, name, type): named after the loop
    let mut year_folders = HashSet::new(); // `Images\2023`, ... that loose photos will need
    for entry in entries {
        // Links (to files or folders) are neither: not following them is the safe choice.
        let file_type = entry.file_type()?;
        if !file_type.is_file() && !file_type.is_dir() {
            continue;
        }
        let source = entry.path();
        let mut skip = |reason| skipped.push(SkippedItem { path: source.display().to_string(), reason });

        // Paths travel to the UI and back as text, so they must be exact Unicode.
        let Some(name) = entry.file_name().to_str().map(str::to_owned) else {
            skip("name has characters tiddybuddy can't handle safely");
            continue;
        };
        let meta = entry.metadata()?; // from the folder listing, nothing is opened

        let verdict = if win::is_hidden_or_system(&meta) {
            Verdict::LeaveAlone("hidden or system item")
        } else if file_type.is_dir() {
            classify_folder(&source, &name, &file_names, &folder_allowed)
        } else if win::is_cloud_placeholder(&meta) {
            Verdict::LeaveAlone("online-only in OneDrive (moving it could download it)")
        } else if name.starts_with("~$") {
            Verdict::LeaveAlone("Office temporary file")
        } else if is_saved_web_page(&name, &folder_names) {
            Verdict::LeaveAlone(WEB_PAGE)
        } else {
            match category_of(&source) {
                "Other" => Verdict::LeaveAlone("unknown type"),
                category => Verdict::Move(category),
            }
        };

        match verdict {
            Verdict::Move(category) if file_type.is_dir() => whole_folders.push((source, name, category)),
            Verdict::Move(category) => {
                let mut folder = root.join(category);
                if category == "Images"
                    && let Some(month) = photo_date::month_folder(&source, meta.modified().ok())
                {
                    folder.push(month);
                    year_folders.extend(folder.parent().map(Path::to_path_buf));
                }
                let dest = free_name(&folder, &name, false, &year_folders);
                moves.push(PlannedMove {
                    source: source.display().to_string(),
                    dest: dest.display().to_string(),
                    category,
                    is_folder: false,
                });
            }
            Verdict::LeaveAlone(reason) => skip(reason),
            Verdict::Ignore => {}
        }
    }

    // Whole folders are named last, so one called "2023" becomes `Images\2023 (2)`
    // instead of taking the year folder the loose photos go into. Listed first.
    let folder_moves = whole_folders.into_iter().map(|(source, name, category)| PlannedMove {
        dest: free_name(&root.join(category), &name, true, &year_folders).display().to_string(),
        source: source.display().to_string(),
        category,
        is_folder: true,
    });
    let moves = folder_moves.chain(moves).collect();
    Ok(OrganizePlan { root: root.display().to_string(), moves, skipped })
}

/// `page.html` / `page.htm` whose `page_files` folder sits next to it.
pub(crate) fn is_saved_web_page(file_name: &str, folder_names: &HashSet<String>) -> bool {
    let lower = file_name.to_lowercase();
    let stem = lower.strip_suffix(".html").or_else(|| lower.strip_suffix(".htm"));
    stem.is_some_and(|stem| folder_names.contains(&format!("{stem}_files")))
}

/// Decide what happens to one subfolder, by counting what's inside it
/// (from folder listings only; no file is opened).
fn classify_folder(
    folder: &Path,
    name: &str,
    file_names: &HashSet<String>,
    folder_allowed: &impl Fn(&Path) -> bool,
) -> Verdict {
    let lower = name.to_lowercase();
    if FOLDER_NAMES.iter().any(|type_folder| type_folder.eq_ignore_ascii_case(name)) {
        return Verdict::Ignore;
    }
    if lower.ends_with(".app") {
        return Verdict::LeaveAlone(PROGRAM);
    }
    if let Some(stem) = lower.strip_suffix("_files")
        && (file_names.contains(&format!("{stem}.html")) || file_names.contains(&format!("{stem}.htm")))
    {
        return Verdict::LeaveAlone(WEB_PAGE);
    }
    inspect_contents(folder, folder_allowed)
}

const PROGRAM: &str = "looks like a program";
const WEB_PAGE: &str = "part of a saved web page";
const PROTECTED: &str = "protected folder (code project, AppData, ...)";
const CONTAINS_PROTECTED: &str = "contains a code project or protected folder";
const UNREADABLE: &str = "couldn't read everything inside";

/// For the duplicate finder: a direct subfolder whose files must not be touched
/// one by one (removing a "duplicate" from a program or a saved web page breaks it),
/// or one it can't fully read. Our own type folders (`Images`, ...) are looked into.
pub(crate) fn is_hands_off(
    folder: &Path,
    name: &str,
    file_names: &HashSet<String>,
    folder_allowed: &impl Fn(&Path) -> bool,
) -> bool {
    let verdict = match classify_folder(folder, name, file_names, folder_allowed) {
        Verdict::Ignore => inspect_contents(folder, folder_allowed),
        verdict => verdict,
    };
    matches!(verdict, Verdict::LeaveAlone(reason) if [PROGRAM, WEB_PAGE, PROTECTED, CONTAINS_PROTECTED, UNREADABLE].contains(&reason))
}

/// The part of `classify_folder` that looks inside: counts the types of all files.
fn inspect_contents(folder: &Path, folder_allowed: &impl Fn(&Path) -> bool) -> Verdict {
    if !folder_allowed(folder) {
        return Verdict::LeaveAlone(PROTECTED);
    }

    let mut per_type: HashMap<&'static str, u64> = HashMap::new();
    let mut total = 0;
    let mut has_exe = false;
    let mut has_non_installer = false;
    for entry in WalkDir::new(folder).min_depth(1).follow_links(false) {
        // Can't see everything inside = can't promise it's safe to move.
        let Ok(entry) = entry else { return Verdict::LeaveAlone(UNREADABLE) };
        if entry.file_type().is_dir() {
            if !folder_allowed(entry.path()) {
                return Verdict::LeaveAlone(CONTAINS_PROTECTED);
            }
            continue;
        }
        if !entry.file_type().is_file() {
            continue; // a link inside: it moves along untouched
        }
        let Ok(meta) = entry.metadata() else { return Verdict::LeaveAlone(UNREADABLE) };
        if win::is_hidden_or_system(&meta) {
            continue; // desktop.ini, Thumbs.db: they don't say what the folder is for
        }
        let ext = entry.path().extension().and_then(|e| e.to_str()).unwrap_or("").to_ascii_lowercase();
        if ext == "dll" {
            return Verdict::LeaveAlone(PROGRAM);
        }
        let category = category_of(entry.path());
        has_exe |= ext == "exe";
        has_non_installer |= category != "Installers";
        *per_type.entry(category).or_default() += 1;
        total += 1;
    }

    // A folder of setup files is just "Installers"; an .exe with other files
    // beside it is probably a program that shortcuts point into.
    if has_exe && has_non_installer {
        return Verdict::LeaveAlone(PROGRAM);
    }
    let Some((&category, &count)) = per_type.iter().max_by_key(|(_, count)| **count) else {
        return Verdict::LeaveAlone("empty");
    };
    if category == "Other" {
        Verdict::LeaveAlone("mostly unknown file types")
    } else if count * 100 < total * MOSTLY_PERCENT {
        Verdict::LeaveAlone("mixed contents (open it to tidy it on its own)")
    } else {
        Verdict::Move(category)
    }
}

/// `folder\name`, or a numbered name if that one is taken (on disk, or `reserved`
/// for a folder this plan will create): `beach (2).jpg` / `Bali trip (2)`.
fn free_name(folder: &Path, name: &str, is_folder: bool, reserved: &HashSet<PathBuf>) -> PathBuf {
    let taken = |p: &Path| reserved.contains(p) || p.try_exists().unwrap_or(true); // can't tell = taken
    let first = folder.join(name);
    if !taken(&first) {
        return first;
    }
    let path = Path::new(name);
    let (stem, ext) = match (is_folder, path.file_stem().and_then(|s| s.to_str()), path.extension().and_then(|e| e.to_str())) {
        (false, Some(stem), Some(ext)) => (stem, format!(".{ext}")),
        _ => (name, String::new()), // folders: "v1.2" isn't a file extension
    };
    (2..)
        .map(|n| folder.join(format!("{stem} ({n}){ext}")))
        .find(|p| !taken(p))
        .expect("some numbered name is free")
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs;

    fn plan(root: &Path) -> OrganizePlan {
        plan_by_type(root, |_| true).unwrap()
    }

    fn hide(path: &Path) {
        std::process::Command::new("attrib").args(["+h", "+s"]).arg(path).status().unwrap();
    }

    /// A picture (without EXIF) whose Date modified is 12 April 2023.
    fn april_2023_picture(path: &Path, text: &str) {
        use std::time::{Duration, UNIX_EPOCH};
        fs::create_dir_all(path.parent().unwrap()).unwrap();
        fs::write(path, text).unwrap();
        let file = fs::File::options().write(true).open(path).unwrap();
        file.set_modified(UNIX_EPOCH + Duration::from_secs(1_681_300_000)).unwrap();
    }

    #[test]
    fn plans_loose_files_by_type() {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path();
        for name in ["report.pdf", "song.mp3", "unknown.xyz", "~$draft.docx"] {
            fs::write(root.join(name), "x").unwrap();
        }
        april_2023_picture(&root.join("beach.jpg"), "x");
        let hidden = root.join("secret.txt");
        fs::write(&hidden, "x").unwrap();
        hide(&hidden);

        let plan = plan(root);
        let moved: Vec<_> = plan.moves.iter().map(|m| (m.category, m.dest.as_str())).collect();
        let img = root.join(r"Images\2023\04 April\beach.jpg").display().to_string();
        let doc = root.join(r"Documents\report.pdf").display().to_string();
        let aud = root.join(r"Audio\song.mp3").display().to_string();
        assert_eq!(moved, [("Images", img.as_str()), ("Documents", doc.as_str()), ("Audio", aud.as_str())]);

        let mut reasons: Vec<_> = plan.skipped.iter().map(|s| s.reason).collect();
        reasons.sort();
        assert_eq!(reasons, ["Office temporary file", "hidden or system item", "unknown type"]);
        assert!(!root.join("Images").exists(), "planning must not create anything");
    }

    #[test]
    fn never_plans_onto_an_existing_name() {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path();
        fs::create_dir_all(root.join(r"Images\Bali trip")).unwrap();
        april_2023_picture(&root.join(r"Images\2023\04 April\beach.jpg"), "old");
        april_2023_picture(&root.join(r"Images\2023\04 April\beach (2).jpg"), "old");
        april_2023_picture(&root.join("beach.jpg"), "new");
        fs::create_dir(root.join("Bali trip")).unwrap();
        fs::write(root.join(r"Bali trip\a.jpg"), "x").unwrap();

        let plan = plan(root);
        let dests: Vec<_> = plan.moves.iter().map(|m| m.dest.clone()).collect();
        let expected = [r"Images\Bali trip (2)", r"Images\2023\04 April\beach (3).jpg"];
        assert_eq!(dests, expected.map(|rel| root.join(rel).display().to_string()));
    }

    #[test]
    fn album_named_like_a_year_folder_keeps_its_own_name() {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path();
        april_2023_picture(&root.join("snow.jpg"), "x"); // needs Images\2023, not there yet
        fs::create_dir(root.join("2023")).unwrap();
        fs::write(root.join(r"2023\b.jpg"), "x").unwrap();

        let plan = plan(root);
        let dests: Vec<_> = plan.moves.iter().map(|m| m.dest.clone()).collect();
        let expected = [r"Images\2023 (2)", r"Images\2023\04 April\snow.jpg"];
        assert_eq!(dests, expected.map(|rel| root.join(rel).display().to_string()));
    }

    /// Every kind of subfolder from the design table in PLAN.md (phase 3).
    #[test]
    fn decides_each_subfolder_as_a_whole() {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path();
        let write = |rel: &str| {
            let p = root.join(rel);
            fs::create_dir_all(p.parent().unwrap()).unwrap();
            fs::write(&p, "x").unwrap();
            p
        };
        // 4 photos + 1 video = 80% photos; the hidden desktop.ini doesn't count.
        for f in ["a.jpg", "b.jpg", "c.png", r"day 2\d.jpg", "clip.mp4"] {
            write(&format!(r"Bali trip\{f}"));
        }
        hide(&write(r"Bali trip\desktop.ini"));
        write(r"Old installers\setup.exe");
        write(r"Old installers\other.msi");
        write(r"Game\game.exe");
        write(r"Game\data.pak");
        write(r"Tool\helper.dll");
        write("Saved page.html");
        write(r"Saved page_files\style.css");
        write(r"Mixed\a.pdf");
        write(r"Mixed\b.jpg");
        write(r"Unknown\a.xyz");
        write(r"Images\already.jpg");
        write(r"Projects\site\index.html");
        fs::create_dir(root.join("Empty")).unwrap();
        fs::create_dir(root.join("Mac thing.app")).unwrap();

        // Pretend `site` is a code project, as the real safety check would say.
        let plan = plan_by_type(root, |p| !p.ends_with("site")).unwrap();
        let name = |p: &str| Path::new(p).file_name().unwrap().to_string_lossy().into_owned();
        let moves: Vec<_> = plan.moves.iter().map(|m| (name(&m.source), m.category, m.is_folder)).collect();
        assert_eq!(
            moves,
            [("Bali trip".to_string(), "Images", true), ("Old installers".to_string(), "Installers", true)]
        );
        let mut left: Vec<_> = plan.skipped.iter().map(|s| (name(&s.path), s.reason)).collect();
        left.sort();
        assert_eq!(
            left,
            [
                ("Empty".to_string(), "empty"),
                ("Game".to_string(), "looks like a program"),
                ("Mac thing.app".to_string(), "looks like a program"),
                ("Mixed".to_string(), "mixed contents (open it to tidy it on its own)"),
                ("Projects".to_string(), "contains a code project or protected folder"),
                ("Saved page.html".to_string(), "part of a saved web page"),
                ("Saved page_files".to_string(), "part of a saved web page"),
                ("Tool".to_string(), "looks like a program"),
                ("Unknown".to_string(), "mostly unknown file types"),
            ]
        );
    }
}
