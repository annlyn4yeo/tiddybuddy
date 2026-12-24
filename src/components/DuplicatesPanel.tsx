import { useMemo } from "react";
import { cancelFindDuplicates, findDuplicates, trashDuplicates } from "../lib/commands";
import { formatBytes, relativeTo } from "../lib/format";
import { type TaskProps, useTask } from "../lib/useTask";
import type { DuplicatePlan } from "../types/duplicates";
import { RecyclePanel } from "./RecyclePanel";

/** Files with exactly the same content: one copy stays, the ticked extras go to the Recycle Bin. */
export function DuplicatesPanel(props: TaskProps) {
  const task = useTask<DuplicatePlan>({ ...props, kind: "duplicates", find: findDuplicates, apply: trashDuplicates });
  const { plan } = task;
  const sizes = useMemo(() => new Map(plan?.groups.flatMap((g) => g.extras.map((path) => [path, g.size] as const))), [plan]);
  const root = plan?.root ?? props.folder;

  const groups = useMemo(
    () =>
      (plan?.groups ?? []).map((g) => ({
        key: g.keep,
        label: relativeTo(root, g.keep),
        title: (
          <span className="flex min-w-0 items-center gap-3">
            <span className="shrink-0 text-hint text-done">Stays</span>
            <span className="truncate font-mono text-hint font-normal" title={g.keep}>
              {relativeTo(root, g.keep)}
            </span>
          </span>
        ),
        note: `${formatBytes(g.size)} each`,
        tickAll: false,
        items: g.extras.map((path) => ({ path, name: relativeTo(root, path) })),
      })),
    [plan, root],
  );

  return (
    <RecyclePanel
      task={task}
      onClose={props.onClose}
      onStop={cancelFindDuplicates}
      root={root}
      title="Duplicates"
      finding="Comparing files"
      noun={["duplicate", "duplicates"]}
      empty={["No duplicates found", "Every file in here is one of a kind."]}
      hint="These files have exactly the same content, whatever their names. One copy of each always stays. Undo brings the others back from the Recycle Bin."
      sizes={sizes}
      groups={groups}
    />
  );
}
