# Product Requirements Document (PRD)

> **Status:** Draft (Phase 0). Defines the complete target feature set across Phases 1–10.

## 1. Functional Requirements

| ID | Capability | Description | Target Phase |
|----|------------|-------------|--------------|
| FR-01 | Project Registration | Register existing local project directories in ProGit's local SQLite registry with unique IDs, paths, and metadata. | Phase 2 |
| FR-02 | GitHub Association | Associate registered projects with existing GitHub repositories or create new (default: private) repositories. | Phase 3 |
| FR-03 | Source Synchronization | Inspect status, branches, commits, conflicts, and uncommitted changes; push and pull via the real Git CLI; verify remote sync. | Phase 2–3 |
| FR-04 | Ignored-File Discovery | Discover Git-ignored files and classify them into *critical/important* (e.g., `.env`, keys, local configs, custom rules) vs *regenerable/cache* (e.g., `node_modules`, `target/`, `.venv/`, build outputs). | Phase 4 |
| FR-05 | Client-Side Encryption | Encrypt selected ignored files and backup manifests client-side using authenticated encryption (AEAD) with Argon2id-derived keys and unique nonces before any upload. | Phase 4 |
| FR-06 | `.progit/` Vault Storage | Store encrypted backup blobs, versioned manifests, and integrity hashes inside a hidden `.progit/` directory in each managed repository. | Phase 4–5 |
| FR-07 | Pre-Deletion Verification | Verify clean working tree, pushed commits matching remote HEAD, Git LFS upload status (if present), and encrypted `.progit/` backup integrity before allowing local deletion. | Phase 5–6 |
| FR-08 | Safe Archival & Deletion | Safely delete inactive local project folders (with dry-run preview and explicit confirmation) to reclaim disk space while retaining the registry entry as *archived*. | Phase 6 |
| FR-09 | Project Restoration | Clone a project from GitHub, verify its `.progit/` vault integrity, decrypt backup artifacts, and restore ignored files to their exact original relative paths and permissions where supported. | Phase 7 |
| FR-10 | Backup History & Recovery | Maintain versioned backup history/manifests and support full recovery on a brand-new computer using only the GitHub repository and the user's recovery credentials. | Phase 5, 7 |
| FR-11 | Key Rotation | Support rotating encryption keys / re-wrapping Data Encryption Keys (DEKs) without silently corrupting historical backups. | Phase 4, 8 |
| FR-12 | CLI Management & Diagnostics | Provide intuitive CLI commands, interactive confirmations for destructive operations, and `progit doctor` environment diagnostics. | Phase 1–7 |
| FR-13 | Desktop GUI (Future) | Provide a basic desktop GUI (Tauri 2 + React + TypeScript) reusing the core Rust libraries. | Phase 9 |

## 2. Non-Functional Requirements

- **Security:** Client-side AEAD encryption, zero plaintext secret uploads, no secrets in logs, minimal GitHub token scopes, OS keyring integration, memory zeroization.
- **Reliability:** Atomic writes, crash-safe temporary files, idempotent backup/restore operations, explicit error messages with actionable remediation.
- **Performance:** Handle projects with tens of thousands of ignored files efficiently; stream/chunk large backups rather than loading entire files into RAM.
- **Portability:** Windows 10/11, macOS (Intel & Apple Silicon), Linux (`x86_64` & `aarch64`).
- **Offline Tolerance:** Local inspection, vault status, and registry browsing work offline; sync/remote operations fail cleanly when offline.
- **No Lock-In:** Standard Git repositories + open, documented `.progit/` format.

## 3. Out of Scope (Initial Releases)

- Multi-user shared team vaults / RBAC.
- Real-time background file watching / continuous sync daemon.
- Non-GitHub Git hosts (GitLab, Bitbucket, Gitea) — keep interfaces extensible, defer implementation.
- Hosted key escrow or cloud backup relay.
