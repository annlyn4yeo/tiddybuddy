import type { Ref } from "react";
import icon from "../assets/icon.svg";
import type { AppInfo } from "../types/app";
import { Button } from "./ui/Button";

/** Version and where the undo log lives: for the curious, out of everyone else's way. */
export function AboutDialog({ info, ref }: { info: AppInfo | null; ref: Ref<HTMLDialogElement> }) {
  return (
    <dialog
      ref={ref}
      aria-labelledby="about-title"
      onClick={(e) => {
        if (e.target === e.currentTarget) e.currentTarget.close(); // a click outside the sheet
      }}
      className="sheet m-auto w-[min(480px,calc(100vw-48px))] rounded-card bg-card text-ink shadow-tray"
    >
      <div className="space-y-6 p-6">
        <div className="flex items-center gap-4">
          <img src={icon} alt="" className="size-16" />
          <div>
            <h2 id="about-title" className="font-display text-title font-semibold">
              tiddybuddy
            </h2>
            {info && <p className="text-hint text-muted">Version {info.version}</p>}
          </div>
        </div>
        <p>
          Free, with no account. Everything stays on this PC: nothing is uploaded. Files are never permanently deleted, only ever
          sent to the Recycle Bin.
        </p>
        {info && (
          <div className="space-y-1 text-hint">
            <p className="font-medium">Undo log ({info.operationCount.toLocaleString()} changes recorded)</p>
            <p className="font-mono break-all text-muted select-text">{info.dbPath}</p>
          </div>
        )}
        <form method="dialog">
          <Button type="submit">Close</Button>
        </form>
      </div>
    </dialog>
  );
}
