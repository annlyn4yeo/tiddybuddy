//! Core logic: scanning (and later: planning and moving files).
//!
//! Rules for this module: no Tauri types, no UI concerns. Everything here
//! should be callable from a plain `#[test]`.

pub mod categories;
pub mod duplicates;
pub mod junk;
pub mod organize;
pub mod photo_date;
pub mod scan;
pub mod win;
