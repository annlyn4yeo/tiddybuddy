import { CheckCircle, type Icon, Info, WarningCircle, X } from "@phosphor-icons/react";
import type { ReactNode } from "react";

export type Tone = "done" | "heads-up" | "problem" | "plain";

const tones: Record<Tone, { icon: Icon; color: string }> = {
  done: { icon: CheckCircle, color: "text-done" },
  "heads-up": { icon: WarningCircle, color: "text-heads-up" },
  problem: { icon: WarningCircle, color: "text-problem" },
  plain: { icon: Info, color: "text-muted" },
};

/** One line of status: an icon and words, never colour alone. */
export function StatusLine({ tone, icon, children }: { tone: Tone; icon?: Icon; children: ReactNode }) {
  const Glyph = icon ?? tones[tone].icon;
  return (
    <p className={`flex items-start gap-2 ${tones[tone].color}`}>
      <Glyph size={20} className="mt-px shrink-0" aria-hidden />
      <span className="min-w-0">{children}</span>
    </p>
  );
}

interface NoticeProps {
  tone: Tone;
  title: string;
  icon?: Icon;
  children?: ReactNode;
  actions?: ReactNode;
  /** Adds a close button in the corner. */
  onDismiss?: () => void;
}

/** Something the user should know, that stays until they deal with it. */
export function Notice({ tone, title, icon, children, actions, onDismiss }: NoticeProps) {
  const Glyph = icon ?? tones[tone].icon;
  return (
    <section role="alert" className="appear flex gap-3 rounded-card bg-card p-4">
      <Glyph size={24} className={`shrink-0 ${tones[tone].color}`} aria-hidden />
      <div className="min-w-0 flex-1 space-y-3">
        <div className="space-y-1">
          <h2 className={`font-bold ${tones[tone].color}`}>{title}</h2>
          {children}
        </div>
        {actions && <div className="flex flex-wrap gap-2">{actions}</div>}
      </div>
      {onDismiss && (
        // 40px to click, but the negative margin keeps it from making the notice any taller.
        <button
          type="button"
          aria-label="Dismiss"
          title="Dismiss"
          onClick={onDismiss}
          className="-m-2 grid size-10 shrink-0 place-items-center rounded-full text-muted hover:bg-ink/5 hover:text-ink"
        >
          <X size={20} aria-hidden />
        </button>
      )}
    </section>
  );
}
