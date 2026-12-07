// Mirrors src-tauri/src/core/duplicates.rs. If you change one, change the other.

/** Two or more files with the same content. */
export interface DuplicateGroup {
  /** Size of one copy, in bytes. */
  size: number;
  /** The copy that stays. */
  keep: string;
  /** The other copies: these can go to the Recycle Bin. */
  extras: string[];
}

export interface DuplicatePlan {
  root: string;
  /** Biggest space saving first. */
  groups: DuplicateGroup[];
}
