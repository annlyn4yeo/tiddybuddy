// A pretend backend, so the screens can be looked at in a normal browser
// (`npm run dev`, then http://localhost:1420). Never part of the real app: main.tsx
// loads it only in development, and only when Tauri isn't there. Touches no files.
//
// Scenarios: add ?scene=... to the address.
//   big (20,000 files) · empty (nothing to do, no history) · blocked · fail (planning fails)
//   interrupted (stopped mid-run last time) · slow (every step takes 60 s)
//   nudge (opened by clicking a "files to tidy" notification)

import { mockIPC } from "@tauri-apps/api/mocks";
import type { DuplicatePlan } from "../types/duplicates";
import type { JunkPlan } from "../types/junk";
import type { OrganizePlan, PlannedMove, RunSummary } from "../types/organize";
import type { FolderSummary } from "../types/scan";

const scene = new URLSearchParams(location.search).get("scene");
const wait = (ms: number) => new Promise((r) => setTimeout(r, scene === "slow" ? 60_000 : ms));
let clicked = scene === "nudge" ? "C:\\Users\\sam\\Downloads" : null;
type Send = { onmessage: (message: unknown) => void };

const root = "C:\\Users\\sam\\Downloads";
const at = (rel: string) => `${root}\\${rel}`;
const move = (name: string, category: string, dest = `${category}\\${name}`, isFolder = false): PlannedMove => ({
  source: at(name),
  dest: at(dest),
  category,
  isFolder,
});

const moves: PlannedMove[] =
  scene === "empty"
    ? []
    : scene === "big"
      ? Array.from({ length: 20_000 }, (_, i) => move(`IMG_${i}.jpg`, i % 3 ? "Images" : "Documents"))
      : [
          move("IMG_2041.jpg", "Images", "Images\\2023\\04 April\\IMG_2041.jpg"),
          move("IMG_2042.jpg", "Images", "Images\\2023\\04 April\\IMG_2042.jpg"),
          move(
            "Screenshot 2026-11-02 at 14.31.07 with a very long name that keeps going (final) (2).png",
            "Images",
            "Images\\2026\\11 November\\Screenshot 2026-11-02 at 14.31.07 with a very long name that keeps going (final) (2).png",
          ),
          move("Bali trip", "Images", "Images\\Bali trip", true),
          move("setup (3).exe", "Installers"),
          move("ChromeSetup.exe", "Installers"),
          move("Old installers", "Installers", "Installers\\Old installers", true),
          move("taxes_FINAL_v2.pdf", "Documents"),
          move("CV new new.docx", "Documents"),
          move("invoice (1).pdf", "Documents"),
          move("notes.txt", "Documents"),
          move("trailer.mp4", "Videos"),
          move("song.mp3", "Audio"),
          move("budget.xlsx", "Spreadsheets"),
          move("pitch deck.pptx", "Presentations"),
          move("photos.zip", "Archives"),
          move("backup.tar.gz", "Archives"),
          move("script.py", "Code"),
        ];

const plan: OrganizePlan = {
  root,
  moves,
  skipped: [
    { path: at("PortableTool"), reason: "looks like a program" },
    { path: at("Mixed stuff"), reason: "mixed contents (open it to tidy it on its own)" },
    { path: at("Saved page.html"), reason: "part of a saved web page" },
    { path: at("Old projects"), reason: "contains a code project or protected folder" },
    { path: at("random.xyz"), reason: "unknown type" },
    { path: at("holiday-video.mov"), reason: "online-only in OneDrive (moving it could download it)" },
  ],
};

const cat = (category: string, fileCount: number, totalBytes: number) => ({ category, fileCount, totalBytes });
const summary: FolderSummary = {
  path: root,
  ...(scene === "empty"
    ? {
        fileCount: 0,
        folderCount: 0,
        totalBytes: 0,
        categories: [],
        largestFiles: [],
        oldestModifiedMs: null,
        newestModifiedMs: null,
      }
    : {
        fileCount: scene === "big" ? 20_000 : 412,
        folderCount: 28,
        totalBytes: 9_812_345_678,
        categories:
          scene === "big"
            ? [cat("Images", 13_333, 8e9), cat("Documents", 6_667, 1.8e9)]
            : [
                cat("Videos", 14, 6.1e9),
                cat("Images", 214, 1.9e9),
                cat("Installers", 31, 1.2e9),
                cat("Documents", 96, 3.1e8),
                cat("Archives", 12, 2.2e8),
                cat("Audio", 18, 9.1e7),
                cat("Spreadsheets", 9, 2.1e6),
                cat("Presentations", 5, 3.4e7),
                cat("Code", 6, 41_000),
                cat("Other", 7, 9_100),
              ],
        largestFiles: [
          ["trailer.mp4", 2.4e9],
          ["Bali trip\\drone.mov", 1.8e9],
          ["setup (3).exe", 7.1e8],
        ].map(([p, bytes]) => ({ path: at(p as string), bytes: bytes as number })),
        oldestModifiedMs: Date.UTC(2019, 2, 3),
        newestModifiedMs: Date.now(),
      }),
  cloudOnlyCount: scene === "empty" ? 0 : 3,
  unreadableCount: 0,
  skippedFolders: scene === "empty" ? [] : [{ path: at("Old projects\\site"), reason: "code project (contains .git)" }],
};

