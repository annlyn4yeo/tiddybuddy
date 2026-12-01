//! One error type for all Tauri commands.
//!
//! Tauri sends a command's `Err` value to JavaScript, where `invoke()` rejects
//! with it. We serialize it as `{ kind, message }` so the UI can both show a
//! friendly message and branch on `kind` (see `src/lib/commands.ts`).

use serde::{Serialize, Serializer, ser::SerializeStruct};

use crate::safety::BlockReason;

#[derive(Debug, thiserror::Error)]
pub enum AppError {
    #[error("{0}")]
    Blocked(#[from] BlockReason),
    #[error("{0}")]
    Io(#[from] std::io::Error),
    #[error("Database error: {0}")]
    Db(#[from] rusqlite::Error),
    #[error("Stopped")]
    Cancelled,
    #[error("{0}")]
    Other(String),
}

impl AppError {
    fn kind(&self) -> &'static str {
        match self {
            AppError::Blocked(_) => "blocked",
            AppError::Cancelled => "cancelled",
            AppError::Io(_) => "io",
            AppError::Db(_) => "db",
            AppError::Other(_) => "other",
        }
    }
}

impl Serialize for AppError {
    fn serialize<S: Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        let mut s = serializer.serialize_struct("AppError", 2)?;
        s.serialize_field("kind", self.kind())?;
        s.serialize_field("message", &self.to_string())?;
        s.end()
    }
}

/// Shorthand for command return types.
pub type AppResult<T> = Result<T, AppError>;
