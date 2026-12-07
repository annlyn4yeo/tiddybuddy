import { useEffect, useState } from "react";
import { UndoRun } from "../components/OrganizePanel";
import { listRuns, toAppError } from "../lib/commands";
import { formatCount } from "../lib/format";
import type { RunSummary } from "../types/organize";

// Plain on purpose: the visual design comes in the UI phase.
export function HistoryPage() {
  const [runs, setRuns] = useState<RunSummary[] | null>(null);
  const [error, setError] = useState<string | null>(null);

  useEffect(() => {
    listRuns()
      .then(setRuns)
      .catch((err) => setError(toAppError(err).message));
  }, []);

  return (
    <div className="space-y-6">
      <div>
        <h1 className="text-2xl font-semibold">History</h1>
        <p className="mt-1 text-sm text-zinc-500 dark:text-zinc-400">
          Every tidy-up on this PC, newest first. Undo puts the items back where they were; nothing is ever overwritten.
        </p>
      </div>
      {error && <p role="alert">Couldn't load the history: {error}</p>}
      {runs?.length === 0 && <p className="text-sm">No tidy-ups yet.</p>}
      <ul className="space-y-3">
        {runs?.map((r) => {
          const when = new Date(r.started).toLocaleString();
          return (
            <li key={r.runId}>
              {r.moved > 0 ? (
                <UndoRun run={{ runId: r.runId, kind: r.kind, folder: r.folder, moved: r.moved }} title={when} />
              ) : (
                <p className="rounded-lg border border-zinc-200 p-3 text-sm text-zinc-500 dark:border-zinc-800">
                  {when}: put back ({formatCount(r.putBack, "item")}) in <span className="break-all">{r.folder}</span>.
                </p>
              )}
            </li>
          );
        })}
      </ul>
    </div>
  );
}
