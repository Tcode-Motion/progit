# No-Installation Desktop GUI Preview Guide

You can preview **ProGit Desktop** directly without installing any MSI, MSIX, or system installer.

## Quick Start

From the repository root (`D:\OneDrive\Documents\progit`):

### Option 1 — Browser Preview (Vite, instant)
```powershell
.\dev-preview.ps1 -Mode vite
```
Opens the full 15-screen React 19 UI at `http://localhost:1420`. Because a browser tab does not expose Tauri IPC, the UI clearly shows a **Browser Preview Mode** banner and never displays fake/mock data.

### Option 2 — Native Tauri 2 Desktop Window (Live `pgh` Backend)
If `@tauri-apps/cli` is not yet installed in `apps/desktop/`, install it locally once (no global install, no installer):
```powershell
cd apps\desktop
npm install -D @tauri-apps/cli@^2
cd ..\..
```
Then launch the native desktop window:
```powershell
.\dev-preview.ps1 -Mode tauri
```
This opens a normal development desktop window backed by the real allowlisted Rust IPC bridge communicating with your local `pgh` binary over `stdin`/JSON.

## What `dev-preview.ps1` Does
- Checks existing `node`, `npm`, `cargo`, and `rustc` (never reinstalls working tools).
- Reuses existing `target\debug\pgh.exe` or `target\release\pgh.exe` (builds only if absent).
- Installs frontend dependencies via `npm ci` only when `apps/desktop/node_modules` is missing.
- Never modifies system settings, registry keys, or user project directories.
