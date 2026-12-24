import { ArrowUUpLeft, Stop, Trash } from "@phosphor-icons/react";
import type { ReactNode } from "react";
import { formatBytes, formatCount } from "../lib/format";
import { useUndo } from "../lib/undo";
import type { useTask } from "../lib/useTask";
import { type PickGroup, PickList } from "./PickList";
import { ProblemList } from "./ProblemList";
import { undoLabel, UndoStatus } from "./RunRow";
import { TaskError } from "./TaskError";
import { Button } from "./ui/Button";
import { StatusLine } from "./ui/Notice";
import { Count, Working } from "./ui/Progress";
import { Tray } from "./ui/Tray";

interface Props {
  task: Pick<ReturnType<typeof useTask>, "step" | "unticked" | "progress" | "result" | "error" | "start" | "confirm" | "toggle">;
  onClose: () => void;
  /** Stops a search that can take minutes. */
  onStop?: () => void;
  root: string;
  /** "Duplicates", "Junk" */
  title: string;
  finding: string;
  /** What one ticked thing is called. */
  noun: [one: string, many: string];
  /** Heading and hint when there's nothing to clean up. */
  empty: [title: string, hint: string];
  hint: ReactNode;
  groups: PickGroup[];
  /** Bytes of every path that can be ticked. */
  sizes: Map<string, number>;
}

/** The shared screen for anything that sends ticked items to the Recycle Bin (duplicates, junk). */
export function RecyclePanel({ task, onClose, onStop, root, title, finding, noun, empty, hint, groups, sizes }: Props) {
  const { step, unticked, result } = task;
  const { state: undoState, undo } = useUndo(result?.runId);

  if (step === "error") return <TaskError title="Couldn't finish this" task={task} onClose={onClose} />;
  if (step === "finding" || step === "applying") {
    return (
      <Tray label={title}>
        <div className="space-y-6">
          <Working message={step === "finding" ? finding : "Sending to the Recycle Bin"} />
          {step === "finding" && onStop && (
            <Button icon={Stop} onClick={onStop}>
              Stop
            </Button>
          )}
        </div>
      </Tray>
    );
  }

  if (step === "done" && result) {
    const label = undoLabel(undoState);
    const undone = undoState.restored > 0;
    return (
      <div className="space-y-6">
        <Tray label={title}>
          <div className="space-y-6">
            <div className="appear space-y-2" role="status">
              <h2 className="text-heading font-bold">
                {result.moved === 0 ? "Nothing was sent" : undone ? "Put back" : "Cleaned up"}
              </h2>
              {result.moved > 0 && !undone && (
                <StatusLine tone="done">Sent {formatCount(result.moved, noun[0], noun[1])} to the Recycle Bin.</StatusLine>
              )}
            </div>
            <UndoStatus state={undoState} folder={root} />
            <div className="flex flex-wrap gap-2">
              {result.moved > 0 && label && (
                <Button variant="primary" icon={ArrowUUpLeft} onClick={undo} disabled={undoState.step === "busy"}>
                  {label}
                </Button>
              )}
              <Button onClick={onClose} disabled={undoState.step === "busy"}>
                Back to folder
              </Button>
            </div>
          </div>
        </Tray>
        <ProblemList title="couldn't be sent" items={result.failed} root={root} />
      </div>
    );
  }

  if (sizes.size === 0) {
    return (
      <Tray label={title}>
        <div className="appear space-y-6">
          <div>
            <h2 className="text-heading font-bold">{empty[0]}</h2>
            <p className="text-muted">{empty[1]}</p>
          </div>
          <Button onClick={onClose}>Back to folder</Button>
        </div>
      </Tray>
    );
  }

  const chosen = [...sizes.keys()].filter((path) => !unticked.has(path));
  const freed = chosen.reduce((sum, path) => sum + (sizes.get(path) ?? 0), 0);
  return (
    <div className="space-y-6">
      <Tray label={title}>
        <div className="space-y-6">
          <div>
            <h2 className="text-heading font-bold">{title}</h2>
            <p className="text-muted">Nothing has been sent yet.</p>
          </div>
          <dl className="grid grid-cols-2 gap-4 sm:max-w-md">
            <div className="flex flex-col-reverse justify-end gap-1">
              <dt className="text-hint text-muted">{chosen.length === 1 ? noun[0] : noun[1]} ticked</dt>
              <dd className="font-display text-figure font-semibold tabular-nums">
                <Count value={chosen.length} />
              </dd>
            </div>
            <div className="flex flex-col-reverse justify-end gap-1">
              <dt className="text-hint text-muted">of space to free</dt>
              <dd className="font-display text-figure font-semibold whitespace-nowrap tabular-nums">{formatBytes(freed)}</dd>
            </div>
          </dl>
          <p className="max-w-[65ch] text-muted">{hint}</p>
          <div className="flex flex-wrap items-center gap-2">
            <Button variant="primary" icon={Trash} disabled={chosen.length === 0} onClick={() => task.confirm(chosen)}>
              Recycle {formatCount(chosen.length, "item")}
            </Button>
            <Button variant="quiet" onClick={onClose}>
              Cancel
            </Button>
            {chosen.length === 0 && <span className="text-hint text-muted">Tick something below first.</span>}
          </div>
        </div>
      </Tray>
      <PickList label={title} groups={groups} unticked={unticked} onToggle={task.toggle} />
    </div>
  );
}
