import { CloudSlash, ListMagnifyingGlass, ShieldCheck, Stop, WarningCircle } from "@phosphor-icons/react";
import { type ReactNode, useState } from "react";
import { formatBytes, formatCount, formatDate, relativeTo } from "../lib/format";
import { typeColor } from "../lib/typeColors";
import type { CategoryTotal, FolderSummary } from "../types/scan";
import { ProblemList } from "./ProblemList";
import { Button } from "./ui/Button";
import { Disclosure } from "./ui/Disclosure";
import { StatusLine } from "./ui/Notice";
import { Count } from "./ui/Progress";
import { Tray } from "./ui/Tray";
import { VirtualList } from "./ui/VirtualList";

/** What's in the folder, and the one next step. */
export function FolderSummaryCard({ summary, onPlan }: { summary: FolderSummary; onPlan: () => void }) {
  const { categories, oldestModifiedMs, newestModifiedMs, fileCount } = summary;
  const [oldest, newest] = [oldestModifiedMs, newestModifiedMs].map((ms) => (ms === null ? null : formatDate(new Date(ms))));
  return (
    <Tray label="What's in this folder">
      <div className="space-y-6">
        <Stats
          files={<Count value={fileCount} />}
          size={formatBytes(summary.totalBytes)}
          folders={<Count value={summary.folderCount} />}
        />
        {categories.length > 0 && <TypeBar categories={categories} total={fileCount} />}
        <Notes summary={summary} />
        {fileCount === 0 && summary.folderCount === 0 ? (
          <p className="border-t border-line pt-6 text-muted">
            This folder is empty, so there's nothing to tidy. Pick another one with "Change folder".
          </p>
        ) : (
          <div className="flex flex-wrap items-center justify-between gap-4 border-t border-line pt-6">
            <p className="max-w-[46ch] text-hint text-muted">
              {oldest && newest && (
                <>
                  {oldest === newest ? `Last changed ${oldest}.` : `Files last changed between ${oldest} and ${newest}.`}
                  <br />
                </>
              )}
              You'll see where everything would go before anything moves.
            </p>
            <Button variant="primary" icon={ListMagnifyingGlass} onClick={onPlan}>
              See the plan
            </Button>
          </div>
        )}
      </div>
    </Tray>
  );
}

/** The same card while the scan is still counting, so the result lands in place. */
export function ScanningCard({ filesScanned, onStop }: { filesScanned: number; onStop: () => void }) {
  const blank = <span className="block h-8 w-24 rounded-box bg-ink/10" aria-hidden />;
  return (
    <Tray label="Looking through this folder">
      <div className="space-y-6">
        <Stats files={<Count value={filesScanned} />} size={blank} folders={blank} />
        <div className="h-8 rounded-box bg-ink/10" aria-hidden />
        <div className="flex flex-wrap items-center justify-between gap-4 border-t border-line pt-6">
          <p role="status" className="text-hint text-muted">
            Looking through the folder. Nothing is being changed.
          </p>
          <Button icon={Stop} onClick={onStop}>
            Stop
          </Button>
        </div>
      </div>
    </Tray>
  );
}

function Stats({ files, size, folders }: { files: ReactNode; size: ReactNode; folders: ReactNode }) {
  const stats: [string, ReactNode][] = [
    ["Files", files],
    ["Total size", size],
    ["Subfolders", folders],
  ];
  return (
    <dl className="grid grid-cols-3 gap-4">
      {stats.map(([label, value]) => (
        <div key={label} className="flex flex-col-reverse justify-end gap-1">
          <dt className="text-hint text-muted">{label}</dt>
          <dd className="flex h-10 items-center font-display text-figure font-semibold whitespace-nowrap tabular-nums">
            {value}
          </dd>
        </div>
      ))}
    </dl>
  );
}

/** One piece per file type, as wide as its share of the files. Pointing at a type picks it out in both places. */
function TypeBar({ categories, total }: { categories: CategoryTotal[]; total: number }) {
  const [active, setActive] = useState<string | null>(null);
  const sorted = [...categories].sort((a, b) => b.fileCount - a.fileCount);
  const fade = (category: string) =>
    `transition-opacity duration-300 ease-glide ${active !== null && active !== category ? "opacity-30" : ""}`;
  return (
    <div className="space-y-4" onPointerLeave={() => setActive(null)}>
      <div className="flex h-8 gap-1" aria-hidden>
        {sorted.map((c) => (
          <div
            key={c.category}
            className={`min-w-2 ${fade(c.category)}`}
            style={{ flex: `${c.fileCount / total} 1 0` }}
            onPointerEnter={() => setActive(c.category)}
          >
            <div className="bar-piece h-full rounded-box" style={{ background: typeColor(c.category) }} />
          </div>
        ))}
      </div>
      <ul className="grid grid-cols-[repeat(auto-fill,minmax(232px,1fr))] gap-x-8 gap-y-1">
        {sorted.map((c) => (
          <li
            key={c.category}
            onPointerEnter={() => setActive(c.category)}
            className={`flex items-center gap-2 py-1 ${fade(c.category)}`}
          >
            <span className="size-3 shrink-0 rounded-full" style={{ background: typeColor(c.category) }} aria-hidden />
            <span className="font-medium">{c.category}</span>
            <span className="ml-auto text-hint text-muted tabular-nums">{formatCount(c.fileCount, "file")}</span>
            <span className="w-16 text-right text-hint text-muted tabular-nums">{formatBytes(c.totalBytes)}</span>
          </li>
        ))}
      </ul>
    </div>
  );
}

/** Extra facts worth knowing, only shown when they apply. */
function Notes({ summary }: { summary: FolderSummary }) {
  const { cloudOnlyCount, unreadableCount, skippedFolders } = summary;
  if (cloudOnlyCount === 0 && unreadableCount === 0 && skippedFolders.length === 0) return null;
  return (
    <div className="space-y-2 text-hint">
      {cloudOnlyCount > 0 && (
        <StatusLine tone="heads-up" icon={CloudSlash}>
          {formatCount(cloudOnlyCount, "file is", "files are")} online-only in OneDrive. Not downloaded, and won't be moved.
        </StatusLine>
      )}
      {unreadableCount > 0 && (
        <StatusLine tone="heads-up" icon={WarningCircle}>
          {formatCount(unreadableCount, "item")} couldn't be read.
        </StatusLine>
      )}
      {skippedFolders.length > 0 && (
        <StatusLine tone="heads-up" icon={ShieldCheck}>
          {formatCount(skippedFolders.length, "protected folder")} skipped. tiddybuddy never touches{" "}
          {skippedFolders.length === 1 ? "it" : "them"}.
        </StatusLine>
      )}
    </div>
  );
}

/** The long lists behind the summary: biggest files, and protected folders with their reasons. */
export function FolderDetails({ summary }: { summary: FolderSummary }) {
  const { largestFiles, skippedFolders, path } = summary;
  return (
    <div className="space-y-2">
      {largestFiles.length > 0 && (
        <Disclosure title="Biggest files">
          <VirtualList
            label="Biggest files"
            rows={largestFiles}
            readOnly
            maxRows={10}
            keyOf={(f) => f.path}
            render={(f) => (
              <div className="flex h-full items-center gap-4 px-3 text-hint">
                <span className="min-w-0 flex-1 truncate font-mono" title={f.path}>
                  {relativeTo(path, f.path)}
                </span>
                <span className="shrink-0 text-muted tabular-nums">{formatBytes(f.bytes)}</span>
              </div>
            )}
          />
        </Disclosure>
      )}
      <ProblemList title="protected" items={skippedFolders} root={path} calm />
    </div>
  );
}
