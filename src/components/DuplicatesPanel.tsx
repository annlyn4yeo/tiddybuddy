import { useState } from "react";
import { findDuplicates, toAppError, trashDuplicates } from "../lib/commands";
import { formatBytes, formatCount } from "../lib/format";
import type { DuplicatePlan } from "../types/duplicates";
import type { RunResult } from "../types/organize";
import { box, button, Skipped, type TidyRun } from "./OrganizePanel";

type State =
  | { step: "idle" }
  | { step: "busy"; message: string }
  | { step: "preview"; plan: DuplicatePlan; unticked: Set<string> }
  | { step: "done"; result: RunResult }
  | { step: "error"; message: string };

// Plain on purpose: the visual design comes in the UI phase.
// `onDone` hands the run to the page, which shows its Undo button.
export function DuplicatesPanel({ folder, onDone }: { folder: string; onDone: (run: TidyRun) => void }) {
  const [state, setState] = useState<State>({ step: "idle" });

  async function run<T>(message: string, work: () => Promise<T>, next: (value: T) => State) {
    setState({ step: "busy", message });
    try {
      setState(next(await work()));
    } catch (err) {
      setState({ step: "error", message: toAppError(err).message });
    }
  }

  switch (state.step) {
    case "idle":
      return (
        <div className={box}>
          <button
            type="button"
            className={button}
            onClick={() =>
              run("Comparing files…", () => findDuplicates(folder), (plan) => ({ step: "preview", plan, unticked: new Set() }))
            }
          >
            Find duplicate files
          </button>
          <p className="text-zinc-500">
            Files with exactly the same content, whatever their names. You choose which extra copies go to the Recycle Bin.
          </p>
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
      const chosen = plan.groups.flatMap((g) => g.extras.filter((e) => !unticked.has(e)).map((path) => ({ path, size: g.size })));
      const freed = chosen.reduce((sum, c) => sum + c.size, 0);
      const toggle = (path: string) => {
        const next = new Set(unticked);
        if (!next.delete(path)) next.add(path);
        setState({ ...state, unticked: next });
      };
      const rel = (path: string) => path.slice(plan.root.length + 1);
      if (plan.groups.length === 0) {
        return (
          <div className={box}>
            <p className="font-medium">No duplicate files found.</p>
            <button type="button" className={button} onClick={() => setState({ step: "idle" })}>
              Back
            </button>
          </div>
        );
      }
      return (
        <div className={box}>
          <p className="font-medium">
            {formatCount(chosen.length, "extra copy", "extra copies")} ticked, freeing {formatBytes(freed)}. One copy of every
            file always stays.
          </p>
          <div className="flex gap-2">
            <button
              type="button"
              className={button}
              disabled={chosen.length === 0}
              onClick={() =>
                run("Sending to the Recycle Bin…", () => trashDuplicates(plan.root, chosen.map((c) => c.path)), (result) => {
                  if (result.moved > 0) onDone({ runId: result.runId, kind: "duplicates", folder: plan.root, moved: result.moved });
                  return { step: "done", result };
                })
              }
            >
              Send {chosen.length} to the Recycle Bin
            </button>
            <button type="button" className={button} onClick={() => setState({ step: "idle" })}>
              Cancel
            </button>
          </div>
          <ul className="max-h-96 space-y-3 overflow-auto">
            {plan.groups.map((g) => (
              <li key={g.keep} className="break-all">
                <p>
                  Keep <span className="font-mono text-xs">{rel(g.keep)}</span>{" "}
                  <span className="text-zinc-500">({formatBytes(g.size)} each)</span>
                </p>
                {g.extras.map((extra) => (
                  <label key={extra} className="ml-5 flex gap-2">
                    <input type="checkbox" checked={!unticked.has(extra)} onChange={() => toggle(extra)} />
                    <span className="font-mono text-xs">{rel(extra)}</span>
                  </label>
                ))}
              </li>
            ))}
          </ul>
        </div>
      );
    }

    case "done": {
      const { result } = state;
      return (
        <div className={box}>
          <p className="font-medium">Sent {formatCount(result.moved, "duplicate")} to the Recycle Bin.</p>
          <Skipped title="couldn't be sent" files={result.failed} />
          {result.moved > 0 && <p className="text-zinc-500">The Undo button at the top brings them back.</p>}
        </div>
      );
    }
  }
}
