import { useState } from "react";
import { organize, planOrganize, toAppError, undoRun } from "../lib/commands";
import { formatCount } from "../lib/format";
import type { FailedMove, OrganizePlan, RunResult, UndoResult } from "../types/organize";

type State =
  | { step: "idle" }
  | { step: "busy"; message: string }
  | { step: "preview"; plan: OrganizePlan; unticked: Set<string>; showDetails: boolean }
  | { step: "done"; result: RunResult }
  | { step: "error"; message: string };

/** A finished tidy-up that can still be undone. */
export interface TidyRun {
  runId: string;
  /** "tidy" (moved into folders), "duplicates" or "junk" (sent to the Recycle Bin). */
  kind: string;
  folder: string;
  moved: number;
}

export const box = "mt-5 space-y-3 border-t border-zinc-200 pt-4 text-sm dark:border-zinc-800";
export const button = "rounded-lg border border-zinc-300 px-3 py-1 disabled:opacity-50 dark:border-zinc-700";

// Plain on purpose: the visual design comes in the UI phase.
// `onTidied` hands the run to the page, which keeps its Undo button even after a new scan.
export function OrganizePanel({ folder, onTidied }: { folder: string; onTidied: (run: TidyRun) => void }) {
  const [state, setState] = useState<State>({ step: "idle" });

  async function run<T>(message: string, work: () => Promise<T>, next: (value: T) => State) {
    setState({ step: "busy", message });
    try {
      setState(next(await work()));
    } catch (err) {
      setState({ step: "error", message: toAppError(err).message });
    }
  }

  const preview = () =>
    run("Working out where everything goes…", () => planOrganize(folder), (plan) => ({
      step: "preview",
      plan,
      unticked: new Set(),
      showDetails: false,
    }));

  switch (state.step) {
    case "idle":
      return (
        <div className={box}>
          <button type="button" className={button} onClick={preview}>
            Tidy up this folder
          </button>
          <p className="text-zinc-500">You'll see a summary first. Nothing moves until you confirm.</p>
        </div>
      );

    case "busy":
      return (
        <p className={box} aria-live="polite">
          {state.message}
        </p>
      );

    case "error":
      return (
        <div className={box} role="alert">
          <p>Something went wrong: {state.message}</p>
          <button type="button" className={button} onClick={() => setState({ step: "idle" })}>
            Back
          </button>
        </div>
      );

    case "preview": {
      const { plan, unticked, showDetails } = state;
      const chosen = plan.moves.filter((m) => !unticked.has(m.source));
      const files = chosen.filter((m) => !m.isFolder);
      const folders = chosen.filter((m) => m.isFolder);
      const typeFolders = new Set(files.map((m) => m.category)).size;
      const toggle = (source: string) => {
        const next = new Set(unticked);
        if (!next.delete(source)) next.add(source);
        setState({ ...state, unticked: next });
      };
      const rel = (path: string) => path.slice(plan.root.length + 1);
      return (
        <div className={box}>
          <p className="font-medium">Here's the plan:</p>
          <ul className="list-disc space-y-1 pl-5">
            {files.length > 0 && (
              <li>
                Move {formatCount(files.length, "loose file")} into {formatCount(typeFolders, "type folder")}
                {files.some((m) => m.category === "Images") && " (pictures by year and month taken)"}
              </li>
            )}
            {folders.length > 0 && (
              <li>
                File {formatCount(folders.length, "folder")} whole:{" "}
                {folders.map((m) => `${rel(m.source)} → ${m.category}`).join(", ")}
              </li>
            )}
            {plan.skipped.length > 0 && <li>Leave {formatCount(plan.skipped.length, "item")} alone (reasons below)</li>}
            {chosen.length === 0 && <li>Nothing to move.</li>}
          </ul>
          <div className="flex gap-2">
            <button
              type="button"
              className={button}
              disabled={chosen.length === 0}
              onClick={() =>
                run("Tidying up…", () => organize(plan.root, chosen.map((m) => m.source)), (result) => {
                  if (result.moved > 0) onTidied({ runId: result.runId, kind: "tidy", folder: plan.root, moved: result.moved });
                  return { step: "done", result };
                })
              }
            >
              Tidy up
            </button>
            {plan.moves.length > 0 && (
              <button
                type="button"
                className={button}
                aria-expanded={showDetails}
                onClick={() => setState({ ...state, showDetails: !showDetails })}
              >
                {showDetails ? "Hide details" : "See details"}
              </button>
            )}
            <button type="button" className={button} onClick={() => setState({ step: "idle" })}>
              Cancel
            </button>
          </div>
          {showDetails && (
            <ul className="max-h-80 space-y-0.5 overflow-auto">
              {plan.moves.map((m) => (
                <li key={m.source}>
                  <label className="flex gap-2 break-all">
                    <input type="checkbox" checked={!unticked.has(m.source)} onChange={() => toggle(m.source)} />
                    <span>
                      {rel(m.source)}
                      {m.isFolder && " (whole folder)"} → <span className="font-mono text-xs">{rel(m.dest)}</span>
                    </span>
                  </label>
                </li>
              ))}
            </ul>
          )}
          <Skipped title="left alone" files={plan.skipped} />
        </div>
      );
    }

    case "done": {
      const { result } = state;
      return (
        <div className={box}>
          <p className="font-medium">Done: moved {formatCount(result.moved, "item")}.</p>
          <Skipped title="couldn't be moved" files={result.failed} />
          <p className="text-zinc-500">
            The folder summary above is from before; scan again to refresh it.
            {result.moved > 0 && " The Undo button at the top stays until your next tidy-up."}
          </p>
        </div>
      );
    }
  }
}

