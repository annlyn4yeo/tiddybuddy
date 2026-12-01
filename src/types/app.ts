// Mirrors `AppInfo` in src-tauri/src/commands/app.rs.
export interface AppInfo {
  version: string;
  dbPath: string;
  operationCount: number;
}

// Mirrors the JSON shape of `AppError` in src-tauri/src/error.rs.
export type AppErrorKind = "blocked" | "cancelled" | "io" | "db" | "other";

export interface AppError {
  kind: AppErrorKind;
  message: string;
}
