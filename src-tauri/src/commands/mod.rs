//! Tauri commands: the only functions the frontend can call.
//!
//! Keep these thin. They validate input (always via `safety`), hand off to
//! `core` / `db`, and convert errors into `AppError`. Every command here must
//! also be listed in `generate_handler!` in `lib.rs` and get a typed wrapper
//! in `src/lib/commands.ts`.

pub mod app;
pub mod scan;
