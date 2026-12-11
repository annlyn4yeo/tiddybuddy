import { useEffect, useState } from "react";
import { HistoryPage } from "./pages/HistoryPage";
import { ScanPage } from "./pages/ScanPage";
import { getAppInfo } from "./lib/commands";
import type { AppInfo } from "./types/app";

export default function App() {
  const [info, setInfo] = useState<AppInfo | null>(null);
  const [page, setPage] = useState<"tidy" | "history">("tidy");
  const [seenInterrupted, setSeenInterrupted] = useState(false);
  const interrupted = seenInterrupted ? [] : (info?.interrupted ?? []);

  useEffect(() => {
    getAppInfo().then(setInfo).catch(console.error);
  }, []);

  return (
    <div className="flex min-h-screen flex-col">
      <nav className="mx-auto flex w-full max-w-3xl gap-2 px-6 pt-6 text-sm">
        {(["tidy", "history"] as const).map((p) => (
          <button
            key={p}
            type="button"
            aria-current={page === p ? "page" : undefined}
            onClick={() => setPage(p)}
            className="rounded-lg border border-zinc-300 px-3 py-1 aria-[current=page]:font-semibold dark:border-zinc-700"
          >
            {p === "tidy" ? "Tidy" : "History"}
          </button>
        ))}
      </nav>
      <main className="mx-auto w-full max-w-3xl flex-1 px-6 py-6">
        {interrupted.length > 0 && (
          <div role="alert" className="mb-6 space-y-2 rounded-lg border border-zinc-300 p-3 text-sm dark:border-zinc-700">
            <p className="font-medium">tiddybuddy was stopped in the middle of something last time.</p>
            <ul className="list-inside list-disc">
              {interrupted.map((r) => (
                <li key={r.runId} className="break-all">
                  {new Date(r.started).toLocaleString()}: {r.folder}
                </li>
              ))}
            </ul>
            <p>Nothing was lost. Everything it moved is in History, where you can undo it.</p>
            <div className="flex gap-2">
              <button
                type="button"
                className="rounded-lg border border-zinc-300 px-3 py-1 dark:border-zinc-700"
                onClick={() => {
                  setPage("history");
                  setSeenInterrupted(true);
                }}
              >
                Open History
              </button>
              <button
                type="button"
                className="rounded-lg border border-zinc-300 px-3 py-1 dark:border-zinc-700"
                onClick={() => setSeenInterrupted(true)}
              >
                OK
              </button>
            </div>
          </div>
        )}
        {/* Hidden, not removed, so a scan in progress or on screen survives a look at History. */}
        <div hidden={page !== "tidy"}>
          <ScanPage />
        </div>
        {page === "history" && <HistoryPage />}
      </main>
      <footer className="border-t border-zinc-200 px-6 py-3 text-xs text-zinc-500 dark:border-zinc-800 dark:text-zinc-400">
        {info ? (
          <span className="break-all">
            tiddybuddy v{info.version} · Undo log: {info.dbPath} ({info.operationCount} operations)
          </span>
        ) : (
          "tiddybuddy"
        )}
      </footer>
    </div>
  );
}
