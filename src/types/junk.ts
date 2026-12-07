// Mirrors src-tauri/src/core/junk.rs. If you change one, change the other.

export type JunkKind = "half-finished download" | "temporary file" | "empty folder";

export interface JunkItem {
  path: string;
  kind: JunkKind;
  /** Bytes; 0 for a folder. */
  size: number;
}

export interface JunkPlan {
  root: string;
  /** Sorted by path. */
  items: JunkItem[];
}
