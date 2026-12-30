# ProGit

**GitHub-powered Project Storage, Backup & Workspace Manager**

> **Status:** Phase 0 — Project Initialization, Environment Setup & Master Planning.  
> Application features are **not** implemented yet. See [`docs/DEVELOPMENT_ROADMAP.md`](docs/DEVELOPMENT_ROADMAP.md).

## Why ProGit?

Modern software projects routinely consume **10–20 GB** of disk space even when the actual source code is only a few megabytes. Dependencies (`node_modules`, `target/`, `.venv/`), build outputs, and caches fill drives quickly.

At the same time, simply running `git push` and deleting the local folder is unsafe because **Git-ignored files**—`.env` files, local certificates, signing keys, database seeds, editor configs, and untracked assets—are left behind and permanently lost.

**ProGit** solves this without requiring a ProGit account, subscription, or proprietary cloud:

- Register existing local project folders and associate them with GitHub repositories.
- Synchronize source code using the real `git` CLI.
- Discover and classify important Git-ignored files.
- **Encrypt sensitive files client-side** (AEAD + Argon2id) and store them in a hidden `.progit/` directory inside each repository.
- Verify both Git sync state and encrypted backup integrity before reclaiming disk space.
- Safely remove inactive local projects and restore them—including ignored files in their exact original paths—on any machine.

## Target Platforms & Stack

- **Platforms:** Windows 10/11, macOS (Intel & Apple Silicon), Linux (`x86_64` & `aarch64`)
- **Primary Language:** Rust (stable, pinned via `rust-toolchain.toml`)
- **Interface:** CLI-first (`progit`); planned desktop GUI via Tauri 2 + React + TypeScript
- **Git / GitHub:** System `git` CLI + GitHub REST API (optional `gh` CLI auth)
- **Local Index:** SQLite (`rusqlite`, bundled)
- **Crypto:** `XChaCha20-Poly1305` or `AES-256-GCM` + `Argon2id` + `SHA-256` (client-side only)

## Repository Layout

```text
ProGit/
├── AGENTS.md                 # Permanent AI agent rules
├── README.md                 # Project overview
├── Cargo.toml                # Cargo workspace manifest
├── rust-toolchain.toml       # Pinned stable Rust toolchain
├── crates/                   # Modular Rust crates (see docs/ARCHITECTURE.md)
│   ├── progit-cli/           # CLI binary entrypoint
│   ├── progit-core/          # Domain types, errors, platform traits
│   ├── progit-config/        # Configuration & path resolution
│   ├── progit-storage/       # Local SQLite registry
│   ├── progit-security/      # Crypto, KDF, recovery, keyring
│   ├── progit-git/           # System Git CLI adapter
│   ├── progit-github/        # GitHub REST API & gh auth adapter
│   ├── progit-vault/         # Encrypted .progit/ format & verification
│   ├── progit-backup/        # Backup & pre-deletion orchestration
│   └── progit-restore/       # Restore & disaster-recovery orchestration
├── docs/                     # Complete project context & specifications
├── config/                   # Default/example configuration templates
├── scripts/                  # Maintenance & build helper scripts
├── tests/                    # Integration, security & fixture suites
├── examples/                 # Usage examples
└── .github/workflows/        # Cross-platform CI workflow
```

## Documentation Index

- [Project Identity](docs/PROJECT_IDENTITY.md)
- [Product Requirements](docs/PRODUCT_REQUIREMENTS.md)
- [Architecture](docs/ARCHITECTURE.md)
- [Security Model](docs/SECURITY_MODEL.md)
- [Git & GitHub Integration](docs/GIT_GITHUB_INTEGRATION.md)
- [Data Format (`.progit/`)](docs/DATA_FORMAT.md)
- [CLI Specification](docs/CLI_SPECIFICATION.md)
- [Platform Support](docs/PLATFORM_SUPPORT.md)
- [Development Roadmap](docs/DEVELOPMENT_ROADMAP.md)
- [Architecture Decisions](docs/DECISIONS.md)
- [Changelog](docs/CHANGELOG.md)
- [Known Limitations & Open Questions](docs/KNOWN_LIMITATIONS.md)

## Quick Check (Phase 0)

```sh
cargo check --workspace
cargo clippy --workspace --all-targets -- -D warnings
```

## License

Dual-licensed under MIT OR Apache-2.0.
