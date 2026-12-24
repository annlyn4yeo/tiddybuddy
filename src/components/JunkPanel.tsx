import { useMemo } from "react";
import { findJunk, trashJunk } from "../lib/commands";
import { formatBytes, formatCount, relativeTo } from "../lib/format";
import { type TaskProps, useTask } from "../lib/useTask";
import type { JunkKind, JunkPlan } from "../types/junk";
import { RecyclePanel } from "./RecyclePanel";

const KINDS: [JunkKind, string][] = [
  ["half-finished download", "Half-finished downloads"],
  ["temporary file", "Temporary files"],
  ["empty folder", "Empty folders"],
];

/** Leftovers nobody needs. The ticked ones go to the Recycle Bin. */
export function JunkPanel(props: TaskProps) {
  const task = useTask<JunkPlan>({
    ...props,
    kind: "junk",
    find: findJunk,
    // Empty folders aren't ticked: one may be a folder you just made.
    startUnticked: (plan) => plan.items.filter((i) => i.kind === "empty folder").map((i) => i.path),
    apply: trashJunk,
  });
  const { plan } = task;
  const sizes = useMemo(() => new Map(plan?.items.map((i) => [i.path, i.size] as const)), [plan]);
  const root = plan?.root ?? props.folder;

  const groups = useMemo(
    () =>
      KINDS.flatMap(([kind, title]) => {
        const items = (plan?.items ?? []).filter((i) => i.kind === kind);
        if (items.length === 0) return [];
        return {
          key: kind,
          title,
          label: title,
          note: formatCount(items.length, "item"),
          items: items.map((i) => ({
            path: i.path,
            name: relativeTo(root, i.path),
            note: kind === "empty folder" ? undefined : formatBytes(i.size),
          })),
        };
      }),
    [plan, root],
  );

  return (
    <RecyclePanel
      task={task}
      onClose={props.onClose}
      root={root}
      title="Junk"
      finding="Looking for junk"
      noun={["junk item", "junk items"]}
      empty={["No junk found", "No old leftovers and no empty folders in here."]}
      hint="Downloads and temporary files only count as junk when nothing has touched them for a day. Empty folders start unticked, in case you just made one. Undo brings everything back."
      sizes={sizes}
      groups={groups}
    />
  );
}
