import type { RunSummary } from "./organize";

// Mirrors `AppInfo` in src-tauri/src/commands/app.rs.
export interface AppInfo {
  version: string;
  dbPath: string;
  operationCount: number;
  /** Runs the app was in the middle of when it last stopped (crash, power cut). */
  interrupted: RunSummary[];
}

// Mirrors the JSON shape of `AppError` in src-tauri/src/error.rs.
export type AppErrorKind = "blocked" | "cancelled" | "io" | "db" | "other";

export interface AppError {
  kind: AppErrorKind;
  message: string;
}
