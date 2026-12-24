import { ArrowRight } from "@phosphor-icons/react";
import { type ReactNode, useMemo } from "react";
import { Checkbox } from "./ui/Checkbox";
import { VirtualList } from "./ui/VirtualList";

export interface PickItem {
  path: string;
  /** Shown instead of the full path. */
  name: string;
  /** Where it goes. */
  to?: string;
  /** Size, "whole folder", ... */
  note?: string;
}

export interface PickGroup {
  key: string;
  title: ReactNode;
  /** The title in plain words, for screen readers. */
  label: string;
  note?: string;
  color?: string;
  /** False for a group whose title is a file that stays (duplicates): nothing to tick. */
  tickAll?: boolean;
  items: PickItem[];
}

type Row = { type: "group"; group: PickGroup } | { type: "item"; item: PickItem };

/**
 * Tick boxes for a plan, in groups. The whole line can be clicked.
 * Keep `groups` the same object between ticks (useMemo): with 20,000 files, rebuilding it on every tick is slow.
 */
export function PickList(props: {
  label: string;
  groups: PickGroup[];
  unticked: ReadonlySet<string>;
  onToggle: (paths: string[]) => void;
}) {
  const { label, groups, unticked, onToggle } = props;
  const rows = useMemo(
    () =>
      groups.flatMap((group): Row[] => [{ type: "group", group }, ...group.items.map((item): Row => ({ type: "item", item }))]),
    [groups],
  );
  return (
    <VirtualList
      label={label}
      rows={rows}
      keyOf={(row) => (row.type === "group" ? `group ${row.group.key}` : row.item.path)}
      render={(row) =>
        row.type === "group" ? (
          <GroupRow group={row.group} unticked={unticked} onToggle={onToggle} />
        ) : (
          <ItemRow item={row.item} ticked={!unticked.has(row.item.path)} onToggle={() => onToggle([row.item.path])} />
        )
      }
    />
  );
}

function GroupRow({
  group,
  unticked,
  onToggle,
}: {
  group: PickGroup;
  unticked: ReadonlySet<string>;
  onToggle: (paths: string[]) => void;
}) {
  const { title, label, note, color, items, tickAll = true } = group;
  const ticked = items.filter((i) => !unticked.has(i.path)).length;
  const content = (
    <>
      {color && <span className="size-3 shrink-0 rounded-full" style={{ background: color }} aria-hidden />}
      <span className="min-w-0 truncate font-bold">{title}</span>
      {note && <span className="ml-auto shrink-0 text-hint text-muted tabular-nums">{note}</span>}
    </>
  );
  if (!tickAll) return <div className="flex h-full items-center gap-3 px-3">{content}</div>;
  return (
    <label className="flex h-full items-center gap-3 rounded-tile px-3 hover:bg-ink/5">
      <Checkbox
        label={`All ${label}`}
        checked={ticked === items.length}
        mixed={ticked > 0 && ticked < items.length}
        onChange={() => onToggle(items.map((i) => i.path))}
      />
      {content}
    </label>
  );
}

function ItemRow({ item, ticked, onToggle }: { item: PickItem; ticked: boolean; onToggle: () => void }) {
  const { name, to, note, path } = item;
  return (
    <label className="flex h-full items-center gap-3 rounded-tile pr-3 pl-10 hover:bg-ink/5">
      <Checkbox checked={ticked} onChange={onToggle} />
      <span
        className={`grid min-w-0 flex-1 items-center gap-x-4 text-hint transition-opacity duration-300 ease-glide ${to ? "@xl:grid-cols-2" : ""} ${ticked ? "" : "opacity-60"}`}
      >
        <span className="flex min-w-0 items-center gap-3">
          <span className="truncate font-mono" title={path}>
            {name}
          </span>
          {to && note && <span className="shrink-0 text-muted">{note}</span>}
        </span>
        {to && (
          <span className="flex min-w-0 items-center gap-2 text-muted">
            <ArrowRight size={16} className="shrink-0" aria-label="goes to" />
            <span className="truncate font-mono" title={to}>
              {ticked ? to : "stays where it is"}
            </span>
          </span>
        )}
      </span>
      {!to && note && <span className="shrink-0 text-hint text-muted tabular-nums">{note}</span>}
    </label>
  );
}
