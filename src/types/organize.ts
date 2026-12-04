// Mirrors src-tauri/src/core/organize.rs and src-tauri/src/commands/organize.rs.
// If you change one, change the other.

export interface PlannedMove {
  source: string;
  dest: string;
  /** "Images", "Documents", ... (also the folder name) */
  category: string;
}

export interface SkippedFile {
  path: string;
  reason: string;
}

export interface OrganizePlan {
  root: string;
  moves: PlannedMove[];
  /** Files left where they are, with the reason. */
  skipped: SkippedFile[];
}

export interface FailedMove {
  path: string;
  reason: string;
}

export interface RunResult {
  runId: string;
  moved: number;
  failed: FailedMove[];
}

export interface UndoResult {
  restored: number;
  failed: FailedMove[];
}
