# tiddybuddy

A Windows desktop app that organizes any folder, with a preview before every change and an undo after it. Runs fully offline.

- **Tidy:** sorts loose files by type, photos by year and month taken, and files single-type subfolders whole.
- **Duplicates:** finds byte-identical files (size, then SHA-256).
- **Junk:** finds stale temp files, abandoned downloads and empty folders.
- **History:** lists every past run, each with its own undo.

## Stack

Tauri 2 · Rust · SQLite (`rusqlite`, bundled) · React 19 · TypeScript · Vite · Tailwind CSS 4

## How it stays safe

- **Plan, then execute.** Planning and executing are separate commands. The UI sends back only which items are ticked; the backend plans again before acting.
- **Write-ahead log.** Every operation is saved to SQLite as `pending` before it touches the disk, then marked `done` or `failed`. Undo and crash recovery read this log.
- **No overwrites.** Moves use Win32 `MoveFileExW` without the replace flag, on the same drive only.
- **No permanent deletes.** Duplicates and junk go to the Recycle Bin.
- **Path guards.** System folders, `AppData`, drive roots and code projects are blocked, after resolving symlinks and junctions.
- **No forced downloads.** OneDrive online-only files are detected from metadata and never opened.

The UI has no file system access. All disk work happens in Rust.

## Layout

```
src/                 React UI
src-tauri/src/
  commands/          Tauri commands (thin)
  core/              scanning and planning logic
  safety/            path guards
  db/                SQLite and migrations
site/                landing page
scripts/             fixture generator
```
