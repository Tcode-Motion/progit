# Technical Architecture

## 1. High-Level Overview

ProGit is a modular **Rust Cargo workspace** compiled initially into a single CLI binary (`pgh`, package `progit-cli`). The core logic lives in reusable library crates so the future **Tauri 2 + React + TypeScript** desktop GUI can invoke the exact same engine without duplicating business logic or shelling out awkwardly.

```mermaid
flowchart TD
    CLI["progit-cli (Binary)"] --> Backup["progit-backup"]
    CLI --> Restore["progit-restore"]
    CLI --> Config["progit-config"]
    CLI --> Core["progit-core"]

    Backup --> Git["progit-git"]
    Backup --> GitHub["progit-github"]
    Backup --> Vault["progit-vault"]
    Backup --> Storage["progit-storage"]

    Restore --> Git
    Restore --> GitHub
    Restore --> Vault
    Restore --> Storage

    Vault --> Security["progit-security"]
    Vault --> Storage
    GitHub --> Security

    Git --> Core
    GitHub --> Core
    Vault --> Core
    Security --> Core
    Storage --> Core
    Config --> Core
```

## 2. Crate Responsibilities

| Crate | Responsibility | Internal Dependencies |
|-------|---------------|-----------------------|
| `progit-core` | Domain types (`ProjectId`, `BackupId`, `VaultId`), error contracts, and **platform abstraction traits** (filesystem, process execution, credential store, paths, permissions, atomic writes, locking, temp files). | None |
| `progit-config` | Configuration schema, defaults, validation, and cross-platform config/data/cache path resolution. | `progit-core` |
| `progit-storage` | Local SQLite registry (`rusqlite` bundled): registered projects, backup index, local state, migrations. | `progit-core` |
| `progit-security` | Client-side AEAD encryption, Argon2id KDF, CSPRNG, 18–24 word recovery credential handling, OS keyring adapter, memory zeroization, secret wrappers, safe temp-file handling, redaction helpers. | `progit-core` |
| `progit-git` | Real `git` CLI adapter: repo init/clone, status, branch, commit, push/pull, remote HEAD checks, conflict detection, ignored-file discovery, Git LFS detection. | `progit-core` |
| `progit-github` | GitHub REST API client (`reqwest` + `rustls`), repo creation/lookup, visibility checks, optional `gh` CLI authentication provider. | `progit-core`, `progit-security` |
| `progit-vault` | `.progit/` vault format inside managed repositories: versioned encrypted manifests, chunk/blob serialization, SHA-256 verification, tamper detection, key rotation metadata. | `progit-core`, `progit-security`, `progit-storage` |
| `progit-backup` | Backup orchestration: ignored-file discovery & classification, encryption into `.progit/`, Git sync, and pre-deletion verification gate. | `progit-core`, `progit-git`, `progit-github`, `progit-vault`, `progit-storage` |
| `progit-restore` | Restoration & disaster recovery: clone from GitHub, vault integrity checks, decryption, safe restoration of ignored files to original paths. | `progit-core`, `progit-git`, `progit-github`, `progit-vault`, `progit-storage` |
| `progit-cli` | CLI parsing (`clap`), interactive prompts/confirmations, progress output, structured logging (`tracing`), exit codes. | All library crates |

## 3. Workspace Boundaries

- **ProGit's own source repository** (`d:\OneDrive\Documents\progit`): contains Rust source code, docs, tests, and CI config. It must never be confused with a managed project's `.progit/` directory.
- **Managed project `.progit/` directory**: lives inside each user project repository synced to GitHub. Contains only encrypted blobs and vault metadata—never plaintext secrets or keys.

## 4. Platform Abstraction Layer (`progit-core`)

To ensure parity across Windows, macOS, and Linux, OS-specific behavior is isolated behind traits in `progit-core`:

- `FileSystem` — normalized path operations, symlink handling, directory sizing.
- `AtomicFs` — write-to-temp, fsync, atomic rename with rollback awareness.
- `FilePermissions` — POSIX mode preservation on Unix, safe ACL/read-only handling on Windows.
- `FileLock` — advisory cross-process locking for local SQLite/state and active operations.
- `TempSpace` — secure temporary directories with cleanup guarantees.
- `ProcessRunner` — safe argument-vector execution (no shell string interpolation) with timeouts and output capture.
- `CredentialStore` — OS keyring abstraction (Windows Credential Manager, macOS Keychain, Linux Secret Service).
- `AppPaths` — standard config/data/cache directory resolution per OS.

## 5. Future GUI Integration (Phase 9)

The Tauri 2 backend crate (to be added in Phase 9, e.g., `crates/progit-gui` or `apps/desktop/src-tauri`) will depend directly on the library crates above, reusing Tokio async workflows, SQLite storage, and vault security without reimplementing core logic.
