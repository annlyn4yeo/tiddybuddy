import { Info } from "@phosphor-icons/react";
import { type ReactNode, useEffect, useRef, useState } from "react";
import icon from "./assets/icon.svg";
import { AboutDialog } from "./components/AboutDialog";
import { Button } from "./components/ui/Button";
import { Notice } from "./components/ui/Notice";
import { getAppInfo } from "./lib/commands";
import { UndoProvider } from "./lib/undo";
import { HistoryPage } from "./pages/HistoryPage";
import { ScanPage } from "./pages/ScanPage";
import type { AppInfo } from "./types/app";

const pages = { tidy: "Tidy", history: "History" };
type Page = keyof typeof pages;

export default function App() {
  const [info, setInfo] = useState<AppInfo | null>(null);
  const [page, setPage] = useState<Page>("tidy");
  const [seenInterrupted, setSeenInterrupted] = useState(false);
  const about = useRef<HTMLDialogElement>(null);
  const interrupted = seenInterrupted ? [] : (info?.interrupted ?? []);

  useEffect(() => {
    getAppInfo().then(setInfo).catch(console.error);
  }, []);

  return (
    <UndoProvider>
      <div className="grid h-full grid-rows-[auto_minmax(0,1fr)]">
        <div className="overflow-hidden [scrollbar-gutter:stable_both-edges]">
          <div className="mx-auto flex max-w-[944px] items-center gap-6 px-8 pt-6 pb-4">
            <p className="flex items-center gap-2 font-display text-heading font-semibold">
              <img src={icon} alt="" className="size-8" />
              tiddybuddy
            </p>
            <nav aria-label="Main" className="flex gap-1">
              {(Object.keys(pages) as Page[]).map((p) => (
                <button
                  key={p}
                  type="button"
                  aria-current={page === p ? "page" : undefined}
                  onClick={() => setPage(p)}
                  className="h-10 rounded-full px-4 font-medium text-muted hover:text-ink aria-[current=page]:bg-ink/8 aria-[current=page]:font-bold aria-[current=page]:text-ink"
                >
                  {pages[p]}
                </button>
              ))}
            </nav>
            <button
              type="button"
              aria-label="About tiddybuddy"
              title="About tiddybuddy"
              onClick={() => about.current?.showModal()}
              className="ml-auto grid size-10 place-items-center rounded-full text-muted hover:bg-ink/5 hover:text-ink"
            >
              <Info size={20} aria-hidden />
            </button>
          </div>
        </div>

        <main className="min-h-0">
          {/* Hidden, not removed, so a scan in progress or on screen survives a look at History. */}
          <PageArea hidden={page !== "tidy"}>
            {interrupted.length > 0 && (
              <div className="mb-8">
                <Notice
                  tone="heads-up"
                  title="tiddybuddy was stopped in the middle of something last time"
                  actions={
                    <>
                      <Button
                        onClick={() => {
                          setPage("history");
                          setSeenInterrupted(true);
                        }}
                      >
                        Open History
                      </Button>
                      <Button variant="quiet" onClick={() => setSeenInterrupted(true)}>
                        Dismiss
                      </Button>
                    </>
                  }
                >
                  <p>Nothing was lost. Everything it moved is in History, where you can undo it.</p>
                  <ul className="font-mono text-hint text-muted">
                    {interrupted.map((r) => (
                      <li key={r.runId} className="break-all">
                        {r.folder}
                      </li>
                    ))}
                  </ul>
                </Notice>
              </div>
            )}
            <ScanPage onOpen={() => setPage("tidy")} />
          </PageArea>
          {page === "history" && (
            <PageArea>
              <HistoryPage onTidy={() => setPage("tidy")} />
            </PageArea>
          )}
        </main>
      </div>
      <AboutDialog ref={about} info={info} />
    </UndoProvider>
  );
}

/** A page with its own scroll position. */
function PageArea({ hidden = false, children }: { hidden?: boolean; children: ReactNode }) {
  return (
    <div hidden={hidden} className="h-full overflow-y-auto [scrollbar-gutter:stable_both-edges]">
      <div className="mx-auto max-w-[944px] px-8 pt-6 pb-16">{children}</div>
    </div>
  );
}
