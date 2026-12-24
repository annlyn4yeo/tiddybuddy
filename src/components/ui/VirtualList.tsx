import { type ReactNode, useState } from "react";

interface Props<T> {
  rows: T[];
  keyOf: (row: T) => string;
  render: (row: T) => ReactNode;
  label: string;
  /** Rows visible before it scrolls. */
  maxRows?: number;
  /** Nothing inside can take the keyboard, so the list itself must (to scroll it). */
  readOnly?: boolean;
}

const ROW = 48; // px; every row is this tall
const EXTRA = 8; // rows drawn above and below what's visible

/** A list that only draws the rows on screen, so 20,000 files scroll as smoothly as 20. */
export function VirtualList<T>({ rows, keyOf, render, label, maxRows = 9, readOnly = false }: Props<T>) {
  const [scrollTop, setScrollTop] = useState(0);
  const first = Math.max(0, Math.floor(scrollTop / ROW) - EXTRA);
  const visible = rows.slice(first, first + maxRows + EXTRA * 2 + 1);
  return (
    <div
      className="@container overflow-y-auto overscroll-contain rounded-card bg-card p-2 focus-visible:-outline-offset-3"
      style={{ maxHeight: maxRows * ROW + 16 + ROW / 2 }} // half a row shows there's more
      onScroll={(e) => setScrollTop(e.currentTarget.scrollTop)}
      tabIndex={readOnly ? 0 : undefined}
      role={readOnly ? "region" : undefined}
      aria-label={readOnly ? label : undefined}
    >
      <ul className="relative" style={{ height: rows.length * ROW }} aria-label={label}>
        {visible.map((row, i) => (
          <li
            key={keyOf(row)}
            aria-setsize={rows.length}
            aria-posinset={first + i + 1}
            className="absolute inset-x-0 top-0"
            style={{ height: ROW, transform: `translateY(${(first + i) * ROW}px)` }}
          >
            {render(row)}
          </li>
        ))}
      </ul>
    </div>
  );
}
