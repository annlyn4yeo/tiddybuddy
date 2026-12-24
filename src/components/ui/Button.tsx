import type { Icon } from "@phosphor-icons/react";
import type { ButtonHTMLAttributes } from "react";

interface Props extends ButtonHTMLAttributes<HTMLButtonElement> {
  /** "primary" is the one Cobalt button on a screen. "quiet" has no outline. */
  variant?: "primary" | "ghost" | "quiet";
  icon?: Icon;
}

const base =
  "group inline-flex h-10 shrink-0 items-center rounded-full font-bold whitespace-nowrap transition-[transform,background-color] duration-300 ease-glide enabled:active:scale-[0.98] disabled:opacity-50";

const looks = {
  primary: "bg-cobalt text-on-cobalt shadow-press disabled:shadow-none",
  ghost: "text-ink inset-ring-[1.5px] inset-ring-line enabled:hover:bg-ink/5",
  quiet: "text-ink enabled:hover:bg-ink/5",
};

export function Button({ variant = "ghost", icon: Glyph, className = "", children, ...rest }: Props) {
  const primary = variant === "primary";
  const padding = primary && Glyph ? "gap-3 pl-5 pr-[5px]" : "gap-2 px-4";
  return (
    <button type="button" className={`${base} ${looks[variant]} ${padding} ${className}`} {...rest}>
      {Glyph && !primary && <Glyph size={18} aria-hidden />}
      {children}
      {Glyph && primary && (
        <span className="grid size-[30px] place-items-center rounded-full bg-lime text-fixed-ink transition-transform duration-300 ease-glide group-enabled:group-hover:translate-x-0.5 group-enabled:group-hover:-translate-y-0.5">
          <Glyph size={16} weight="bold" aria-hidden />
        </span>
      )}
    </button>
  );
}
