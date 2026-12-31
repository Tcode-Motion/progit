# ProGit (`pgh`) — Complete Commands & Launcher Reference

ProGit gives you **three ways** to manage your projects with zero backend and zero account:
1. **Interactive Launcher (`pgh`)** — single-screen colorful menu grouped by folder with green/red backup badges.
2. **Desktop GUI (`pgh gui`)** — native Tauri 2 + React 19 app sharing the exact same local SQLite database.
3. **Scriptable CLI (`pgh <command>`)** — fast, deterministic commands with `--json` support.

> **Tool distinction:** `git` = official Git CLI • `gh` = official GitHub CLI • `pgh` = **ProGit CLI**.

---

## 1. Interactive Launcher Keys (Run `pgh` with no args)

Running `pgh` (or `pgh launcher`, or double-clicking `scripts/ProGit-Launcher.bat`) opens your color-coded workspace menu grouped by parent folder:
- **`[LOCAL]`** (green) — folder exists on disk • **`[CLOUD]`** (yellow) — registered GitHub repo not cloned locally.
- **`[BK:OK]`** (green) — encrypted `.progit/` backup exists • **`[BK:EMPT]`** (yellow) — vault initialized, no backup yet • **`[NO BK]`** (red) — no vault yet.

| Key | Action | What It Does |
|---|---|---|
| **`1..N`** | **Bring Local** | Clones the repo from GitHub, fetches hidden `refs/progit/vault` if present, and auto-restores encrypted `.env`/keys to their original paths. |
| **`B`** | **Backup / Push** | Enter a repo number (`1..N`) for one repo, or **`0`** to automatically init, encrypt, verify, and push **all `PRIVATE` repos** to hidden `refs/progit/vault` (fast `--no-checkout --filter=blob:none` clone + live progress bar). Press Enter at the passphrase prompt to auto-generate a strong 24-word key. **`PUBLIC` repos require typing full `yes`.** |
| **`S`** | **Git Sync Check** | Enter a repo number or **`0`** to inspect clean/dirty/ahead/behind status across all local repos. |
| **`D`** | **Offload (Safe Delete)** | Encrypts important ignored files → verifies AEAD + SHA-256 → enforces `evaluate_deletion_gate` → asks confirmation → deletes local folder while keeping the `[CLOUD]` entry. |
| **`E`** | **Edit Project** | Edit name, app name, description, visibility (`private`/`public`/`upstream`), group (`main`/`archived`), and verified GitHub URL (`gh repo view`). Detects duplicate names gracefully. |
| **`K`** | **Security & Keys** | Shows `config.toml`, `progit.db`, and every local `.progit/` vault path. Verify passphrase, verify 24-word recovery phrase, rotate passphrase, or safely re-init a vault. |
| **`W`** | **64-Char Workspace Key** | Generate a 64-char copy-safe key (384-bit CSPRNG), encrypt & push `workspace.pgw` to your **private** `<you>/progit-workspace` repo, or pull your workspace on a new PC. |
| **`G`** | **GitHub Account** | Live `gh` health check (version, auth, account, protocol, API), login, logout, and `pgh doctor`. |
| **`I`** | **Import JSON** | Read-only import from a `projects_registry.json` file (handles PowerShell UTF-8 BOM). |
| **`N`** | **Add Folder** | Register a new local Git folder. |
| **`P`** | **Main / Archived** | Toggle between your Main and Archived/Upstream lists. |
| **`H`** | **Help** | Opens the colorful built-in command guide. |
| **`Q`** | **Quit** | Exits the launcher. |

---

## 2. Launching the Desktop GUI

```powershell
pgh gui
```
- Finds `progit-desktop` next to `pgh`, on `PATH`, in standard OS install locations, in local `target/{release,debug}` builds, or falls back to `.\dev-preview.ps1 -Mode tauri`.
- On the **same computer**, the CLI and GUI automatically share `%LOCALAPPDATA%\progit\progit.db` — **no key needed**.
- On a **new computer**, sign into `gh` and paste your 64-character Workspace Key in **Launchpad** to restore your entire project list.

