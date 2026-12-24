import { createContext, type ReactNode, useContext, useRef, useState } from "react";
import type { Progress, UndoResult } from "../types/organize";
import { toAppError, undoRun } from "./commands";

/** `restored`: items put back so far, over every attempt ("Try again" only gets the rest). */
export type UndoState = { restored: number } & (
  | { step: "ready" }
  | { step: "busy"; progress: Progress | null }
  | { step: "undone"; failed: UndoResult["failed"] }
  | { step: "error"; message: string }
);

interface UndoStore {
  states: Record<string, UndoState>;
  undo: (runId: string) => Promise<void>;
}

const UndoContext = createContext<UndoStore | null>(null);

/**
 * Where every Undo in the app stands, by run id. Kept in one place so the Tidy
 * and History screens always agree, and a result isn't lost by switching screens.
 */
export function UndoProvider({ children }: { children: ReactNode }) {
  const [states, setStates] = useState<Record<string, UndoState>>({});
  const running = useRef(new Set<string>());

  async function undo(runId: string) {
    if (running.current.has(runId)) return; // a double click
    running.current.add(runId);
    const restored = states[runId]?.restored ?? 0;
    const set = (state: UndoState) => setStates((all) => ({ ...all, [runId]: state }));
    set({ step: "busy", restored, progress: null });
    try {
      const result = await undoRun(runId, (progress) => set({ step: "busy", restored, progress }));
      set({ step: "undone", restored: restored + result.restored, failed: result.failed });
    } catch (err) {
      set({ step: "error", restored, message: toAppError(err).message });
    } finally {
      running.current.delete(runId);
    }
  }

  return <UndoContext value={{ states, undo }}>{children}</UndoContext>;
}

/** Items put back since the app started, by any Undo. Changes whenever files went back. */
export function useTotalRestored(): number {
  return Object.values(useStore().states).reduce((sum, s) => sum + s.restored, 0);
}

function useStore(): UndoStore {
  const store = useContext(UndoContext);
  if (!store) throw new Error("Undo needs an UndoProvider around it");
  return store;
}

/** Undo for one run. Undoing again is safe: it only retries what didn't go back. */
export function useUndo(runId: string | undefined): { state: UndoState; undo: () => void } {
  const store = useStore();
  return {
    state: (runId !== undefined && store.states[runId]) || { step: "ready", restored: 0 },
    undo: () => {
      if (runId !== undefined) void store.undo(runId);
    },
  };
}
