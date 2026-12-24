import { Check, Minus } from "@phosphor-icons/react";

interface Props {
  checked: boolean;
  /** Some, but not all, of a group. */
  mixed?: boolean;
  onChange: () => void;
  /** Only needed when no <label> wraps the box. */
  label?: string;
}

/** A real checkbox, drawn in Ink so it never competes with the Cobalt button. */
export function Checkbox({ checked, mixed = false, onChange, label }: Props) {
  const filled = checked || mixed;
  const Mark = mixed ? Minus : Check;
  return (
    <span className="relative grid size-[18px] shrink-0 place-items-center">
      <input
        type="checkbox"
        aria-label={label}
        checked={checked}
        ref={(el) => {
          if (el) el.indeterminate = mixed; // can only be set from code, not as an attribute
        }}
        onChange={onChange}
        className="absolute inset-0 cursor-pointer appearance-none rounded-box bg-card inset-ring-[1.5px] inset-ring-muted checked:bg-ink checked:inset-ring-ink indeterminate:bg-ink indeterminate:inset-ring-ink"
      />
      {filled && <Mark size={12} weight="bold" className="pointer-events-none relative text-paper" aria-hidden />}
    </span>
  );
}
