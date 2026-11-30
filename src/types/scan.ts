// Mirrors `FolderSummary` in src-tauri/src/core/scan.rs.
// If you change one, change the other.

export interface SkippedFolder {
  path: string;
  reason: string;
}

export interface FolderSummary {
  path: string;
  fileCount: number;
  folderCount: number;
  totalBytes: number;
  /** OneDrive online-only files (never downloaded by a scan). */
  cloudOnlyCount: number;
  skippedFolders: SkippedFolder[];
  unreadableCount: number;
}
