<div align="center">
  <img src="branding/progit-logo.svg" alt="ProGit Logo" width="112" height="112" />
  <h1>ProGit (<code>pgh</code>)</h1>
  <p><strong>GitHub-powered Project Storage, Encrypted Backup &amp; Workspace Manager</strong></p>
  <p>
    <a href="LICENSE"><img src="https://img.shields.io/badge/license-GPL--3.0-blue.svg" alt="GPL-3.0 License" /></a>
    <a href="https://github.com/Tcode-Motion/progit/releases/latest"><img src="https://img.shields.io/github/v/release/Tcode-Motion/progit?color=38bdf8" alt="Latest Release" /></a>
    <img src="https://img.shields.io/badge/rust-stable-orange.svg" alt="Rust" />
    <img src="https://img.shields.io/badge/desktop-Tauri%202%20%2B%20React%2019-38bdf8.svg" alt="Tauri 2 + React 19" />
    <img src="https://img.shields.io/badge/platforms-Windows%20%7C%20macOS%20%7C%20Linux-lightgrey.svg" alt="Cross-platform" />
    <img src="https://img.shields.io/badge/telemetry-zero-3fb950.svg" alt="Zero Telemetry" />
  </p>
  <p>
    Reclaim gigabytes of disk space without losing a single <code>.env</code>, certificate, or signing key.<br />
    <strong>Zero backend</strong> • <strong>No account required</strong> • <strong>Client-side encrypted</strong> • <strong>Open Source (GPL-3.0)</strong>
  </p>
  <p>
    <a href="#one-line-install">Install</a> •
    <a href="#quick-start">Quick Start</a> •
    <a href="#desktop-gui">Desktop GUI</a> •
    <a href="#security--privacy">Security</a> •
    <a href="#documentation">Docs</a>
  </p>
</div>

---

## Why ProGit?

Software projects routinely consume **10–20 GB each** while actual source code is only a few megabytes — the rest is `node_modules`, `target/`, `.venv/`, caches, and build outputs.

Simply running `git push` and deleting the local folder loses **Git-ignored files** (`.env`, signing keys, local configs, certificates, local databases).

**ProGit** gives developers a safe, zero-backend workflow:

- Registers local Git repositories in a fast, local SQLite registry.
- Syncs source code with the **real official `git` CLI** and integrates with official **`gh` CLI**.
- Discovers and classifies Git-ignored files (**Important** vs **Regenerable** vs **Unknown**).
- Encrypts sensitive files **client-side** (`XChaCha20-Poly1305` + `Argon2id` + 24-word `BIP-39` recovery phrase) inside a hidden `.progit/` vault inside each repository.
- Verifies **both** Git sync state and encrypted vault integrity before allowing local cleanup (**Push ≠ Backed Up**).
- Restores everything—including ignored files in their exact original relative paths—on any machine.
- Includes **both** a fast CLI (`pgh`) and a **GitHub Desktop–style Tauri 2 GUI**.

| Executable | Tool |
|---|---|
| `git` | Official Git CLI |
| `gh` | Official GitHub CLI |
| `pgh` | **ProGit CLI** |

---

## One-Line Install

### Windows (PowerShell)
```powershell
irm https://raw.githubusercontent.com/Tcode-Motion/progit/main/install.ps1 | iex
```

### macOS & Linux
```sh
curl -fsSL https://raw.githubusercontent.com/Tcode-Motion/progit/main/install.sh | sh
```

### From Source (Any OS with Rust)
```sh
cargo install --git https://github.com/Tcode-Motion/progit.git progit-cli --force
```

### Update Anytime
```sh
pgh update            # Check, verify SHA-256 & install latest release
pgh update --check    # Read-only update check (--json supported)
```

---

## Quick Start

```sh
pgh init                          # Create OS config.toml & SQLite DB (schema v3)
pgh doctor                        # Check OS, Git, Git LFS, gh auth, config & DB integrity
pgh guide                         # Built-in concise terminal handbook

pgh project add . --name my-app   # Register a local Git repo
pgh ignored scan my-app           # Preview Important vs Regenerable ignored files
pgh vault init my-app             # Initialize .progit/ + 24-word BIP-39 recovery phrase
pgh backup my-app                 # Encrypt important ignored files (16 MiB chunks)
pgh vault verify my-app           # Verify AEAD tags & SHA-256 hashes
pgh sync my-app --push            # Push (no force) & verify remote HEAD matches local
pgh restore my-app --recovery     # Recover byte-identical files using your 24-word phrase
```

