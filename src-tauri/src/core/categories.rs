//! Which group ("category") a file belongs to, based on its extension.
//! The names double as folder names when organizing by type (phase 2).

use std::path::Path;

/// Every category that becomes a folder when tidying (all but "Other").
/// Keep in sync with the `match` below.
pub const FOLDER_NAMES: &[&str] = &[
    "Images", "Videos", "Audio", "Documents", "Spreadsheets", "Presentations", "Archives", "Installers", "Code",
];

/// Category for a file name, e.g. `holiday.JPG` -> "Images".
/// Only the last extension counts, so `backup.tar.gz` is an archive.
pub fn category_of(path: &Path) -> &'static str {
    let Some(ext) = path.extension().and_then(|e| e.to_str()) else {
        return "Other"; // no extension, or a dotfile like `.gitignore`
    };
    match ext.to_ascii_lowercase().as_str() {
        "jpg" | "jpeg" | "png" | "gif" | "bmp" | "tif" | "tiff" | "webp" | "heic" | "heif"
        | "svg" | "ico" | "raw" | "cr2" | "cr3" | "nef" | "arw" | "dng" | "psd" => "Images",
        "mp4" | "mov" | "avi" | "mkv" | "wmv" | "flv" | "webm" | "m4v" | "3gp" | "mts" => "Videos",
        "mp3" | "wav" | "flac" | "aac" | "ogg" | "m4a" | "wma" | "opus" | "aiff" | "mid" | "midi" => {
            "Audio"
        }
        "pdf" | "doc" | "docx" | "txt" | "rtf" | "odt" | "md" | "epub" | "pages" => "Documents",
        "xls" | "xlsx" | "xlsm" | "csv" | "ods" | "numbers" => "Spreadsheets",
        "ppt" | "pptx" | "odp" | "key" => "Presentations",
        "zip" | "rar" | "7z" | "tar" | "gz" | "tgz" | "bz2" | "xz" | "iso" => "Archives",
        "exe" | "msi" | "msix" | "appx" | "appxbundle" => "Installers",
        "py" | "js" | "ts" | "tsx" | "jsx" | "java" | "c" | "cpp" | "h" | "cs" | "go" | "rs" | "rb"
        | "php" | "html" | "css" | "json" | "xml" | "yml" | "yaml" | "sh" | "bat" | "ps1" | "sql"
        | "ipynb" => "Code",
        _ => "Other",
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn cat(name: &str) -> &'static str {
        category_of(Path::new(name))
    }

    #[test]
    fn common_types() {
        assert_eq!(cat("beach.jpg"), "Images");
        assert_eq!(cat("trailer.mp4"), "Videos");
        assert_eq!(cat("song.mp3"), "Audio");
        assert_eq!(cat("invoice.pdf"), "Documents");
        assert_eq!(cat("budget.xlsx"), "Spreadsheets");
        assert_eq!(cat("deck.pptx"), "Presentations");
        assert_eq!(cat("photos.zip"), "Archives");
        assert_eq!(cat("ChromeSetup.exe"), "Installers");
        assert_eq!(cat("script.py"), "Code");
    }

    #[test]
    fn tricky_names() {
        assert_eq!(cat("DSC_0001.JPG"), "Images", "extension case doesn't matter");
        assert_eq!(cat("archive.tar.gz"), "Archives", "last extension wins");
        assert_eq!(cat("no_extension"), "Other");
        assert_eq!(cat(".hidden-dotfile"), "Other");
        assert_eq!(cat("video.mp4.crdownload"), "Other", "unfinished download isn't a video yet");
        assert_eq!(cat("日本旅行 写真.jpg"), "Images");
        assert_eq!(cat("trailing.dot."), "Other");
    }
}
