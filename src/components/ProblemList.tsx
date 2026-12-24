import { formatCount, relativeTo } from "../lib/format";
import type { FailedMove } from "../types/organize";
import { Disclosure } from "./ui/Disclosure";
import { VirtualList } from "./ui/VirtualList";

interface Props {
  /** Follows the count: "3 items couldn't be moved". */
  title: string;
  items: FailedMove[];
  root: string;
  /** Left alone on purpose: not a warning, so it's quiet and starts closed. */
  calm?: boolean;
}

/** Everything that was left alone or didn't work, each with its reason. Never hidden. */
export function ProblemList({ title, items, root, calm = false }: Props) {
  if (items.length === 0) return null;
  const heading = `${formatCount(items.length, "item")} ${title}`;
  return (
    <Disclosure startOpen={!calm} title={<span className={calm ? "" : "text-heads-up"}>{heading}</span>}>
      <VirtualList
        label={heading}
        rows={items}
        readOnly
        maxRows={7}
        keyOf={(item) => item.path}
        render={(item) => (
          <div className="flex h-full flex-col justify-center px-3 text-hint">
            <p className="truncate font-mono" title={item.path}>
              {relativeTo(root, item.path)}
            </p>
            <p className="truncate text-muted" title={item.reason}>
              {item.reason.charAt(0).toUpperCase() + item.reason.slice(1)}
            </p>
          </div>
        )}
      />
    </Disclosure>
  );
}
