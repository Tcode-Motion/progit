# ProGit Desktop GUI User Guide

## Launching Without Installing

From `D:\OneDrive\Documents\progit`:

```powershell
# Native Tauri 2 desktop window (live direct Rust crates):
.\dev-preview.ps1 -Mode tauri

# Browser UI preview (Vite only — no live IPC):
.\dev-preview.ps1 -Mode vite
```

## Navigation & Keyboard Shortcuts

- `Ctrl+K` — Focus global project search
- `Ctrl+,` — Open Settings & Diagnostics
- `Ctrl+1` .. `Ctrl+9` — Jump to Overview, Projects, Repositories, GitHub, Sync, Backups, Vault, Activity, Settings
- `Ctrl+R` — Refresh live workspace state (ignored when typing inside text fields)

## Core Workflows

1. **Add an existing folder:** Go to **Projects → Browse Folder** (uses native OS dialog). ProGit inspects the folder without modifying it, showing Git state, `.gitignore`, ignored count, and size. Click **Register in ProGit** (or **Initialize Git** if it is not yet a repo).
2. **Stage, diff & commit:** Open a project in **Repositories → Changes**. Click a file to view its unified diff, click ✓ to stage (or ✕ to unstage), enter a commit message, and click **Commit Staged Changes**.
3. **Branches & History:** Switch tabs inside **Repositories** to inspect commit diffs or create/switch/delete merged branches safely (branch switching refuses dirty working trees).
4. **Sync:** Use **Sync** to Fetch, Pull (`--ff-only`), or Push (non-force) with live remote HEAD verification.
5. **Encrypted Backups & Vault:** Use **Vault** to initialize `.progit/` (`XChaCha20-Poly1305` + `Argon2id` + 24-word `BIP-39` phrase), verify integrity, rotate passphrases, or restore. Use **Backups** to encrypt important ignored files, measure storage, and run the pre-deletion verification gate.
6. **Themes:** Toggle **Dark / Light** mode from the top toolbar or Settings.
