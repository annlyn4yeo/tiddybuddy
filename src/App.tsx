import { useEffect, useState } from "react";
import { HistoryPage } from "./pages/HistoryPage";
import { ScanPage } from "./pages/ScanPage";
import { getAppInfo } from "./lib/commands";
import type { AppInfo } from "./types/app";

export default function App() {
  const [info, setInfo] = useState<AppInfo | null>(null);
  const [page, setPage] = useState<"tidy" | "history">("tidy");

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
