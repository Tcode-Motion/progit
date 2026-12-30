# ProGit (`pgh`) — Complete User Guide & Command Examples

A short, practical guide for using **ProGit Desktop** and the **`pgh` CLI**.

> **Tool Names:** `git` = Official Git CLI • `gh` = Official GitHub CLI • `pgh` = **ProGit CLI**

---

## 1. Quick Start

### Launch the Desktop App (No Installer Required)
```powershell
.\dev-preview.ps1 -Mode tauri
```
*(Or open the browser UI preview with `.\dev-preview.ps1 -Mode vite`.)*

### Use the CLI
```powershell
# Run directly from this repo:
.\target\release\pgh.exe --help

# Or install globally into %USERPROFILE%\.cargo\bin so bare `pgh` works anywhere:
cargo install --path crates/progit-cli --force
pgh --help
pgh guide
```

---

## 2. Everyday CLI Commands with Examples

### Setup & Diagnostics
```sh
pgh init                          # Create config.toml, SQLite DB (schema v3), and cache dir
pgh init --force                  # Reset config.toml back to defaults
pgh doctor                        # Check OS, config, DB integrity, Git, Git LFS, and gh auth
pgh doctor --json                 # Same report in machine-readable JSON
pgh config path                   # Print config.toml path (--json shows all OS paths)
pgh config show                   # Print active redacted TOML configuration
pgh setup tools --check           # Preview safe install plan for missing git/gh
```

### Git & GitHub Integration
```sh
pgh git version                   # Check git version, minimum requirement, and Git LFS
pgh github status                 # Check gh CLI login state (never prints tokens)
pgh github login                  # Run official interactive gh auth login
pgh github logout                 # Run official interactive gh auth logout
```

### Project Registry & Safe Sync
```sh
pgh project add . --name my-app   # Register current Git repo in ProGit
pgh project list                  # List all registered projects (--json supported)
pgh project info my-app           # Inspect branch, ahead/behind, dirty state, ignored count
pgh project remove my-app --yes   # Unregister from SQLite (local files are NEVER deleted)

pgh sync my-app --fetch-only      # Fetch and compare local vs remote HEAD
pgh sync my-app --pull            # Safe fast-forward-only pull (blocks dirty working tree)
pgh sync my-app --push            # Push (no force-push) and verify remote HEAD matches local
```

### Encrypted Vault (`.progit/`), Backup & Recovery
```sh
pgh ignored scan my-app           # Preview Important vs Regenerable vs Unknown ignored files
pgh vault init my-app             # Initialize .progit/ (XChaCha20-Poly1305 + Argon2id + 24-word BIP-39)
pgh backup my-app                 # Encrypt important ignored files (16 MiB chunks)
pgh vault status my-app           # Show non-sensitive vault metadata and object counts
pgh vault verify my-app           # Verify AEAD tags, ciphertext hashes, and plaintext SHA-256
pgh vault rotate-passphrase       # Re-wrap Vault Root Key with a new passphrase & salt

pgh restore my-app                           # Restore files using passphrase
pgh restore my-app --recovery                # Restore using 24-word BIP-39 recovery phrase
pgh restore my-app --dest D:\restore-test    # Restore into an alternate directory
```

### Built-In Terminal Guide & Global Flags
```sh
pgh guide                         # Full concise guide in terminal
pgh guide vault                   # Topic filter: quickstart, projects, git, github, vault, backup, restore

# Works on every command:
--json            # Structured JSON output
-q / --quiet      # Minimal output
-v / --verbose    # Diagnostic logging (never logs secrets)
--config <PATH>   # Use a custom config.toml
```

---

## 3. Desktop GUI Walkthrough

| Section | Purpose |
|---|---|
| **Overview** | Live project count, health checks, GitHub auth state, and one-click Initialize ProGit |
| **Projects** | Native OS folder picker, non-destructive folder inspection, Git init, register, open folder, unregister |
| **Repositories** | GitHub Desktop–style **Changes** (unified diff, stage/unstage/discard, commit), **History**, **Branches**, **Remotes**, **Ignored** |
| **GitHub** | Live `gh` auth status and Clone & Register workflow |
| **Sync** | Safe Fetch, Pull (`--ff-only`), and Push with remote HEAD verification |
| **Backups** | Encrypt important ignored files, measure local vs vault size, run pre-deletion gate |
| **Vault** | Initialize `.progit/`, inspect metadata, verify integrity, rotate passphrase, restore/recover |
| **Activity** | Persisted non-sensitive SQLite operation log (zero secrets) |
| **Settings** | 8-tab control centre: General, Appearance, Git, GitHub & Account, Storage & Backups, Security & Privacy, **Diagnostics**, **User Guide**, About |

### Keyboard Shortcuts
- `Ctrl+K` — Focus project search
- `Ctrl+,` — Open Settings
- `Ctrl+1`..`Ctrl+9` — Switch main navigation sections
- `Ctrl+R` — Refresh live state

---

## 4. Golden Safety Rules

1. **Push ≠ Backed Up:** A `git push` never protects Git-ignored `.env`, keys, or local DBs. Always run `pgh backup` + `pgh vault verify` before removing any local project folder.
2. **Store your 24-word recovery phrase offline:** ProGit never writes it to disk and has no key escrow.
3. **Never commit secrets:** Keep `.env`, `*.key`, `*.recovery`, and `*.db` out of Git.
