<div align="center">
  <img src="branding/progit-logo.svg" alt="ProGit Logo" width="108" height="108" />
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
    <a href="https://github.com/Tcode-Motion/progit/releases/latest/download/pgh-x86_64-pc-windows-msvc.exe">
      <img src="https://img.shields.io/badge/Windows-pgh.exe-0969da?style=for-the-badge&logo=windows&logoColor=white" alt="Download Windows CLI" />
    </a>
    <a href="https://github.com/Tcode-Motion/progit/releases/latest/download/pgh-aarch64-apple-darwin">
      <img src="https://img.shields.io/badge/macOS_(ARM64)-pgh-1f2328?style=for-the-badge&logo=apple&logoColor=white" alt="Download macOS CLI" />
    </a>
    <a href="https://github.com/Tcode-Motion/progit/releases/latest/download/pgh-x86_64-unknown-linux-gnu">
      <img src="https://img.shields.io/badge/Linux_(x86__64)-pgh-e95420?style=for-the-badge&logo=linux&logoColor=white" alt="Download Linux CLI" />
    </a>
    <a href="https://github.com/Tcode-Motion/progit/releases/latest">
      <img src="https://img.shields.io/badge/All%20Releases%20%26%20SHA--256-GitHub-24292f?style=for-the-badge&logo=github&logoColor=white" alt="GitHub Releases" />
    </a>
  </p>

  <p>
    Reclaim gigabytes of disk space without losing a single <code>.env</code>, certificate, or signing key.<br />
    <strong>Zero backend</strong> • <strong>No ProGit account</strong> • <strong>Client-side encrypted</strong> • <strong>Open Source (GPL-3.0)</strong>
  </p>

  <p>
    <a href="#screenshots">Screenshots</a> •
    <a href="#install">Install</a> •
    <a href="#quick-start">Quick Start</a> •
    <a href="#desktop-gui">Desktop GUI</a> •
    <a href="#security--privacy">Security</a> •
    <a href="#documentation">Docs</a>
  </p>
</div>

---

## Screenshots & Demo

<p align="center">
  <img src="docs/images/progit-demo.gif" alt="ProGit Desktop Demo" width="900" />
</p>

| Dark Mode — Overview | Light Mode — Overview |
| :---: | :---: |
| ![ProGit Overview Dark](docs/images/overview-dark.png) | ![ProGit Overview Light](docs/images/overview-light.png) |

| Projects & Folder Inspector | GitHub Integration |
| :---: | :---: |
| ![ProGit Projects](docs/images/projects-dark.png) | ![ProGit GitHub](docs/images/github-dark.png) |

| Encrypted Vault (`.progit/`) | Settings Control Centre |
| :---: | :---: |
| ![ProGit Vault](docs/images/vault-dark.png) | ![ProGit Settings](docs/images/settings-dark.png) |

---

## Why ProGit?

Developers often keep hundreds of local projects occupying **10–20 GB each** while actual source code is only a few megabytes — the rest is `node_modules`, `target/`, `.venv/`, caches, and build outputs.

Simply running `git push` and deleting the local folder loses **Git-ignored files** (`.env`, signing keys, local configs, certificates, local databases).

**ProGit** solves this cleanly with **zero backend**:

- Registers local Git repositories in a fast local SQLite registry.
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

## Install

### Direct Downloads (`v0.1.1` — CLI + Desktop GUI Installers)

#### Desktop GUI (`ProGit` — Tauri 2 + React 19)

