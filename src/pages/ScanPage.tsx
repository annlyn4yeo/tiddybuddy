import { ArrowsClockwise, Broom, Copy, FolderOpen, type Icon, ShieldCheck } from "@phosphor-icons/react";
import { useEffect, useRef, useState } from "react";
import { DuplicatesPanel } from "../components/DuplicatesPanel";
import { FolderDetails, FolderSummaryCard, ScanningCard } from "../components/FolderSummaryCard";
import { JunkPanel } from "../components/JunkPanel";
import { OrganizePanel } from "../components/OrganizePanel";
import { RunRow } from "../components/RunRow";
import { Button } from "../components/ui/Button";
import { Folder } from "../components/ui/Folder";
import { Notice } from "../components/ui/Notice";
import {
  cancelFindDuplicates,
  cancelScan,
  desktopDir,
  downloadDir,
  folderToOpen,
  onOpenFolder,
  pickFolder,
  scanFolder,
  toAppError,
} from "../lib/commands";
import { folderName } from "../lib/format";
import { typeColor } from "../lib/typeColors";
import { useTotalRestored, useUndo } from "../lib/undo";
import type { TaskProps, TidyRun } from "../lib/useTask";
import type { AppError } from "../types/app";
import type { FolderSummary } from "../types/scan";

type ScanState =
  | { status: "idle" }
  | { status: "scanning"; path: string; filesScanned: number }
  | { status: "done"; summary: FolderSummary }
  | { status: "error"; error: AppError };

const tasks = { tidy: OrganizePanel, duplicates: DuplicatesPanel, junk: JunkPanel };

/** `onOpen`: a notification was clicked, so this page should be the one on screen. */
export function ScanPage({ onOpen }: { onOpen: () => void }) {
  const [state, setState] = useState<ScanState>({ status: "idle" });
  const [task, setTask] = useState<keyof typeof tasks | null>(null);
  const [working, setWorking] = useState(false);
  // Kept here, outside the scan results, so a new scan doesn't lose the Undo button.
  const [lastRun, setLastRun] = useState<TidyRun | null>(null);
  const undoStep = useUndo(lastRun?.runId).state.step;
  const restored = useTotalRestored();

  /** `getPath` resolves to the folder to scan, or null if the user cancelled. `next`: what to open after the scan. */
  async function scan(getPath: () => Promise<string | null>, next: keyof typeof tasks | null = null) {
    let path: string | null;
    try {
      path = await getPath();
    } catch (err) {
      setState({ status: "error", error: toAppError(err) });
      return;
    }
    if (!path) return; // user cancelled the picker

    setTask(null);
    setState({ status: "scanning", path, filesScanned: 0 });
    try {
      const summary = await scanFolder(path, (filesScanned) =>
        setState((s) => (s.status === "scanning" ? { ...s, filesScanned } : s)),
      );
      setState({ status: "done", summary });
      setTask(next);
    } catch (err) {
      const error = toAppError(err);
      setState(error.kind === "cancelled" ? { status: "idle" } : { status: "error", error });
    }
  }

  /** Count again after files changed, without disturbing what's on screen. */
  async function refresh(path: string) {
    try {
      const summary = await scanFolder(path, () => {});
      setState((s) => (s.status === "done" && s.summary.path === path ? { status: "done", summary } : s));
    } catch {
      // The numbers stay as they were. "Scan again" is right there and does show errors.
    }
  }

  const scannedPath = state.status === "done" ? state.summary.path : null;
  useEffect(() => {
    if (restored > 0 && scannedPath) void refresh(scannedPath); // any Undo, also one pressed in History
  }, [restored]);

  const busy = state.status === "scanning" || working || undoStep === "busy";
  const busyNow = useRef(busy);
  busyNow.current = busy;

  // A clicked notification: go straight to that folder's plan. Never interrupts work in progress.
  useEffect(() => {
    async function openWaiting() {
      const folder = await folderToOpen();
      if (!folder || busyNow.current) return;
      onOpen();
      await scan(async () => folder, "tidy");
    }
    const open = () => void openWaiting().catch(console.error);
    open(); // the click may have opened this window
    return onOpenFolder(open);
  }, []);

  if (state.status === "idle" || state.status === "error") {
    return (
      <div className="space-y-8">
        {state.status === "error" && <ScanError error={state.error} onDismiss={() => setState({ status: "idle" })} />}
        {lastRun && <LastRun run={lastRun} onDismiss={() => setLastRun(null)} />}
        <Start onScan={scan} />
      </div>
    );
  }

  const path = state.status === "scanning" ? state.path : state.summary.path;
  const Task = task && tasks[task];
  const taskProps: TaskProps = {
    folder: path,
    onRun: (run) => {
      setLastRun(run);
      void refresh(path);
    },
    onWorking: setWorking,
    onClose: () => setTask(null),
  };

  return (
    <div className="space-y-8">
      <header className="flex flex-wrap items-start justify-between gap-4">
        <div className="min-w-0 flex-1 basis-64">
          <h1 className="truncate pb-1 font-display text-title font-semibold" title={folderName(path)}>
            {folderName(path)}
          </h1>
          <p className="font-mono text-hint break-all text-muted">{path}</p>
        </div>
        <div className="flex gap-2">
          {!task && (
            <Button variant="quiet" icon={ArrowsClockwise} disabled={busy} onClick={() => scan(async () => path)}>
              Scan again
            </Button>
          )}
          <Button
            icon={FolderOpen}
            disabled={busy}
            onClick={() => {
              if (task === "duplicates") void cancelFindDuplicates(); // or it keeps reading files
              setTask(null);
              setState({ status: "idle" });
            }}
          >
            Change folder
          </Button>
        </div>
      </header>

      {state.status === "scanning" && <ScanningCard filesScanned={state.filesScanned} onStop={cancelScan} />}
      {state.status === "done" && Task && <Task key={`${task} ${path}`} {...taskProps} />}
      {state.status === "done" && !Task && (
        <>
          {lastRun && <LastRun run={lastRun} onDismiss={() => setLastRun(null)} />}
          <FolderSummaryCard summary={state.summary} onPlan={() => setTask("tidy")} />
          {state.summary.fileCount + state.summary.folderCount > 0 && (
            <section className="space-y-2">
              <h2 className="text-heading font-bold">Other chores</h2>
              <Chore
                icon={Copy}
                title="Duplicates"
                action="Find duplicates"
                disabled={busy}
                onStart={() => setTask("duplicates")}
              >
                Files with exactly the same content, whatever they're called.
              </Chore>
              <Chore icon={Broom} title="Junk" action="Find junk" disabled={busy} onStart={() => setTask("junk")}>
                Half-finished downloads, old temporary files and empty folders.
              </Chore>
            </section>
          )}
          <FolderDetails summary={state.summary} />
        </>
      )}
    </div>
  );
}

