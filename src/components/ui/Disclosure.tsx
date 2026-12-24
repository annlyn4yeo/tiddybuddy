import { CaretRight } from "@phosphor-icons/react";
import { type ReactNode, useId, useState } from "react";

/** A line that opens to show more underneath. */
export function Disclosure({
  title,
  startOpen = false,
  children,
}: {
  title: ReactNode;
  startOpen?: boolean;
  children: ReactNode;
}) {
  const [open, setOpen] = useState(startOpen);
  const id = useId();
  return (
    <div>
      <button
        type="button"
        aria-expanded={open}
        aria-controls={id}
        onClick={() => setOpen(!open)}
        className="-mx-3 flex min-h-10 items-center gap-2 rounded-full px-3 text-left font-medium transition-colors duration-300 ease-glide hover:bg-ink/5"
      >
        <CaretRight
          size={16}
          weight="bold"
          aria-hidden
          className={`shrink-0 text-muted transition-transform duration-300 ease-glide ${open ? "rotate-90" : ""}`}
        />
        {title}
      </button>
      <div id={id}>{open && <div className="appear pt-2">{children}</div>}</div>
    </div>
  );
}