const duplicates: DuplicatePlan = {
  root,
  groups:
    scene === "empty"
      ? []
      : [
          { size: 4.2e8, keep: at("Bali trip\\drone.mov"), extras: [at("drone (1).mov"), at("drone (2).mov")] },
          { size: 2.1e6, keep: at("taxes_FINAL_v2.pdf"), extras: [at("taxes_FINAL_v2 (1).pdf")] },
        ],
};
const junk: JunkPlan = {
  root,
  items:
    scene === "empty"
      ? []
      : [
          { path: at("movie.mkv.crdownload"), kind: "half-finished download", size: 1.3e9 },
          { path: at("iso.part"), kind: "half-finished download", size: 6.4e7 },
          { path: at("~install.tmp"), kind: "temporary file", size: 12_000 },
          { path: at("New folder"), kind: "empty folder", size: 0 },
          { path: at("New folder (2)"), kind: "empty folder", size: 0 },
        ],
};

const ago = (hours: number) => new Date(Date.now() - hours * 3_600_000).toISOString();
let runs: RunSummary[] =
  scene === "empty"
    ? []
    : [
        { runId: "a", kind: "tidy", folder: root, started: ago(1), moved: 19, putBack: 0 },
        { runId: "b", kind: "duplicates", folder: "C:\\Users\\sam\\Pictures", started: ago(26), moved: 3, putBack: 0 },
        { runId: "c", kind: "junk", folder: "C:\\Users\\sam\\Desktop", started: ago(27), moved: 1, putBack: 0 },
        { runId: "d", kind: "tidy", folder: "C:\\Users\\sam\\Desktop", started: ago(400), moved: 0, putBack: 42 },
      ];

async function tick(channel: Send, total: number) {
  for (let i = 0; i <= 10; i++) {
    channel.onmessage({ done: Math.round((total * i) / 10), total });
    await wait(90);
  }
}
function finish(kind: string, approved: string[], failed: { path: string; reason: string }[]) {
  const run = {
    runId: `run-${Date.now()}`,
    kind,
    folder: root,
    started: new Date().toISOString(),
    moved: approved.length - failed.length,
    putBack: 0,
  };
  runs = [run, ...runs];
  return { runId: run.runId, moved: run.moved, failed };
}

let stopFinding = () => {};

mockIPC(async (cmd, payload) => {
  const args = payload as Record<string, unknown>;
  const approved = args?.approved as string[];
  switch (cmd) {
    case "app_info":
      return {
        version: "0.1.0",
        dbPath: "C:\\Users\\sam\\AppData\\Local\\com.tiddybuddy.app\\tiddybuddy.db",
        operationCount: 214,
        interrupted: scene === "interrupted" ? runs.slice(0, 1) : [],
      };
    case "folder_to_open": {
      const folder = clicked;
      clicked = null; // handed out once, like the real one
      return folder;
    }
    case "plugin:path|resolve_directory":
      return args.directory === 18 ? "C:\\Users\\sam\\Desktop" : root;
    case "plugin:dialog|open":
      return root;
    case "scan_folder":
      if (scene === "blocked") throw { kind: "blocked", message: "C:\\Windows is a system folder. tiddybuddy never touches it." };
      for (const n of [80, 210, 412]) {
        (args.onProgress as Send).onmessage(n);
        await wait(120);
      }
      return summary;
    case "plan_organize":
      await wait(300);
      if (scene === "fail") throw { kind: "io", message: "The folder is no longer there." };
      return plan;
    case "organize": {
      await tick(args.onProgress as Send, approved.length);
      const open = approved.filter((p) => p.endsWith("CV new new.docx"));
      return finish(
        "tidy",
        approved,
        open.map((path) => ({ path, reason: "in use by another program" })),
      );
    }
    case "find_duplicates":
      await Promise.race([wait(400), new Promise((_, stop) => (stopFinding = () => stop({ kind: "cancelled", message: "Stopped" })))]);
      return duplicates;
    case "cancel_find_duplicates":
      return stopFinding();
    case "find_junk":
      await wait(300);
      return junk;
    case "trash_duplicates":
    case "trash_junk":
      await wait(600);
      return finish(cmd.slice(6), approved, []);
    case "undo_run": {
      const run = runs.find((r) => r.runId === args.runId);
      const total = run?.moved ?? 0;
      await tick(args.onProgress as Send, total);
      const failed =
        args.runId === "c" ? [{ path: "C:\\Users\\sam\\Desktop\\old.tmp", reason: "no longer in the Recycle Bin" }] : [];
      runs = runs.map((r) => (r === run ? { ...r, moved: failed.length, putBack: total - failed.length } : r));
      return { restored: total - failed.length, failed };
    }
    case "list_runs":
      return runs;
  }
}, { shouldMockEvents: true });
