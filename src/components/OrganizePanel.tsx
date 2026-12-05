import { useState } from "react";
import { organize, planOrganize, toAppError, undoRun } from "../lib/commands";
import { formatCount } from "../lib/format";
import type { FailedMove, OrganizePlan, RunResult, UndoResult } from "../types/organize";

type State =
  | { step: "idle" }
  | { step: "busy"; message: string }
  | { step: "preview"; plan: OrganizePlan; unticked: Set<string>; showDetails: boolean }
  | { step: "done"; result: RunResult }
  | { step: "undone"; result: UndoResult }
  | { step: "error"; message: string };

// Plain on purpose: the visual design comes in the UI phase.
export function OrganizePanel({ folder }: { folder: string }) {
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

  const box = "mt-5 space-y-3 border-t border-zinc-200 pt-4 text-sm dark:border-zinc-800";
  const button = "rounded-lg border border-zinc-300 px-3 py-1 disabled:opacity-50 dark:border-zinc-700";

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
                run("Tidying up…", () => organize(plan.root, chosen.map((m) => m.source)), (result) => ({
                  step: "done",
                  result,
                }))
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
          {result.moved > 0 && (
            <button
              type="button"
              className={button}
              onClick={() =>
                run("Putting everything back…", () => undoRun(result.runId), (r) => ({ step: "undone", result: r }))
              }
            >
              Undo
            </button>
          )}
          <p className="text-zinc-500">The folder summary above is from before; scan again to refresh it.</p>
        </div>
      );
    }

    case "undone":
      return (
        <div className={box}>
          <p className="font-medium">Undone: put {formatCount(state.result.restored, "item")} back.</p>
          <Skipped title="couldn't be put back" files={state.result.failed} />
        </div>
      );
  }
}

function Skipped({ title, files }: { title: string; files: FailedMove[] }) {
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
