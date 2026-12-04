import { useState } from "react";
import { organize, planOrganize, toAppError, undoRun } from "../lib/commands";
import { formatCount } from "../lib/format";
import type { FailedMove, OrganizePlan, RunResult, UndoResult } from "../types/organize";

type State =
  | { step: "idle" }
  | { step: "busy"; message: string }
  | { step: "preview"; plan: OrganizePlan; unticked: Set<string> }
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
    }));

  const box = "mt-5 space-y-3 border-t border-zinc-200 pt-4 text-sm dark:border-zinc-800";
  const button = "rounded-lg border border-zinc-300 px-3 py-1 disabled:opacity-50 dark:border-zinc-700";

  switch (state.step) {
    case "idle":
      return (
        <div className={box}>
          <button type="button" className={button} onClick={preview}>
            Preview: organize by type
          </button>
          <p className="text-zinc-500">Shows the plan first. Nothing moves until you press Organize.</p>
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
      const { plan, unticked } = state;
      const chosen = plan.moves.filter((m) => !unticked.has(m.source)).map((m) => m.source);
      const toggle = (source: string) => {
        const next = new Set(unticked);
        if (!next.delete(source)) next.add(source);
        setState({ ...state, unticked: next });
      };
      const rel = (path: string) => path.slice(plan.root.length + 1);
      return (
        <div className={box}>
          <p className="font-medium">
            Plan: {formatCount(plan.moves.length, "file")} into type folders inside this folder. Untick anything to leave
            it where it is. Files in subfolders aren't touched.
          </p>
          {plan.moves.length > 0 && (
            <ul className="max-h-80 space-y-0.5 overflow-auto">
              {plan.moves.map((m) => (
                <li key={m.source}>
                  <label className="flex gap-2 break-all">
                    <input type="checkbox" checked={!unticked.has(m.source)} onChange={() => toggle(m.source)} />
                    <span>
                      {rel(m.source)} → <span className="font-mono text-xs">{rel(m.dest)}</span>
                    </span>
                  </label>
                </li>
              ))}
            </ul>
          )}
          <Skipped title="left where they are" files={plan.skipped} />
          <div className="flex gap-2">
            <button
              type="button"
              className={button}
              disabled={chosen.length === 0}
              onClick={() =>
                run("Organizing…", () => organize(plan.root, chosen), (result) => ({ step: "done", result }))
              }
            >
              Organize {formatCount(chosen.length, "file")}
            </button>
            <button type="button" className={button} onClick={() => setState({ step: "idle" })}>
              Cancel
            </button>
          </div>
        </div>
      );
    }

    case "done": {
      const { result } = state;
      return (
        <div className={box}>
          <p className="font-medium">Moved {formatCount(result.moved, "file")}.</p>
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
          <p className="font-medium">Undone: put {formatCount(state.result.restored, "file")} back.</p>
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
        {formatCount(files.length, "file")} {title}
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
