//! Core logic: scanning (and later: planning and moving files).
//!
//! Rules for this module: no Tauri types, no UI concerns. Everything here
//! should be callable from a plain `#[test]`.

pub mod categories;
pub mod organize;
pub mod scan;
pub mod win;
