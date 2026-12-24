import { ArrowRight, ArrowUUpLeft, Files, FolderSimple, HandPalm, type Icon } from "@phosphor-icons/react";
import { type ReactNode, useMemo, useState } from "react";
import { organize, planOrganize } from "../lib/commands";
import { formatCount, relativeTo } from "../lib/format";
import { typeColor } from "../lib/typeColors";
import { useUndo } from "../lib/undo";
import { type TaskProps, useTask } from "../lib/useTask";
import type { OrganizePlan, PlannedMove } from "../types/organize";
import { type PickGroup, PickList } from "./PickList";
import { ProblemList } from "./ProblemList";
import { undoLabel, UndoStatus } from "./RunRow";
import { TaskError } from "./TaskError";
import { Button } from "./ui/Button";
import { Folder } from "./ui/Folder";
import { StatusLine } from "./ui/Notice";
import { Working } from "./ui/Progress";
import { Tray } from "./ui/Tray";

/** Tidy up: the plan, the moving, and the result, all in one card whose folders stay put. */
export function OrganizePanel(props: TaskProps) {
  const task = useTask<OrganizePlan>({ ...props, kind: "tidy", find: planOrganize, apply: organize });
  const [showDetails, setShowDetails] = useState(false);
  const { step, plan, unticked, result } = task;
  const { state: undoState, undo } = useUndo(result?.runId);

  // The folders, biggest first. Worked out once, so unticking doesn't reshuffle them.
  const byType = useMemo(() => {
    const groups = new Map<string, PlannedMove[]>();
    for (const move of plan?.moves ?? []) {
      const group = groups.get(move.category);
      if (group) group.push(move);
      else groups.set(move.category, [move]);
    }
    return [...groups].sort((a, b) => b[1].length - a[1].length);
  }, [plan]);

  const groups = useMemo(
    () =>
      byType.map(([category, moves]): PickGroup => ({
        key: category,
        title: category,
        label: category,
        color: typeColor(category),
        note: formatCount(moves.length, "item"),
        items: moves.map((m) => ({
          path: m.source,
          name: relativeTo(plan?.root ?? "", m.source),
          to: relativeTo(plan?.root ?? "", m.dest),
          note: m.isFolder ? "whole folder" : undefined,
        })),
      })),
    [byType, plan],
  );

  if (step === "error") return <TaskError title="Couldn't tidy this folder" task={task} onClose={props.onClose} />;
  if (step === "finding" || !plan) {
    return (
      <Tray label="Tidy up">
        <Working message="Working out where everything goes" />
      </Tray>
    );
  }

  const rel = (path: string) => relativeTo(plan.root, path);
  const failed = new Set(result?.failed.map((f) => f.path));
  const chosen = plan.moves.filter((m) => !unticked.has(m.source));
  const files = chosen.filter((m) => !m.isFolder);
  const folders = chosen.filter((m) => m.isFolder);
  const typeFolders = new Set(files.map((m) => m.category)).size;
  const label = undoLabel(undoState);
  const putBack = undoState.restored > 0;
  const filed = step === "done" && !putBack && (result?.moved ?? 0) > 0;

  return (
    <div className="space-y-6">
      <Tray label="Tidy up">
        <div className="space-y-6">
          {step === "applying" ? (
            <Working message="Tidying up" progress={task.progress} />
          ) : step === "done" && result ? (
            <div className="appear space-y-2" role="status">
              <h2 className="text-heading font-bold">{result.moved === 0 ? "Nothing moved" : putBack ? "Put back" : "Tidied"}</h2>
              {result.moved > 0 && !putBack && <StatusLine tone="done">Moved {formatCount(result.moved, "item")}.</StatusLine>}
            </div>
          ) : (
            <div>
              <h2 className="text-heading font-bold">{plan.moves.length > 0 ? "Here's the plan" : "Nothing to tidy here"}</h2>
              <p className="text-muted">
                {plan.moves.length > 0
                  ? "Nothing has moved yet."
                  : plan.skipped.length > 0
                    ? "There's nothing tiddybuddy can file with confidence, so it leaves everything where it is."
                    : "This folder has no loose files or folders to file."}
              </p>
            </div>
          )}

          {byType.length > 0 && (
            <ul className="flex flex-wrap gap-x-3 gap-y-4" aria-label="Where things go">
              {byType.map(([category, moves], i) => {
                const count = moves.filter((m) => !unticked.has(m.source) && !failed.has(m.source)).length;
                return (
                  <li
                    key={category}
                    className={`transition-opacity duration-300 ease-glide ${count === 0 ? "opacity-30" : ""}`}
                    aria-label={`${category}: ${formatCount(count, "item")}`}
                  >
                    <Folder color={typeColor(category)} open={!filed && count > 0} count={count} index={i} />
                    <p className="mt-2 text-hint font-medium" aria-hidden>
                      {category}
                    </p>
                  </li>
                );
              })}
            </ul>
          )}

          {step === "preview" && (
            <>
              <ul className="space-y-2">
                {files.length > 0 && (
                  <PlanLine icon={Files}>
                    Move {formatCount(files.length, "loose file")} into {formatCount(typeFolders, "folder")}
                    {files.some((m) => m.category === "Images") && ", pictures by year and month taken"}.
                  </PlanLine>
                )}
                {folders.length > 0 && (
                  <PlanLine icon={FolderSimple}>
                    File {formatCount(folders.length, "folder")} whole: {listNames(folders.map((m) => rel(m.source)))}.
                  </PlanLine>
                )}
                {plan.skipped.length > 0 && (
                  <PlanLine icon={HandPalm}>
                    Leave {formatCount(plan.skipped.length, "item")} alone. The reasons are below.
                  </PlanLine>
                )}
                {plan.moves.length > 0 && chosen.length === 0 && (
                  <PlanLine icon={HandPalm}>Nothing is ticked, so nothing moves.</PlanLine>
                )}
              </ul>
              <div className="flex flex-wrap gap-2">
                {plan.moves.length > 0 && (
                  <>
                    <Button
                      variant="primary"
                      icon={ArrowRight}
                      disabled={chosen.length === 0}
                      onClick={() => task.confirm(chosen.map((m) => m.source))}
                    >
                      Tidy up
                    </Button>
                    <Button aria-expanded={showDetails} onClick={() => setShowDetails(!showDetails)}>
                      {showDetails ? "Hide details" : "See details"}
                    </Button>
                  </>
                )}
                <Button variant={plan.moves.length > 0 ? "quiet" : "ghost"} onClick={props.onClose}>
                  {plan.moves.length > 0 ? "Cancel" : "Back to folder"}
                </Button>
              </div>
            </>
          )}

          {step === "done" && result && (
            <>
              <UndoStatus state={undoState} folder={plan.root} />
              <div className="flex flex-wrap gap-2">
                {result.moved > 0 && label && (
                  <Button variant="primary" icon={ArrowUUpLeft} onClick={undo} disabled={undoState.step === "busy"}>
                    {label}
                  </Button>
                )}
                <Button onClick={props.onClose} disabled={undoState.step === "busy"}>
                  Back to folder
                </Button>
              </div>
            </>
          )}
        </div>
      </Tray>

      {step === "done" && result && <ProblemList title="couldn't be moved" items={result.failed} root={plan.root} />}

      {step === "preview" && showDetails && (
        <div className="appear">
          <PickList label="Everything in the plan" unticked={unticked} onToggle={task.toggle} groups={groups} />
        </div>
      )}
      <ProblemList title="left alone" items={plan.skipped} root={plan.root} calm />
    </div>
  );
}

function PlanLine({ icon: Glyph, children }: { icon: Icon; children: ReactNode }) {
  return (
    <li className="flex items-start gap-2">
      <Glyph size={20} className="mt-px shrink-0 text-muted" aria-hidden />
      <span className="min-w-0 break-words">{children}</span>
    </li>
  );
}

/** "A, B, C and 4 more" */
function listNames(names: string[]): string {
  if (names.length <= 4) return names.join(", ");
  return `${names.slice(0, 3).join(", ")} and ${names.length - 3} more`;
}
