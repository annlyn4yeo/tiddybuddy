import type { FolderSummary } from "../types/scan";
import { formatBytes, formatCount } from "../lib/format";

interface Props {
  summary: FolderSummary;
}

export function FolderSummaryCard({ summary }: Props) {
  return (
    <section className="rounded-xl border border-zinc-200 bg-white p-5 dark:border-zinc-800 dark:bg-zinc-900">
      <p className="truncate text-sm text-zinc-500 dark:text-zinc-400" title={summary.path}>
        {summary.path}
      </p>

      <dl className="mt-4 grid grid-cols-3 gap-4">
        <Stat label="Files" value={summary.fileCount.toLocaleString()} />
        <Stat label="Total size" value={formatBytes(summary.totalBytes)} />
        <Stat label="Subfolders" value={summary.folderCount.toLocaleString()} />
      </dl>

      <Details summary={summary} />
      <Notes summary={summary} />
    </section>
  );
}

// Plain on purpose: the visual design comes in the UI phase.
function Details({ summary }: Props) {
  const { categories, largestFiles, oldestModifiedMs, newestModifiedMs } = summary;
  if (categories.length === 0) return null;
  const date = (ms: number) => new Date(ms).toLocaleDateString();

  return (
    <div className="mt-5 space-y-4 border-t border-zinc-200 pt-4 text-sm dark:border-zinc-800">
      {oldestModifiedMs !== null && newestModifiedMs !== null && (
        <p>
          Dates: {date(oldestModifiedMs)} to {date(newestModifiedMs)}
        </p>
      )}
      <table className="w-full">
        <tbody>
          {categories.map((c) => (
            <tr key={c.category}>
              <td>{c.category}</td>
              <td className="text-right tabular-nums">{formatCount(c.fileCount, "file")}</td>
              <td className="text-right tabular-nums">{formatBytes(c.totalBytes)}</td>
            </tr>
          ))}
        </tbody>
      </table>
      <div>
        <p className="font-medium">Largest files</p>
        <ol className="mt-1 list-decimal space-y-0.5 pl-5">
          {largestFiles.map((f) => (
            <li key={f.path} className="break-all">
              {formatBytes(f.bytes)}: <span className="font-mono text-xs">{f.path}</span>
            </li>
          ))}
        </ol>
      </div>
    </div>
  );
}

function Stat({ label, value }: { label: string; value: string }) {
  return (
    <div>
      <dt className="text-xs font-medium text-zinc-500 dark:text-zinc-400">{label}</dt>
      <dd className="mt-1 text-2xl font-semibold tabular-nums">{value}</dd>
    </div>
  );
}

/** Extra facts worth knowing, only shown when they apply. */
function Notes({ summary }: Props) {
  const { cloudOnlyCount, unreadableCount, skippedFolders } = summary;
  if (cloudOnlyCount === 0 && unreadableCount === 0 && skippedFolders.length === 0) return null;

  return (
    <div className="mt-5 space-y-2 border-t border-zinc-200 pt-4 text-sm dark:border-zinc-800">
      {cloudOnlyCount > 0 && (
        <p>☁️ {formatCount(cloudOnlyCount, "file")} online-only in OneDrive (not downloaded).</p>
      )}
      {unreadableCount > 0 && <p>⚠️ {formatCount(unreadableCount, "item")} couldn't be read.</p>}
      {skippedFolders.length > 0 && (
        <details>
          <summary className="cursor-pointer select-none">
            🛡️ Skipped {formatCount(skippedFolders.length, "protected folder")}
          </summary>
          <ul className="mt-2 space-y-1 pl-5 text-zinc-600 dark:text-zinc-400">
            {skippedFolders.map((f) => (
              <li key={f.path} className="break-all">
                <span className="font-mono text-xs">{f.path}</span>: {f.reason}
              </li>
            ))}
          </ul>
        </details>
      )}
    </div>
  );
}
