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
