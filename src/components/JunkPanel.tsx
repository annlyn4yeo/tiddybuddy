import { useState } from "react";
import { findJunk, toAppError, trashJunk } from "../lib/commands";
import { formatBytes, formatCount } from "../lib/format";
import type { JunkPlan } from "../types/junk";
import type { RunResult } from "../types/organize";
import { box, button, Skipped, type TidyRun } from "./OrganizePanel";

type State =
  | { step: "idle" }
  | { step: "busy"; message: string }
  | { step: "preview"; plan: JunkPlan; unticked: Set<string> }
  | { step: "done"; result: RunResult }
  | { step: "error"; message: string };

// Plain on purpose: the visual design comes in the UI phase.
// `onDone` hands the run to the page, which shows its Undo button.
export function JunkPanel({ folder, onDone }: { folder: string; onDone: (run: TidyRun) => void }) {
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
              run("Looking for junk…", () => findJunk(folder), (plan) => ({
                step: "preview",
                plan,
                // Empty folders aren't ticked: one may be a folder you just made.
                unticked: new Set(plan.items.filter((i) => i.kind === "empty folder").map((i) => i.path)),
              }))
            }
          >
            Find junk
          </button>
          <p className="text-zinc-500">
            Half-finished downloads and temporary files untouched for a day, and empty folders. You choose what goes to the
            Recycle Bin.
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
      const chosen = plan.items.filter((i) => !unticked.has(i.path));
      const freed = chosen.reduce((sum, i) => sum + i.size, 0);
      const toggle = (path: string) => {
        const next = new Set(unticked);
        if (!next.delete(path)) next.add(path);
        setState({ ...state, unticked: next });
      };
      if (plan.items.length === 0) {
        return (
          <div className={box}>
            <p className="font-medium">No junk found.</p>
            <button type="button" className={button} onClick={() => setState({ step: "idle" })}>
              Back
            </button>
          </div>
        );
      }
      return (
        <div className={box}>
          <p className="font-medium">
            {formatCount(chosen.length, "item")} ticked, freeing {formatBytes(freed)}.
          </p>
          <div className="flex gap-2">
            <button
              type="button"
              className={button}
              disabled={chosen.length === 0}
              onClick={() =>
                run("Sending to the Recycle Bin…", () => trashJunk(plan.root, chosen.map((i) => i.path)), (result) => {
                  if (result.moved > 0) onDone({ runId: result.runId, kind: "junk", folder: plan.root, moved: result.moved });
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
          <ul className="max-h-96 space-y-1 overflow-auto">
            {plan.items.map((i) => (
              <li key={i.path}>
                <label className="flex gap-2 break-all">
                  <input type="checkbox" checked={!unticked.has(i.path)} onChange={() => toggle(i.path)} />
                  <span>
                    <span className="font-mono text-xs">{i.path.slice(plan.root.length + 1)}</span>{" "}
                    <span className="text-zinc-500">
                      ({i.kind}
                      {i.kind !== "empty folder" && `, ${formatBytes(i.size)}`})
                    </span>
                  </span>
                </label>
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
          <p className="font-medium">Sent {formatCount(result.moved, "item")} to the Recycle Bin.</p>
          <Skipped title="couldn't be sent" files={result.failed} />
          {result.moved > 0 && <p className="text-zinc-500">The Undo button at the top brings them back.</p>}
        </div>
      );
    }
  }
}
