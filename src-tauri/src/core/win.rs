//! Small Windows-specific helpers that read file attributes.

use std::fs::Metadata;

/// Windows sets these attribute bits on OneDrive (and other cloud-sync)
/// "online-only" placeholder files. Opening or reading such a file makes
/// Windows download it, so later phases must skip them.
/// Values from the Win32 docs ("File Attribute Constants").
#[cfg(windows)]
const FILE_ATTRIBUTE_OFFLINE: u32 = 0x0000_1000;
#[cfg(windows)]
const FILE_ATTRIBUTE_RECALL_ON_OPEN: u32 = 0x0004_0000;
#[cfg(windows)]
const FILE_ATTRIBUTE_RECALL_ON_DATA_ACCESS: u32 = 0x0040_0000;

/// True if the file's content lives only in the cloud. Uses metadata only,
/// which doesn't trigger a download.
#[cfg(windows)]
pub fn is_cloud_placeholder(meta: &Metadata) -> bool {
    use std::os::windows::fs::MetadataExt;
    let cloud_bits =
        FILE_ATTRIBUTE_OFFLINE | FILE_ATTRIBUTE_RECALL_ON_OPEN | FILE_ATTRIBUTE_RECALL_ON_DATA_ACCESS;
    meta.file_attributes() & cloud_bits != 0
}

#[cfg(not(windows))]
pub fn is_cloud_placeholder(_meta: &Metadata) -> bool {
    false
}

#[cfg(windows)]
const FILE_ATTRIBUTE_HIDDEN: u32 = 0x0000_0002;
#[cfg(windows)]
const FILE_ATTRIBUTE_SYSTEM: u32 = 0x0000_0004;

/// True for files Windows hides from the user, like `desktop.ini`. Moving
/// those can break folder settings, so organizing leaves them alone.
#[cfg(windows)]
pub fn is_hidden_or_system(meta: &Metadata) -> bool {
    use std::os::windows::fs::MetadataExt;
    meta.file_attributes() & (FILE_ATTRIBUTE_HIDDEN | FILE_ATTRIBUTE_SYSTEM) != 0
}

#[cfg(not(windows))]
pub fn is_hidden_or_system(_meta: &Metadata) -> bool {
    false
}

/// Move (rename) a file on the same drive, refusing to overwrite.
///
/// Why not `std::fs::rename`: on Windows it silently REPLACES an existing
/// destination file. `MoveFileExW` with no flags instead fails if `to` exists,
/// and never falls back to copy-then-delete across drives.
/// A file open in another program (without "allow delete" sharing) fails with
/// error 32, "in use"; that's our in-use check, done at the exact moment of the move.
#[cfg(windows)]
pub fn move_no_replace(from: &std::path::Path, to: &std::path::Path) -> std::io::Result<()> {
    use windows_sys::Win32::Storage::FileSystem::MoveFileExW;
    let (from, to) = (verbatim_wide(from), verbatim_wide(to));
    // SAFETY: both are valid, NUL-terminated UTF-16 buffers that outlive the call.
    let ok = unsafe { MoveFileExW(from.as_ptr(), to.as_ptr(), 0) };
    if ok == 0 { Err(std::io::Error::last_os_error()) } else { Ok(()) }
}

#[cfg(not(windows))]
pub fn move_no_replace(_from: &std::path::Path, _to: &std::path::Path) -> std::io::Result<()> {
    Err(std::io::Error::new(std::io::ErrorKind::Unsupported, "Windows only"))
}

/// True when `path` is on one of this PC's own internal drives. Network drives
/// and USB sticks may have no Recycle Bin, and Windows would then delete a file
/// for good instead of recycling it. Rule 1 says never, so we don't try there.
#[cfg(windows)]
pub fn has_recycle_bin(path: &std::path::Path) -> bool {
    use std::path::{Component, Prefix};
    use windows_sys::Win32::Storage::FileSystem::GetDriveTypeW;
    const DRIVE_FIXED: u32 = 3; // GetDriveTypeW's "fixed disk" answer
    let Some(Component::Prefix(prefix)) = path.components().next() else { return false };
    let letter = match prefix.kind() {
        Prefix::Disk(letter) | Prefix::VerbatimDisk(letter) => letter as char,
        _ => return false, // \\server\share: a network folder
    };
    let root: Vec<u16> = format!("{letter}:\\").encode_utf16().chain([0]).collect();
    // SAFETY: a valid, NUL-terminated UTF-16 string that outlives the call.
    unsafe { GetDriveTypeW(root.as_ptr()) == DRIVE_FIXED }
}

#[cfg(not(windows))]
pub fn has_recycle_bin(_path: &std::path::Path) -> bool {
    false
}

/// The path as NUL-terminated UTF-16 with the `\\?\` prefix, which lifts the
/// 260-character limit for Win32 calls (std does the same internally).
/// Expects a full, clean path (no `..`, backslashes), which is what we pass.
#[cfg(windows)]
fn verbatim_wide(path: &std::path::Path) -> Vec<u16> {
    use std::os::windows::ffi::OsStrExt;
    let raw: Vec<u16> = path.as_os_str().encode_wide().collect();
    let starts = |prefix: &str| raw.starts_with(&prefix.encode_utf16().collect::<Vec<_>>());
    let mut out: Vec<u16> = Vec::with_capacity(raw.len() + 8);
    if starts(r"\\?\") {
        out.extend(&raw);
    } else if starts(r"\\") {
        // network share: \\server\share -> \\?\UNC\server\share
        out.extend(r"\\?\UNC".encode_utf16());
        out.extend(&raw[1..]);
    } else {
        out.extend(r"\\?\".encode_utf16());
        out.extend(&raw);
    }
    out.push(0);
    out
}

#[cfg(all(test, windows))]
mod tests {
    use super::*;
    use std::fs;

    #[test]
    fn recycle_bin_only_on_internal_drives() {
        assert!(has_recycle_bin(tempfile::tempdir().unwrap().path()), "the temp folder is on C:");
        assert!(!has_recycle_bin(std::path::Path::new(r"\\server\share\a.txt")));
        assert!(!has_recycle_bin(std::path::Path::new(r"relative\a.txt")));
    }

    #[test]
    fn move_never_overwrites() {
        let dir = tempfile::tempdir().unwrap();
        let (a, b) = (dir.path().join("a.txt"), dir.path().join("b.txt"));
        fs::write(&a, "A").unwrap();
        fs::write(&b, "B").unwrap();
        assert!(move_no_replace(&a, &b).is_err());
        assert_eq!(fs::read_to_string(&a).unwrap(), "A");
        assert_eq!(fs::read_to_string(&b).unwrap(), "B");
    }

    #[test]
    fn moves_files_with_very_long_paths() {
        let dir = tempfile::tempdir().unwrap();
        let deep = dir.path().join("x".repeat(120)).join("y".repeat(120));
        fs::create_dir_all(deep.join("Images")).unwrap();
        let from = deep.join("photo.jpg");
        let to = deep.join("Images").join("photo.jpg");
        assert!(to.as_os_str().len() > 260);
        fs::write(&from, "pic").unwrap();
        move_no_replace(&from, &to).unwrap();
        assert_eq!(fs::read_to_string(&to).unwrap(), "pic");
        assert!(!from.exists());
    }
}
