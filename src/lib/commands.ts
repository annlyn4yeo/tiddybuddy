// Typed wrappers around Tauri commands. Components import from here and never
// call `invoke` directly, so command names and payloads live in one place.
//
// Command names must match the Rust function names registered in
// src-tauri/src/lib.rs (`generate_handler!`). Argument keys are camelCase here;
// Tauri maps them to the snake_case Rust parameter names.

import { Channel, invoke } from "@tauri-apps/api/core";
import { open } from "@tauri-apps/plugin-dialog";
import type { AppError, AppInfo } from "../types/app";
import type { DuplicatePlan } from "../types/duplicates";
import type { JunkPlan } from "../types/junk";
import type { OrganizePlan, RunResult, RunSummary, UndoResult } from "../types/organize";
import type { FolderSummary } from "../types/scan";

/** Opens the native Windows folder picker. Resolves to `null` if cancelled. */
export async function pickFolder(): Promise<string | null> {
  const selected = await open({ directory: true, multiple: false, title: "Choose a folder to scan" });
  return typeof selected === "string" ? selected : null;
}

/** The user's own Downloads and Desktop folders, for the quick-pick buttons. */
export { desktopDir, downloadDir } from "@tauri-apps/api/path";

/**
 * Read-only scan. `onProgress` gets the number of files scanned so far,
 * a few times a second. Rejects with kind "cancelled" after `cancelScan()`.
 */
export function scanFolder(path: string, onProgress: (filesScanned: number) => void): Promise<FolderSummary> {
  const channel = new Channel<number>();
  channel.onmessage = onProgress;
  return invoke<FolderSummary>("scan_folder", { path, onProgress: channel });
}

/** Stops the running scan. */
export function cancelScan(): Promise<void> {
  return invoke("cancel_scan");
}

/** Preview of "organize by type": where each file would go. Changes nothing. */
export function planOrganize(path: string): Promise<OrganizePlan> {
  return invoke<OrganizePlan>("plan_organize", { path });
}

/** Moves the approved files (their `source` paths from the plan). Logged, so it can be undone. */
export function organize(root: string, approved: string[]): Promise<RunResult> {
  return invoke<RunResult>("organize", { root, approved });
}

/** Puts every file of a run back where it was. */
export function undoRun(runId: string): Promise<UndoResult> {
  return invoke<UndoResult>("undo_run", { runId });
}

/** Preview of the duplicate finder: groups of identical files. Changes nothing. */
export function findDuplicates(path: string): Promise<DuplicatePlan> {
  return invoke<DuplicatePlan>("find_duplicates", { path });
}

/** Sends the approved extra copies to the Recycle Bin. Logged, so it can be undone. */
export function trashDuplicates(root: string, approved: string[]): Promise<RunResult> {
  return invoke<RunResult>("trash_duplicates", { root, approved });
}

/** Preview of the junk finder: old leftovers and empty folders. Changes nothing. */
export function findJunk(path: string): Promise<JunkPlan> {
  return invoke<JunkPlan>("find_junk", { path });
}

/** Sends the approved junk to the Recycle Bin. Logged, so it can be undone. */
export function trashJunk(root: string, approved: string[]): Promise<RunResult> {
  return invoke<RunResult>("trash_junk", { root, approved });
}

/** Every past tidy-up, newest first. */
export function listRuns(): Promise<RunSummary[]> {
  return invoke<RunSummary[]>("list_runs");
}

export function getAppInfo(): Promise<AppInfo> {
  return invoke<AppInfo>("app_info");
}

/** `invoke` rejects with whatever Rust returned; normalise it to `AppError`. */
export function toAppError(err: unknown): AppError {
  if (typeof err === "object" && err !== null && "kind" in err && "message" in err) {
    return err as AppError;
  }
  return { kind: "other", message: String(err) };
}
