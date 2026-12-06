//! When was a picture taken? Loose pictures are filed by month:
//! `Images\2023\04 April\beach.jpg`.

use std::fs::File;
use std::io::BufReader;
use std::path::{Path, PathBuf};
use std::time::SystemTime;

use chrono::{DateTime, Datelike, Local};

const MONTHS: [&str; 12] = [
    "January", "February", "March", "April", "May", "June",
    "July", "August", "September", "October", "November", "December",
];

/// `2023\04 April` for a picture taken in April 2023: the camera's "date taken"
/// (EXIF) for JPEG and HEIC photos, otherwise the file's Date modified.
/// `None` when neither is known: the picture then goes straight into `Images`.
pub fn month_folder(path: &Path, modified: Option<SystemTime>) -> Option<PathBuf> {
    let (year, month) = exif_month(path).or_else(|| {
        // Local time, so a photo saved on 31 March at 11 pm isn't filed under April.
        modified.map(|m| DateTime::<Local>::from(m)).map(|d| (d.year(), d.month()))
    })?;
    Some(Path::new(&year.to_string()).join(format!("{month:02} {}", MONTHS[month as usize - 1])))
}

/// The camera's "date taken". Only for formats where it sits at the start of the
/// file: the EXIF library reads TIFF and RAW camera files in full (often 50 MB each).
/// This opens the file, so the caller must already have ruled out OneDrive
/// online-only files. Reading doesn't block other programs; a locked file just
/// fails here, and the file's date is used instead.
fn exif_month(path: &Path) -> Option<(i32, u32)> {
    let ext = path.extension()?.to_str()?.to_ascii_lowercase();
    if !matches!(ext.as_str(), "jpg" | "jpeg" | "heic" | "heif") {
        return None;
    }
    let mut reader = BufReader::new(File::open(path).ok()?);
    let exif = exif::Reader::new().read_from_container(&mut reader).ok()?;
    let field = exif.get_field(exif::Tag::DateTimeOriginal, exif::In::PRIMARY)?;
    let exif::Value::Ascii(ref text) = field.value else { return None };
    let taken = exif::DateTime::from_ascii(text.first()?).ok()?;
    // Cameras with an unset clock write "0000:00:00"; fall back to the file date then.
    let sensible = (1900..=2100).contains(&taken.year) && (1..=12).contains(&taken.month);
    sensible.then_some((taken.year.into(), taken.month.into()))
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::time::{Duration, UNIX_EPOCH};

    #[test]
    fn falls_back_to_date_modified() {
        let dir = tempfile::tempdir().unwrap();
        let not_a_photo = dir.path().join("broken.jpg");
        std::fs::write(&not_a_photo, "not really a jpeg").unwrap();
        let mid_april_2023 = UNIX_EPOCH + Duration::from_secs(1_681_300_000); // 12 April, any time zone
        assert_eq!(month_folder(&not_a_photo, Some(mid_april_2023)), Some(PathBuf::from(r"2023\04 April")));
        assert_eq!(month_folder(&not_a_photo, None), None);
    }
}