| OS / Arch | Installer | Size | SHA-256 | Verify |
|---|---|---|---|---|
| **Windows `x64` (Setup)** | [`ProGit_0.1.1_x64-setup.exe`](https://github.com/Tcode-Motion/progit/releases/download/v0.1.1/ProGit_0.1.1_x64-setup.exe) | 4.39 MB | `b1a63c9ddb30ffb7dfcfec192ad7502a02d8cc9134b85a5bfd7a9a577142cee2` | [`.sha256`](https://github.com/Tcode-Motion/progit/releases/download/v0.1.1/ProGit_0.1.1_x64-setup.exe.sha256) |
| **Windows `x64` (MSI)** | [`ProGit_0.1.1_x64_en-US.msi`](https://github.com/Tcode-Motion/progit/releases/download/v0.1.1/ProGit_0.1.1_x64_en-US.msi) | 6.20 MB | `dc51a3a7765f6306fe41a6c0236bb90e551421509a7908946f433b1cf8282ace` | [`.sha256`](https://github.com/Tcode-Motion/progit/releases/download/v0.1.1/ProGit_0.1.1_x64_en-US.msi.sha256) |
| **macOS ARM64** | [`ProGit_0.1.1_aarch64.dmg`](https://github.com/Tcode-Motion/progit/releases/download/v0.1.1/ProGit_0.1.1_aarch64.dmg) | 6.27 MB | `2b9396165b002ea1ca43b4ca50f5480cdf0aff2dac000832bc3570b11ca3f58b` | [`.sha256`](https://github.com/Tcode-Motion/progit/releases/download/v0.1.1/ProGit_0.1.1_aarch64.dmg.sha256) |
| **Linux `amd64` (DEB)** | [`ProGit_0.1.1_amd64.deb`](https://github.com/Tcode-Motion/progit/releases/download/v0.1.1/ProGit_0.1.1_amd64.deb) | 6.95 MB | `0a9bf3d9b9d553cd30917a04d00923fbf7e03cece67bd59b647f2574fab138b6` | [`.sha256`](https://github.com/Tcode-Motion/progit/releases/download/v0.1.1/ProGit_0.1.1_amd64.deb.sha256) |
| **Linux `amd64` (AppImage)** | [`ProGit_0.1.1_amd64.AppImage`](https://github.com/Tcode-Motion/progit/releases/download/v0.1.1/ProGit_0.1.1_amd64.AppImage) | 89.93 MB | `e6a090b9b64f8090fcf9db19f2578224ba13ddc50cca93a7e29aa18190acb41f` | [`.sha256`](https://github.com/Tcode-Motion/progit/releases/download/v0.1.1/ProGit_0.1.1_amd64.AppImage.sha256) |

#### CLI (`pgh`)

| OS / Arch | Filename | Size | SHA-256 | Verify |
|---|---|---|---|---|
| **Windows `x86_64`** | [`pgh-x86_64-pc-windows-msvc.exe`](https://github.com/Tcode-Motion/progit/releases/download/v0.1.1/pgh-x86_64-pc-windows-msvc.exe) | 8.87 MB | `4e4863e52dbd87cce454e1ea78ea26862401e4423dea083c0918f336c64ec3b5` | [`.sha256`](https://github.com/Tcode-Motion/progit/releases/download/v0.1.1/pgh-x86_64-pc-windows-msvc.exe.sha256) |
| **macOS ARM64** | [`pgh-aarch64-apple-darwin`](https://github.com/Tcode-Motion/progit/releases/download/v0.1.1/pgh-aarch64-apple-darwin) | 9.60 MB | `fe93faac7fba7900e4b1945c0d2f2458d72c07923658bce1ad620dcd4312bd53` | [`.sha256`](https://github.com/Tcode-Motion/progit/releases/download/v0.1.1/pgh-aarch64-apple-darwin.sha256) |
| **Linux `x86_64`** | [`pgh-x86_64-unknown-linux-gnu`](https://github.com/Tcode-Motion/progit/releases/download/v0.1.1/pgh-x86_64-unknown-linux-gnu) | 11.48 MB | `dd178de5c4f07d7e3b0ba52b6f8d7965d1fdcc03d8dc9683528a3ec79d64a2b1cb` | [`.sha256`](https://github.com/Tcode-Motion/progit/releases/download/v0.1.1/pgh-x86_64-unknown-linux-gnu.sha256) |

**Verify & Run After Downloading:**
```sh
# Linux:
sha256sum -c pgh-x86_64-unknown-linux-gnu.sha256 && chmod +x pgh-x86_64-unknown-linux-gnu && ./pgh-x86_64-unknown-linux-gnu --version

# macOS (ARM64):
shasum -a 256 -c pgh-aarch64-apple-darwin.sha256 && chmod +x pgh-aarch64-apple-darwin && ./pgh-aarch64-apple-darwin --version
```
```powershell
# Windows (PowerShell):
Get-FileHash -Algorithm SHA256 .\pgh-x86_64-pc-windows-msvc.exe
.\pgh-x86_64-pc-windows-msvc.exe --version
```

### One-Line Installers

**Windows (PowerShell):**
```powershell
irm https://raw.githubusercontent.com/Tcode-Motion/progit/main/install.ps1 | iex
```

**macOS & Linux:**
```sh
curl -fsSL https://raw.githubusercontent.com/Tcode-Motion/progit/main/install.sh | sh
```

**From Source (Any OS with Rust):**
```sh
cargo install --git https://github.com/Tcode-Motion/progit.git progit-cli --force
```

### Update Anytime
```sh
pgh update            # Check, verify SHA-256 & install the latest release
pgh update --check    # Read-only update check (--json supported)
```
> Both the CLI (`pgh`) and the Desktop GUI automatically notify you when a newer release is published on GitHub.
>
> **Unsigned builds notice:** Current prebuilt binaries/installers are **unsigned** (no EV/OV certificate or Apple notarization yet). Always verify the published `.sha256` checksum first. See [docs/CODE_SIGNING.md](docs/CODE_SIGNING.md) for SmartScreen / Gatekeeper notes and the signing roadmap.

---

## Quick Start

### Simple Interactive Mode (Recommended)
```sh
pgh init     # Create OS config.toml & SQLite DB (schema v4)
pgh          # Open the colorful workspace menu grouped by folder
pgh gui      # Launch the native ProGit Desktop GUI window
```

Inside `pgh`, press **`B`** → **`0`** to automatically initialize, encrypt, verify, and push hidden **`refs/progit/vault`** backups across all **`PRIVATE`** repos (public repos require typing full **`yes`**). Press **`K`** for Security & Keys, **`W`** for your 64-char Workspace Key, **`E`** to edit/verify repos, and **`H`** for colorful help.

### Zero-Account Cross-Device Sync (64-Char Workspace Key)
```sh
pgh key generate --sync   # Generate 64-char CSPRNG key & push encrypted workspace.pgw to private repo
pgh key login             # Paste that key on any new PC (same `gh` account) to restore all projects
```
> On the **same PC**, `pgh` CLI and `pgh gui` already share the same local SQLite database — **no key needed**.

### Scriptable CLI Workflow
```sh
pgh doctor                                   # Check OS, Git, LFS, gh auth, config & DB integrity
pgh project add . --name my-app              # Register a local Git repo
pgh import-registry projects_registry.json   # Read-only import from existing JSON registries
pgh ignored scan my-app                      # Preview Important vs Regenerable ignored files
pgh vault init my-app                        # Initialize .progit/ + 24-word BIP-39 recovery phrase
pgh backup my-app                            # Encrypt important ignored files (16 MiB chunks)
pgh vault verify my-app                      # Verify AEAD tags & SHA-256 hashes
pgh sync my-app --push                       # Push (no force) & verify remote HEAD matches local
pgh restore my-app --recovery                # Recover byte-identical files using 24-word phrase
```

See the complete guide: **[docs/COMMANDS_REFERENCE.md](docs/COMMANDS_REFERENCE.md)**.

---

## Desktop GUI

Launch the native **Tauri 2 + React 19** desktop app without installing any MSI/MSIX:

```powershell
git clone https://github.com/Tcode-Motion/progit.git
cd progit
.\dev-preview.ps1 -Mode tauri
```

| Section | What You Can Do |
|---|---|
| **Launchpad** | Grouped by folder (`LOCAL`/`CLOUD`, `BK:OK`/`NO BK`), one-click **Clone**, **Open**, **Sync**, **Backup/Offload**, & optional 64-char Workspace Key sync |
| **Overview** | Live project count, health checks, GitHub auth state, one-click update popup |
| **Projects** | Native OS folder picker, non-destructive inspection, Git init wizard, register/unregister |
| **Repositories** | Changes list, unified diff viewer, stage/unstage/discard, commit, history, branches, remotes, ignored scan |
| **GitHub** | Live `gh` account identity (avatar, `@username`, API check), connect/disconnect, clone & register |
| **Sync** | Safe Fetch, Pull (`--ff-only`), and non-force Push with remote HEAD verification |
| **Backups & Storage** | Encrypt important ignored files, measure local vs vault size, mandatory pre-deletion gate |
| **Vault & Recovery** | Initialize `.progit/`, verify integrity, rotate passphrase, restore with 24-word phrase |
| **Activity** | Persisted non-sensitive SQLite operation log (zero secrets) |
| **Settings Control Centre** | General, Appearance (Dark/Light/System + 5 accents), Git, GitHub & Account, Storage & Backups, Security, Diagnostics, User Guide & About |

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
- **No custom cryptography:** Audited RustCrypto (`chacha20poly1305`, `argon2`, `sha2`), `bip39`, `secrecy`, and `zeroize`.
- **Zero backend:** You own your GitHub repos, encrypted vaults, and offline recovery phrase.
- **Direct crate integration:** The Tauri 2 app links directly to shared Rust crates — zero shell interpolation and zero secret CLI arguments.

---

## Security & Privacy

- **Security policy:** [SECURITY.md](SECURITY.md) — report vulnerabilities privately via GitHub Security Advisories.
- **Privacy policy:** [PRIVACY.md](PRIVACY.md) — **zero telemetry, zero analytics, zero tracking**.
- **Code signing & notarization plan:** [docs/CODE_SIGNING.md](docs/CODE_SIGNING.md) — honest unsigned-build warnings and CI signing roadmap.
- **Encrypted restore proof:** [docs/RESTORE_PROOF.md](docs/RESTORE_PROOF.md) — reproducible `.env` + signing-key backup, wrong-phrase rejection, and byte-identical recovery proof.
- **Important:** `.progit/` being hidden is usability only, **not** a security boundary. All sensitive metadata and file chunks are encrypted client-side with unique 192-bit CSPRNG nonces and AAD binding.

---

## Documentation

| Guide | Link |
|---|---|
| Complete Commands Reference | [docs/COMMANDS_REFERENCE.md](docs/COMMANDS_REFERENCE.md) |
| Complete User Guide & Examples | [docs/COMPLETE_USER_GUIDE.md](docs/COMPLETE_USER_GUIDE.md) |
| Desktop GUI User Guide | [docs/GUI_USER_GUIDE.md](docs/GUI_USER_GUIDE.md) |
| Desktop GUI Preview (No Install) | [docs/GUI_PREVIEW.md](docs/GUI_PREVIEW.md) |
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
