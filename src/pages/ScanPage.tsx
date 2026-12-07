import { useState } from "react";
import { DuplicatesPanel } from "../components/DuplicatesPanel";
import { JunkPanel } from "../components/JunkPanel";
import { FolderSummaryCard } from "../components/FolderSummaryCard";
import { OrganizePanel, type TidyRun, UndoRun } from "../components/OrganizePanel";
import { cancelScan, desktopDir, downloadDir, pickFolder, scanFolder, toAppError } from "../lib/commands";
import type { AppError } from "../types/app";
import type { FolderSummary } from "../types/scan";

type ScanState =
  | { status: "idle" }
  | { status: "scanning"; path: string; filesScanned: number }
  | { status: "done"; summary: FolderSummary }
  | { status: "error"; error: AppError };

export function ScanPage() {
  const [state, setState] = useState<ScanState>({ status: "idle" });
  // Kept here, outside the scan results, so a new scan doesn't lose the Undo button.
  const [lastRun, setLastRun] = useState<TidyRun | null>(null);

  /** `getPath` resolves to the folder to scan, or null if the user cancelled. */
  async function scan(getPath: () => Promise<string | null>) {
    let path: string | null;
    try {
      path = await getPath();
    } catch (err) {
      setState({ status: "error", error: toAppError(err) });
      return;
    }
    if (!path) return; // user cancelled the picker

    setState({ status: "scanning", path, filesScanned: 0 });
    try {
      const summary = await scanFolder(path, (filesScanned) =>
        setState((s) => (s.status === "scanning" ? { ...s, filesScanned } : s)),
      );
      setState({ status: "done", summary });
    } catch (err) {
      const error = toAppError(err);
      setState(error.kind === "cancelled" ? { status: "idle" } : { status: "error", error });
    }
  }

  const scanning = state.status === "scanning";

  return (
    <div className="space-y-6">
      <div>
        <h1 className="text-2xl font-semibold">Scan a folder</h1>
        <p className="mt-1 text-sm text-zinc-500 dark:text-zinc-400">
          Scanning only counts what's there. Nothing moves unless you preview a plan and press Organize.
        </p>
      </div>

      {/* Start where the mess usually is: Downloads and Desktop, or any folder. */}
      <div className="flex flex-wrap gap-2">
        {(
          [
            ["Downloads", downloadDir],
            ["Desktop", desktopDir],
            ["Choose folder…", pickFolder],
          ] as const
        ).map(([label, getPath]) => (
          <button
            key={label}
            type="button"
            onClick={() => scan(getPath)}
            disabled={scanning}
            className="rounded-lg bg-indigo-600 px-4 py-2 text-sm font-medium text-white shadow-sm hover:bg-indigo-500 focus-visible:outline-2 focus-visible:outline-offset-2 focus-visible:outline-indigo-600 disabled:cursor-wait disabled:opacity-60"
          >
            {label}
          </button>
        ))}
      </div>

      {lastRun && <UndoRun key={lastRun.runId} run={lastRun} />}

      {state.status === "scanning" && (
        <div className="flex items-center gap-3 text-sm text-zinc-500">
          <p className="min-w-0 flex-1 truncate" aria-live="polite">
            Scanning {state.path}… {state.filesScanned.toLocaleString()} files so far
          </p>
          <button type="button" onClick={cancelScan} className="rounded-lg border border-zinc-300 px-3 py-1 dark:border-zinc-700">
            Stop
          </button>
        </div>
      )}
      {state.status === "done" && (
        <>
          <FolderSummaryCard summary={state.summary} />
          <OrganizePanel key={state.summary.path} folder={state.summary.path} onTidied={setLastRun} />
          <DuplicatesPanel key={`dupes ${state.summary.path}`} folder={state.summary.path} onDone={setLastRun} />
          <JunkPanel key={`junk ${state.summary.path}`} folder={state.summary.path} onDone={setLastRun} />
        </>
      )}
      {state.status === "error" && <ErrorBox error={state.error} />}
    </div>
  );
}

function ErrorBox({ error }: { error: AppError }) {
  const title = error.kind === "blocked" ? "This folder is protected" : "Couldn't scan this folder";
  return (
    <div
      role="alert"
      className="rounded-xl border border-amber-300 bg-amber-50 p-4 text-sm text-amber-900 dark:border-amber-800 dark:bg-amber-950 dark:text-amber-200"
    >
      <p className="font-medium">{title}</p>
      <p className="mt-1">{error.message}</p>
    </div>
  );
}