---

## 3. Workspace & Registry Commands

```sh
pgh                                                # Open interactive launcher (or help if piped)
pgh launcher                                       # Explicit launcher alias
pgh gui                                            # Launch ProGit Desktop GUI
pgh workspace add-root "D:\Projects"               # Watch a folder for unregistered projects
pgh workspace scan [--root <PATH>] [--json]        # Detect unregistered subfolders
pgh import-registry projects_registry.json         # Read-only import (handles UTF-8 BOM)
pgh bring-local <project> [--dest <PATH>]          # Clone + fetch refs/progit/vault + restore
pgh offload <project> [--yes]                      # Verify + deletion gate + remove local copy
pgh project add [path] [--name <NAME>]             # Register one local Git repo
pgh project list [--json]                          # List all registered projects
pgh project info <project> [--json]                # Detailed metadata + live Git status
pgh project remove <project> [--yes]               # Unregister from SQLite (keeps local files)
```

---

## 4. Zero-Account 64-Character Workspace Key

```sh
pgh key generate --sync    # Generate 64-char CSPRNG key & push encrypted workspace.pgw
pgh key sync               # Re-encrypt & update your private <you>/progit-workspace repo
pgh key login              # Paste 64-char key on any new PC (same gh account) to restore all
```

- **Key format:** 64 copy-safe chars (`A-Za-z0-9-_`), **384 bits** of OS CSPRNG entropy (`OsRng`).
- **Encryption:** `XChaCha20-Poly1305` + `Argon2id` + GitHub username bound into AEAD AAD (`progit-workspace:<login>`).
- **Privacy:** Never written to `config.toml`, `progit.db`, `localStorage`, or GitHub.

---

## 5. Git & GitHub Integration

```sh
pgh git version                            # Check official git CLI version & Git LFS
pgh github status [--json]                 # Check gh CLI installation & login state
pgh github login                           # Launch official `gh auth login`
pgh github logout                          # Launch official `gh auth logout`
pgh sync <project> --fetch-only            # Fetch remote state & compare HEAD
pgh sync <project> --pull                  # Fast-forward pull only (`--ff-only`)
pgh sync <project> --push                  # Non-force push + verify remote HEAD matches
```

---

## 6. Encrypted Vault & Backup (`.progit/` + Hidden `refs/progit/vault`)

```sh
pgh ignored scan [project] [--json]               # Preview Important vs Regenerable ignored files
pgh vault init [project]                          # Create XChaCha20-Poly1305 vault + 24-word phrase
pgh vault status [project] [--json]               # Show non-sensitive vault status
pgh backup [project]                              # Encrypt important ignored files (16 MiB chunks)
pgh vault verify [project] [--recovery]           # Verify AEAD tags & SHA-256 digests
pgh restore <project> [--dest <PATH>] [--recovery]# Restore byte-identical files to original paths
pgh vault rotate-passphrase [project]             # Change passphrase (keeps recovery phrase valid)
```

> **Hidden ref storage:** `pgh` pushes `.progit/` onto **`refs/progit/vault`** using an isolated temporary Git index (`-c core.autocrlf=false`). Your `main` branch tree, commit history, and GitHub Branches dropdown stay completely clean.

> **Security reminder:** Hiding a ref is **usability only**, never a security boundary. Never push your passphrase or 24-word recovery phrase to GitHub — store them offline (password manager or paper).

---

## 7. Setup, Diagnostics & Self-Update

```sh
pgh init [--force]          # Create config.toml & SQLite DB (schema v4)
pgh doctor [--json]         # Check OS, Git, LFS, gh auth, config & DB integrity
pgh setup tools [--check]   # Inspect or install missing git / gh (with consent)
pgh config show [--json]    # Show active redacted TOML/JSON configuration
pgh config path [--json]    # Show resolved OS config/data/cache paths
pgh update [--check]        # Check, verify SHA-256 & install the latest pgh release
pgh guide [topic]           # Built-in concise terminal handbook
```
