import type { ReactNode } from "react";

/** The one main card on a screen: a plate sitting in a tray (DESIGN.md section 5). */
export function Tray({ label, children }: { label: string; children: ReactNode }) {
  return (
    <section aria-label={label} className="rounded-card bg-ink/5 p-1 shadow-tray">
      <div className="rounded-plate bg-card p-6">{children}</div>
    </section>
  );
}
