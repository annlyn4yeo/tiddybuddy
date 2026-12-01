// Mirrors `FolderSummary` in src-tauri/src/core/scan.rs.
// If you change one, change the other.

export interface SkippedFolder {
  path: string;
  reason: string;
}

export interface CategoryTotal {
  /** "Images", "Documents", ... (see src-tauri/src/core/categories.rs) */
  category: string;
  fileCount: number;
  totalBytes: number;
}

export interface FileInfo {
  path: string;
  bytes: number;
}

export interface FolderSummary {
  path: string;
  fileCount: number;
  folderCount: number;
  totalBytes: number;
  /** Biggest total size first. */
  categories: CategoryTotal[];
  /** Biggest first, at most 10. */
  largestFiles: FileInfo[];
  /** "Date modified" range in ms since 1970; null for a folder with no files. */
  oldestModifiedMs: number | null;
  newestModifiedMs: number | null;
  /** OneDrive online-only files (never downloaded by a scan). */
  cloudOnlyCount: number;
  skippedFolders: SkippedFolder[];
  unreadableCount: number;
}
