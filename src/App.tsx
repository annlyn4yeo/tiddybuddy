import { useEffect, useState } from "react";
import { ScanPage } from "./pages/ScanPage";
import { getAppInfo } from "./lib/commands";
import type { AppInfo } from "./types/app";

export default function App() {
  const [info, setInfo] = useState<AppInfo | null>(null);

  useEffect(() => {
    getAppInfo().then(setInfo).catch(console.error);
  }, []);

  return (
    <div className="flex min-h-screen flex-col">
      <main className="mx-auto w-full max-w-3xl flex-1 px-6 py-10">
        <ScanPage />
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