type UndoState =
  | { step: "ready" }
  | { step: "busy" }
  | { step: "undone"; result: UndoResult }
  | { step: "error"; message: string };

/**
 * Undo for one tidy-up: the last one (on the scan page, so a new scan doesn't
 * take it away) or any past one (History page). Undoing again is safe: it only
 * retries what didn't go back, so "Try again" is offered when something failed.
 */
export function UndoRun({ run, title = "Last tidy-up" }: { run: TidyRun; title?: string }) {
  const [state, setState] = useState<UndoState>({ step: "ready" });

  async function undo() {
    setState({ step: "busy" });
    try {
      setState({ step: "undone", result: await undoRun(run.runId) });
    } catch (err) {
      setState({ step: "error", message: toAppError(err).message });
    }
  }

  const undoButton = (label: string) => (
    <button type="button" className={button} onClick={undo}>
      {label}
    </button>
  );

  return (
    <div className="space-y-2 rounded-lg border border-zinc-200 p-3 text-sm dark:border-zinc-800" aria-live="polite">
      {state.step === "ready" && (
        <>
          <p>
            {title}:{" "}
            {run.kind === "duplicates"
              ? `sent ${formatCount(run.moved, "duplicate")} to the Recycle Bin from`
              : run.kind === "junk"
                ? `sent ${formatCount(run.moved, "junk item")} to the Recycle Bin from`
                : `moved ${formatCount(run.moved, "item")} in`}{" "}
            <span className="break-all">{run.folder}</span>.
          </p>
          {undoButton("Undo")}
        </>
      )}
      {state.step === "busy" && <p>Putting everything back…</p>}
      {state.step === "undone" && (
        <>
          <p className="font-medium">Undone: put {formatCount(state.result.restored, "item")} back.</p>
          <Skipped title="couldn't be put back" files={state.result.failed} />
          {state.result.failed.length > 0 && undoButton("Try again")}
        </>
      )}
      {state.step === "error" && (
        <>
          <p role="alert">Something went wrong: {state.message}</p>
          {undoButton("Try again")}
        </>
      )}
    </div>
  );
}

export function Skipped({ title, files }: { title: string; files: FailedMove[] }) {
  if (files.length === 0) return null;
  return (
    <details>
      <summary className="cursor-pointer select-none">
        {formatCount(files.length, "item")} {title}
      </summary>
      <ul className="mt-2 space-y-1 pl-5 text-zinc-600 dark:text-zinc-400">
        {files.map((f) => (
          <li key={f.path} className="break-all">
            <span className="font-mono text-xs">{f.path}</span>: {f.reason}
          </li>
        ))}
      </ul>
    </details>
  );
}
