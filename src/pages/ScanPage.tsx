import { useState } from "react";
import { FolderSummaryCard } from "../components/FolderSummaryCard";
import { pickFolder, scanFolder, toAppError } from "../lib/commands";
import type { AppError } from "../types/app";
import type { FolderSummary } from "../types/scan";

type ScanState =
  | { status: "idle" }
  | { status: "scanning"; path: string }
  | { status: "done"; summary: FolderSummary }
  | { status: "error"; error: AppError };

export function ScanPage() {
  const [state, setState] = useState<ScanState>({ status: "idle" });

  async function handleChooseFolder() {
    const path = await pickFolder();
    if (!path) return; // user cancelled the picker

    setState({ status: "scanning", path });
    try {
      const summary = await scanFolder(path);
      setState({ status: "done", summary });
    } catch (err) {
      setState({ status: "error", error: toAppError(err) });
    }
  }

  const scanning = state.status === "scanning";

  return (
    <div className="space-y-6">
      <div>
        <h1 className="text-2xl font-semibold">Scan a folder</h1>
        <p className="mt-1 text-sm text-zinc-500 dark:text-zinc-400">
          Read-only: tiddybuddy just counts what's there. Nothing is moved.
        </p>
      </div>

      <button
        type="button"
        onClick={handleChooseFolder}
        disabled={scanning}
        className="rounded-lg bg-indigo-600 px-4 py-2 text-sm font-medium text-white shadow-sm hover:bg-indigo-500 focus-visible:outline-2 focus-visible:outline-offset-2 focus-visible:outline-indigo-600 disabled:cursor-wait disabled:opacity-60"
      >
        {scanning ? "Scanning…" : "Choose folder"}
      </button>

      {state.status === "scanning" && (
        <p className="truncate text-sm text-zinc-500" aria-live="polite">
          Scanning {state.path}…
        </p>
      )}
      {state.status === "done" && <FolderSummaryCard summary={state.summary} />}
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