---

## Desktop GUI

Launch the native **Tauri 2 + React 19** desktop app without installing any MSI/MSIX:

```powershell
.\dev-preview.ps1 -Mode tauri
```

| Feature | Included |
|---|---|
| **Overview** | Live project count, health checks, GitHub auth state, one-click update popup |
| **Projects** | Native OS folder picker, non-destructive inspection, Git init wizard, register/unregister |
| **Repositories** | Changes list, syntax-highlighted unified diff viewer, stage/unstage/discard, commit, history, branches, remotes, ignored scan |
| **GitHub** | Live `gh` account identity (avatar, `@username`, API check), connect/disconnect, clone & register |
| **Sync** | Safe Fetch, Pull (`--ff-only`), and non-force Push with remote HEAD verification |
| **Backups & Storage** | Encrypt important ignored files, measure local vs vault size, mandatory pre-deletion gate |
| **Vault & Recovery** | Initialize `.progit/`, verify integrity, rotate passphrase, restore with 24-word phrase |
| **Activity** | Persisted non-sensitive SQLite operation log (zero secrets) |
| **Settings Control Centre** | 8 tabs: General, Appearance (Dark/Light/System + 5 accents), Git, GitHub & Account, Storage & Backups, Security, Diagnostics, User Guide & About |

---

## Architecture

```mermaid
flowchart TD
    CLI["pgh CLI (progit-cli)"] --> Core["progit-core / config / storage"]
    GUI["Desktop GUI (Tauri 2 + React 19)"] --> Core
    GUI --> Git["progit-git (Real git CLI)"]
    GUI --> GH["progit-github (gh CLI + REST API + Updater)"]
    GUI --> Vault["progit-vault / backup / restore"]
    Vault --> Sec["progit-security (XChaCha20-Poly1305 + Argon2id + BIP-39)"]
```

- **No `unsafe` Rust:** Workspace enforces `unsafe_code = "forbid"`.
- **No custom cryptography:** Uses audited RustCrypto crates (`chacha20poly1305`, `argon2`, `sha2`), `bip39`, `secrecy`, and `zeroize`.
- **Zero backend:** You own your GitHub repositories, encrypted vaults, and offline recovery phrase.
- **Direct crate integration:** The Tauri 2 app links directly to shared Rust crates — zero shell interpolation and zero secret CLI arguments.

---

## Security & Privacy

- **Security policy:** [SECURITY.md](SECURITY.md) — report vulnerabilities privately via GitHub Security Advisories.
- **Privacy policy:** [PRIVACY.md](PRIVACY.md) — **zero telemetry, zero analytics, zero tracking**.
- **Important:** `.progit/` being hidden is usability only, **not** a security boundary. All sensitive metadata and file chunks are encrypted client-side with unique 192-bit CSPRNG nonces and AAD binding.

---

## Documentation

| Guide | Link |
|---|---|
| Complete User Guide & Examples | [docs/COMPLETE_USER_GUIDE.md](docs/COMPLETE_USER_GUIDE.md) |
| Desktop GUI User Guide | [docs/GUI_USER_GUIDE.md](docs/GUI_USER_GUIDE.md) |
| CLI Specification | [docs/CLI_SPECIFICATION.md](docs/CLI_SPECIFICATION.md) |
| Security Model | [docs/SECURITY_MODEL.md](docs/SECURITY_MODEL.md) |
| `.progit/` Vault Data Format | [docs/DATA_FORMAT.md](docs/DATA_FORMAT.md) |
| Architecture | [docs/ARCHITECTURE.md](docs/ARCHITECTURE.md) |
| Development Roadmap | [docs/DEVELOPMENT_ROADMAP.md](docs/DEVELOPMENT_ROADMAP.md) |
| Changelog | [docs/CHANGELOG.md](docs/CHANGELOG.md) |
| Contributing | [CONTRIBUTING.md](CONTRIBUTING.md) |
| Code of Conduct | [CODE_OF_CONDUCT.md](CODE_OF_CONDUCT.md) |

---

## License

ProGit is free and open-source software licensed under the **GNU General Public License v3.0 (`GPL-3.0-only`)**. See [LICENSE](LICENSE).
