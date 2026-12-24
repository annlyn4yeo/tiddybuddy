import { ArrowUUpLeft, Broom, Copy, FolderSimple, type Icon, Trash } from "@phosphor-icons/react";
import { folderName, formatCount } from "../lib/format";
import type { TidyRun } from "../lib/useTask";
import { type UndoState, useUndo } from "../lib/undo";
import { ProblemList } from "./ProblemList";
import { Button } from "./ui/Button";
import { StatusLine } from "./ui/Notice";
import { Count } from "./ui/Progress";

const icons: Record<string, Icon> = { tidy: FolderSimple, duplicates: Copy, junk: Broom };

/** "Moved 19 items" / "Sent 3 duplicates to the Recycle Bin". */
export function describeRun({ kind, moved }: Pick<TidyRun, "kind" | "moved">): string {
  if (kind === "duplicates") return `Sent ${formatCount(moved, "duplicate")} to the Recycle Bin`;
  if (kind === "junk") return `Sent ${formatCount(moved, "junk item")} to the Recycle Bin`;
  return `Moved ${formatCount(moved, "item")}`;
}

/** What an Undo is doing or did, in words. Nothing while it hasn't been pressed. */
export function UndoStatus({ state, folder }: { state: UndoState; folder: string }) {
  if (state.step === "ready") return null;
  if (state.step === "busy") {
    const { progress } = state;
    return (
      <p role="status" className="text-muted tabular-nums">
        Putting everything back
        {progress && progress.total > 0 && (
          <span aria-hidden>
            : <Count value={progress.done} /> of {progress.total.toLocaleString()}
          </span>
        )}
      </p>
    );
  }
  if (state.step === "error") {
    return (
      <div role="alert">
        <StatusLine tone="problem">Couldn't undo this. {state.message}</StatusLine>
      </div>
    );
  }
  const { restored, failed } = state;
  return (
    <div className="space-y-3" role="status">
      {(restored > 0 || failed.length === 0) && (
        <StatusLine tone="done">
          {restored > 0
            ? `Put ${formatCount(restored, "item")} back where ${restored === 1 ? "it was" : "they were"}.`
            : "Already put back."}
        </StatusLine>
      )}
      <ProblemList title="couldn't be put back" items={failed} root={folder} />
    </div>
  );
}

/** Undo, or "Try again" once some of it didn't work. Null when there's nothing left to undo. */
export function undoLabel(state: UndoState): string | null {
  if (state.step === "undone") return state.failed.length > 0 ? "Try again" : null;
  return state.step === "error" ? "Try again" : "Undo";
}

/** One past run with its Undo: under the folder on the Tidy screen, and on every line of History. */
export function RunRow({ run, when, onDismiss }: { run: TidyRun; when?: string; onDismiss?: () => void }) {
  const { state, undo } = useUndo(run.runId);
  const Glyph = icons[run.kind] ?? Trash;
  const label = undoLabel(state);
  const what = `${describeRun(run)} ${run.kind === "tidy" ? "in" : "from"} ${folderName(run.folder)}`;
  return (
    <div className="flex items-start gap-4">
      <span className="grid size-10 shrink-0 place-items-center rounded-tile bg-ink/5">
        <Glyph size={20} aria-hidden />
      </span>
      <div className="min-w-0 flex-1 space-y-2">
        <div>
          <p className="font-medium">{what}</p>
          <p className="text-hint text-muted">
            {when && <span className="mr-3 tabular-nums">{when}</span>}
            <span className="font-mono break-all">{run.folder}</span>
          </p>
        </div>
        <UndoStatus state={state} folder={run.folder} />
      </div>
      {label ? (
        <Button
          icon={ArrowUUpLeft}
          onClick={undo}
          disabled={state.step === "busy"}
          aria-label={`${label}: ${what}${when ? `, ${when}` : ""}`}
        >
          {label}
        </Button>
      ) : (
        onDismiss && (
          <Button variant="quiet" onClick={onDismiss}>
            Dismiss
          </Button>
        )
      )}
    </div>
  );
}
