import { useEffect, useRef, useState } from "react";
import type { Progress, RunResult } from "../types/organize";
import { toAppError } from "./commands";

/** A finished run that can still be undone. */
export interface TidyRun {
  runId: string;
  /** "tidy" (moved into folders), "duplicates" or "junk" (sent to the Recycle Bin). */
  kind: string;
  folder: string;
  moved: number;
}

/** What every task screen (tidy, duplicates, junk) gets from the page. */
export interface TaskProps {
  folder: string;
  /** Files changed: hands the run over, so its Undo outlives this screen. */
  onRun: (run: TidyRun) => void;
  /** True while files are being changed. */
  onWorking: (working: boolean) => void;
  /** Leave the task, back to the folder's summary. */
  onClose: () => void;
}

export type TaskStep = "finding" | "preview" | "applying" | "done" | "error";

interface Options<P> extends TaskProps {
  kind: string;
  /** Works out the plan. Changes nothing. */
  find: (folder: string) => Promise<P>;
  /** Paths that start unticked. */
  startUnticked?: (plan: P) => string[];
  /** Carries out the ticked part of the plan. */
  apply: (folder: string, approved: string[], onProgress: (p: Progress) => void) => Promise<RunResult>;
}

/** The steps tidy, duplicates and junk share: find, preview with ticks, apply, done. */
export function useTask<P extends { root: string }>(options: Options<P>) {
  const { folder, kind, find, startUnticked, apply, onRun, onWorking, onClose } = options;
  const [step, setStep] = useState<TaskStep>("finding");
  const [plan, setPlan] = useState<P | null>(null);
  const [unticked, setUnticked] = useState<ReadonlySet<string>>(new Set());
  const [progress, setProgress] = useState<Progress | null>(null);
  const [result, setResult] = useState<RunResult | null>(null);
  const [error, setError] = useState("");
  const started = useRef(false);

  async function start() {
    setStep("finding");
    try {
      const found = await find(folder);
      setPlan(found);
      setUnticked(new Set(startUnticked?.(found)));
      setStep("preview");
    } catch (err) {
      const { kind: problem, message } = toAppError(err);
      if (problem === "cancelled") return onClose(); // the user pressed Stop
      setError(message);
      setStep("error");
    }
  }

  useEffect(() => {
    if (started.current) return; // React runs effects twice in development
    started.current = true;
    void start();
  }, []);

  async function confirm(approved: string[]) {
    if (!plan || step !== "preview") return;
    setStep("applying");
    setProgress(null);
    onWorking(true);
    try {
      const outcome = await apply(plan.root, approved, setProgress);
      setResult(outcome);
      setStep("done");
      if (outcome.moved > 0) onRun({ runId: outcome.runId, kind, folder: plan.root, moved: outcome.moved });
    } catch (err) {
      setError(toAppError(err).message);
      setStep("error");
    } finally {
      onWorking(false);
    }
  }

  /** Tick all of these, or untick them all if they already are. */
  function toggle(paths: string[]) {
    const next = new Set(unticked);
    const allTicked = paths.every((p) => !next.has(p));
    for (const p of paths) {
      if (allTicked) next.add(p);
      else next.delete(p);
    }
    setUnticked(next);
  }

  return { step, plan, unticked, progress, result, error, start, confirm, toggle };
}
