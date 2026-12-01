// Typed wrappers around Tauri commands. Components import from here and never
// call `invoke` directly, so command names and payloads live in one place.
//
// Command names must match the Rust function names registered in
// src-tauri/src/lib.rs (`generate_handler!`). Argument keys are camelCase here;
// Tauri maps them to the snake_case Rust parameter names.

import { Channel, invoke } from "@tauri-apps/api/core";
import { open } from "@tauri-apps/plugin-dialog";
import type { AppError, AppInfo } from "../types/app";
import type { FolderSummary } from "../types/scan";

/** Opens the native Windows folder picker. Resolves to `null` if cancelled. */
export async function pickFolder(): Promise<string | null> {
  const selected = await open({ directory: true, multiple: false, title: "Choose a folder to scan" });
  return typeof selected === "string" ? selected : null;
}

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