/** First screen: the two folders that are usually a mess, or any other. */
function Start({ onScan }: { onScan: (getPath: () => Promise<string | null>) => void }) {
  return (
    <div className="space-y-8">
      <header className="space-y-2">
        <h1 className="font-display text-title font-semibold">Which folder needs tidying?</h1>
        <p className="max-w-[58ch] text-muted">tiddybuddy looks first, then shows you a plan. Nothing moves until you say so.</p>
      </header>
      <div className="grid gap-4 sm:grid-cols-2">
        <QuickPick name="Downloads" getPath={downloadDir} types={["Images", "Installers", "Documents"]} onScan={onScan} />
        <QuickPick name="Desktop" getPath={desktopDir} types={["Presentations", "Spreadsheets", "Archives"]} onScan={onScan} />
      </div>
      <div className="flex flex-wrap items-center justify-between gap-4">
        <div>
          <p className="font-bold">Somewhere else?</p>
          <p className="text-muted">Pick any folder on this PC.</p>
        </div>
        <Button variant="primary" icon={FolderOpen} onClick={() => onScan(pickFolder)}>
          Choose folder
        </Button>
      </div>
      <p className="flex items-start gap-2 border-t border-line pt-6 text-hint text-muted">
        <ShieldCheck size={20} className="shrink-0" aria-hidden />
        Windows, your programs and code projects are off limits. tiddybuddy never touches them.
      </p>
    </div>
  );
}

function QuickPick(props: {
  name: string;
  getPath: () => Promise<string>;
  types: string[];
  onScan: (getPath: () => Promise<string | null>) => void;
}) {
  const { name, getPath, types, onScan } = props;
  const [path, setPath] = useState("");
  useEffect(() => {
    getPath().then(setPath, () => {}); // only to show it; pressing the button asks again and reports a problem
  }, []);
  return (
    <button
      type="button"
      onClick={() => onScan(getPath)}
      className="opens-folder relative h-52 overflow-hidden rounded-card bg-card p-6 text-left transition-transform duration-300 ease-glide active:scale-[0.98]"
    >
      <span className="flex h-full min-w-0 flex-col">
        <span className="text-heading font-bold">{name}</span>
        <span className="truncate font-mono text-hint text-muted" title={path}>
          {path || "\u00a0"}
        </span>
      </span>
      {/* Bigger than the card on purpose: it sits in it, like a folder in a drawer. */}
      <span className="absolute right-6 -bottom-16">
        <Folder size="xl" open sheets={types.map(typeColor)} />
      </span>
    </button>
  );
}

function Chore(props: { icon: Icon; title: string; action: string; disabled: boolean; onStart: () => void; children: string }) {
  const { icon: Glyph, title, action, disabled, onStart, children } = props;
  return (
    <div className="flex flex-wrap items-center gap-4 py-2">
      <span className="grid size-10 shrink-0 place-items-center rounded-tile bg-ink/5">
        <Glyph size={20} aria-hidden />
      </span>
      <div className="min-w-0 flex-1 basis-64">
        <h3 className="font-bold">{title}</h3>
        <p className="text-muted">{children}</p>
      </div>
      <Button onClick={onStart} disabled={disabled}>
        {action}
      </Button>
    </div>
  );
}

function LastRun({ run, onDismiss }: { run: TidyRun; onDismiss: () => void }) {
  return (
    <section aria-label="Your last change" className="appear rounded-card bg-card p-4">
      <RunRow run={run} onDismiss={onDismiss} />
    </section>
  );
}

function ScanError({ error, onDismiss }: { error: AppError; onDismiss: () => void }) {
  const blocked = error.kind === "blocked";
  return (
    <Notice
      tone={blocked ? "heads-up" : "problem"}
      icon={blocked ? ShieldCheck : undefined}
      title={blocked ? "This folder is protected" : "Couldn't look through this folder"}
      onDismiss={onDismiss}
    >
      <p>{error.message}</p>
      <p className="text-muted">Pick another folder below.</p>
    </Notice>
  );
}
