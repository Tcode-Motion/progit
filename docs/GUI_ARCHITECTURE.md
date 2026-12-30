# ProGit Desktop GUI Architecture

## Workspace Design (Option B — Clean Separation)

- **Root workspace (`Cargo.toml`)** contains the 10 ProGit crates (`progit-cli` / `pgh` + 9 libraries) and explicitly lists `exclude = ["apps/desktop/src-tauri"]` so CLI builds and headless CI do not require GUI/WebView dependencies.
- **Tauri backend (`apps/desktop/src-tauri/Cargo.toml`)** declares its own `[workspace]` and links **directly** to the shared `progit-*` crates via relative path dependencies (`../../../crates/progit-*`). Zero duplicated business logic and zero `pgh.exe` subprocesses.

## Security & Concurrency Model

- **Explicit allowlisted IPC:** 35+ strongly typed `#[tauri::command]` handlers; no arbitrary shell or command execution.
- **Non-blocking execution:** Every blocking Git/SQLite/crypto operation executes inside `tauri::async_runtime::spawn_blocking`.
- **Secret lifetime:** Passphrases and recovery phrases stay inside `secrecy::SecretString` in Rust memory, cleared immediately on drop, never written to CLI args, env vars, logs, SQLite `activity_log`, or browser storage.
- **Progress events:** Long-running operations emit structured `progit://operation` events updating the bottom status bar in real time.
- **Modular frontend (`apps/desktop/src/`):**
  - `lib/api.ts` — typed Tauri IPC bindings & native folder picker (`@tauri-apps/plugin-dialog`)
  - `components/DiffViewer.tsx` — syntax-highlighted unified diff viewer
  - `views/RepositoryView.tsx` — GitHub Desktop–style Changes / History / Branches / Remotes / Ignored workspace
  - `App.tsx` — desktop frame shell (top toolbar, collapsible sidebar, bottom status bar, shortcuts, views)
