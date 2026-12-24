import { ArrowRight, ArrowUUpLeft } from "@phosphor-icons/react";
import { useEffect, useState } from "react";
import { RunRow } from "../components/RunRow";
import { Button } from "../components/ui/Button";
import { Folder } from "../components/ui/Folder";
import { Notice } from "../components/ui/Notice";
import { listRuns, toAppError } from "../lib/commands";
import { folderName, formatCount, formatDay } from "../lib/format";
import type { RunSummary } from "../types/organize";

/** Every past run, by day, newest first, each with its own Undo. */
export function HistoryPage({ onTidy }: { onTidy: () => void }) {
  const [runs, setRuns] = useState<RunSummary[] | null>(null);
  const [error, setError] = useState<string | null>(null);

  function load() {
    setError(null);
    listRuns()
      .then(setRuns)
      .catch((err) => setError(toAppError(err).message));
  }
  useEffect(load, []);

  const days = new Map<string, RunSummary[]>();
  for (const run of runs ?? []) {
    const day = formatDay(new Date(run.started));
    days.set(day, [...(days.get(day) ?? []), run]);
  }

  return (
    <div className="space-y-8">
      <header className="space-y-2">
        <h1 className="font-display text-title font-semibold">History</h1>
        <p className="max-w-[58ch] text-muted">
          Everything tiddybuddy changed on this PC. Undo puts it back and never overwrites a file.
        </p>
      </header>

      {error && (
        <Notice tone="problem" title="Couldn't load your history" actions={<Button onClick={load}>Try again</Button>}>
          <p>{error}</p>
        </Notice>
      )}

      {!runs && !error && (
        <div role="status" className="space-y-6">
          <span className="sr-only">Loading your history</span>
          {[0, 1, 2].map((i) => (
            <div key={i} className="flex items-center gap-4" aria-hidden>
              <span className="size-10 rounded-tile bg-ink/5" />
              <span className="h-4 w-64 rounded-box bg-ink/5" />
            </div>
          ))}
        </div>
      )}

      {runs?.length === 0 && (
        <div className="flex flex-col items-start gap-6 rounded-card bg-card p-6">
          <Folder size="lg" />
          <div>
            <h2 className="text-heading font-bold">Nothing here yet</h2>
            <p className="text-muted">When you tidy a folder, it shows up here with its own Undo.</p>
          </div>
          <Button variant="primary" icon={ArrowRight} onClick={onTidy}>
            Pick a folder
          </Button>
        </div>
      )}

      {[...days].map(([day, dayRuns]) => (
        <section key={day} className="space-y-4">
          <h2 className="text-heading font-bold">{day}</h2>
          <ul className="space-y-6">
            {dayRuns.map((r) => {
              const time = new Date(r.started).toLocaleTimeString(undefined, { hour: "numeric", minute: "2-digit" });
              return (
                <li key={r.runId}>
                  {r.moved > 0 ? (
                    <RunRow run={{ runId: r.runId, kind: r.kind, folder: r.folder, moved: r.moved }} when={time} />
                  ) : (
                    <PutBack run={r} time={time} />
                  )}
                </li>
              );
            })}
          </ul>
        </section>
      ))}
    </div>
  );
}

/** A run that was undone completely. */
function PutBack({ run, time }: { run: RunSummary; time: string }) {
  return (
    <div className="flex items-start gap-4 text-muted">
      <span className="grid size-10 shrink-0 place-items-center rounded-tile bg-ink/5">
        <ArrowUUpLeft size={20} aria-hidden />
      </span>
      <div className="min-w-0">
        <p>
          Put {formatCount(run.putBack, "item")} back in {folderName(run.folder)}
        </p>
        <p className="text-hint">
          <span className="mr-3 tabular-nums">{time}</span>
          <span className="font-mono break-all">{run.folder}</span>
        </p>
      </div>
    </div>
  );
}
