import { useEffect, useRef, useState } from "react";
import type { Progress } from "../../types/organize";

/** A number that glides to its new value instead of jumping. */
export function Count({ value }: { value: number }) {
  const [shown, setShown] = useState(value);
  const current = useRef(value);

  useEffect(() => {
    const from = current.current;
    const start = performance.now();
    const still = window.matchMedia("(prefers-reduced-motion: reduce)").matches;
    let frame = requestAnimationFrame(function step(now) {
      const t = still ? 1 : Math.min(1, Math.max(0, now - start) / 300);
      current.current = Math.round(from + (value - from) * (1 - (1 - t) ** 3));
      setShown(current.current);
      if (t < 1) frame = requestAnimationFrame(step);
    });
    return () => cancelAnimationFrame(frame);
  }, [value]);

  return <>{shown.toLocaleString()}</>;
}

/** What's happening, in words, with a real count when there is one. */
export function Working({ message, progress }: { message: string; progress?: Progress | null }) {
  return (
    <div className="space-y-3">
      <p role="status" className="text-heading font-bold">
        {message}
      </p>
      {progress && progress.total > 0 ? (
        <>
          <div className="h-2 overflow-hidden rounded-full bg-ink/10" aria-hidden>
            <div
              className="h-full origin-left rounded-full bg-ink transition-transform duration-300 ease-glide"
              style={{ transform: `scaleX(${progress.done / progress.total})` }}
            />
          </div>
          <p className="text-hint text-muted tabular-nums">
            <Count value={progress.done} /> of {progress.total.toLocaleString()}
          </p>
        </>
      ) : (
        <p className="text-hint text-muted">Big folders can take a little while.</p>
      )}
    </div>
  );
}
