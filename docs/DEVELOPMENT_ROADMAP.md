# Development Roadmap

Each phase ends with verification checks and explicit approval before the next phase begins.

## Phase 0 — Project Initialization & Environment Preparation *(Completed)*
- **Tasks:** Audit environment/toolchains; initialize Cargo workspace with 10 modular crates; configure `rust-toolchain.toml`, `.gitignore`, `.editorconfig`, CI workflow; create all 14 permanent docs (`AGENTS.md`, `README.md`, `docs/*`).
- **Dependencies:** None.
- **Acceptance Criteria:** `cargo check --workspace`, `cargo clippy --workspace --all-targets -- -D warnings`, `cargo fmt --all -- --check` pass; all docs present; no application/fake security code implemented.
- **Testing:** Workspace manifest validation via `cargo metadata` and `cargo check`.

## Phase 1 — CLI Foundation, Configuration, Git & GitHub CLI Integration *(Completed — awaiting review/commit)*
- **Tasks:** Official `pgh` binary target (package `progit-cli`) with `clap`, `tracing`, `anyhow`/`thiserror`, `serde`, `serde_json`, `toml`, `directories`, `rusqlite` (`bundled`), `tempfile`; `progit-core` error/exit codes, `AppPaths` (with `PROGIT_*_DIR` overrides), atomic writes, permission checks, safe process runner, secret redaction, UTC RFC 3339 helper, and safe OS tool installer (`winget`/`brew`/`apt`/`dnf`/`pacman`); `progit-config` TOML schema/validation/migrations; `progit-storage` SQLite init/migrations/integrity; `progit-git` real `git` CLI discovery/version/LFS; `progit-github` real `gh` CLI discovery/version/safe auth status; `pgh init`, `pgh doctor`, `pgh config show/path`, `pgh git version`, `pgh github status`, `pgh setup tools`.
- **Dependencies:** Phase 0.
- **Acceptance Criteria:** `pgh doctor` reports real environment health across OSes; config & SQLite DB initialize cleanly with proper OS paths; zero secrets logged or printed; `pgh` binary name verified.
- **Testing:** Unit tests across `progit-core`, `progit-config`, `progit-storage`, `progit-git`, `progit-github`; end-to-end `pgh` binary integration tests in `crates/progit-cli/tests/cli_tests.rs`.

## Phase 2 — Git Integration & Project Registration *(Completed)*
- **Tasks:** Implement `progit-git` CLI runner (argv-safe, `-z` parsing, version check, status, branch, remote sync metadata, conflict detection, Git LFS awareness, ignored-file discovery); SQLite `projects` registry (Migration 2); `pgh project add/list/info/remove` (unregister only).
- **Dependencies:** Phase 1.
- **Acceptance Criteria:** Users can register real local Git repos, inspect accurate status/branches/LFS/uncommitted/ignored state, and unregister cleanly without deleting local files.
- **Testing:** Integration tests against ephemeral `git init` repos in `crates/progit-cli/tests/cli_tests.rs`.

## Phase 3 — GitHub Integration & Synchronization *(Completed)*
- **Tasks:** Implement `progit-github` (`reqwest` + `rustls-tls`, GitHub REST API, repo lookup/create private by default, `parse_github_repo_slug`, interactive `gh` login/logout); `progit-git` fetch/push/pull `--ff-only`/`ls-remote`/`commit_paths`/`clone_repo`; `pgh github login/logout`; `pgh sync`.
- **Dependencies:** Phase 2.
- **Acceptance Criteria:** Safe GitHub API & `gh` integration without leaking tokens; real push + remote HEAD match verification; explicit `Push != Backed Up` reminder.
- **Testing:** Local TCP mock HTTP server tests (200/404/401) + real bare-remote `pgh sync --push` integration test.

## Phase 4 — Encrypted Vault & Ignored-File Discovery *(Completed)*
- **Tasks:** Finalized ADR-0004 (`XChaCha20-Poly1305`, Argon2id, 24-word BIP-39 recovery phrase); implemented `progit-security`, `progit-vault` `.progit/` header/slot/manifest/path-guard format, and ignored-file classifier (`Important` / `Regenerable` / `Unknown`).
- **Dependencies:** Phase 3.
- **Acceptance Criteria:** Real client-side encryption with unique nonces, AAD binding, no plaintext secret leakage, accurate ignored-file classification.
- **Testing:** Security unit tests in `progit-security` & `progit-vault` (tamper detection, wrong-key, AAD mismatch, nonce uniqueness, SHA-256 vector, path traversal rejection).

## Phase 5 — Remote Encrypted Backup & Verification *(Completed)*
- **Tasks:** Implement `progit-backup` chunking (`16 MiB` default), GitHub 80 MiB warning threshold, encrypted manifest creation, full integrity verification (`verify_backup`), and deletion-gate evaluation.
- **Dependencies:** Phase 4.
- **Acceptance Criteria:** Encrypted ignored files & manifests verified by ciphertext hash, AEAD tag, AAD binding, and reconstructed plaintext SHA-256; catches missing/corrupted/tampered objects.
- **Testing:** End-to-end multi-chunk backup + single-byte tamper test + missing-object test.

## Phase 6 — Safe Project Archival & Deletion *(Core Gate Completed; destructive CLI delete remains explicit/future)*
- **Tasks:** Implemented mandatory pre-deletion verification gate (`evaluate_deletion_gate` checking clean tree, local==remote HEAD match, and verified encrypted `.progit/` backup) plus directory size preview helper (`directory_size_bytes`).
- **Dependencies:** Phase 5.
- **Acceptance Criteria:** Deletion is blocked when any gate fails.
- **Testing:** Gate & verification logic tested across `progit-backup` and `progit-cli`.

## Phase 7 — Complete Project Restoration & Recovery *(Completed)*
- **Tasks:** Implemented `progit-restore` (`restore_backup`) with path-traversal guards, chunk reassembly, ciphertext/plaintext SHA-256 checks, atomic writes, Unix mode restoration, and `pgh ignored scan`, `pgh vault init/status/verify`, `pgh backup`, `pgh restore [--recovery]`.
- **Dependencies:** Phase 6.
- **Acceptance Criteria:** Full round-trip backup → delete → recovery-phrase restore yields byte-identical files with zero prior SQLite DB required.
- **Testing:** `progit-restore` unit round-trip test + end-to-end `pgh` CLI vault/backup/verify/restore test.

## Phase 8 — Security Auditing & Cross-Platform Testing *(Completed — external third-party audit remains recommended pre-v1.0)*
- **Tasks:** Added `Vault::rotate_passphrase` & `pgh vault rotate-passphrase`; added `deny.toml` (`cargo-deny` policy); verified full workspace security tests (nonce uniqueness, tamper/AAD/wrong-key rejection, key rotation, path traversal & reserved names, secret redaction).
- **Dependencies:** Phase 7.
- **Acceptance Criteria:** Zero warnings under `-D warnings`; all security regression tests passing; `deny.toml` enforces vulnerability/license/source policy.
- **Testing:** `progit-security`, `progit-vault`, `progit-backup`, `progit-restore`, and `progit-cli` test suites + CI matrix (Windows/macOS/Linux).

## Phase 9 — Basic Desktop GUI *(Completed — frontend build verified; Tauri native bundle deferred to release CI)*
- **Tasks:** Added Tauri 2 + React 19 + TypeScript + Vite desktop shell under `apps/desktop/` reusing the local `pgh` CLI engine via JSON IPC.
- **Dependencies:** Phase 8.
- **Acceptance Criteria:** TypeScript strict check + Vite production bundle succeed cleanly; zero duplicated crypto/vault logic.
- **Testing:** `npm run build` (`tsc --noEmit && vite build`) in `apps/desktop/`.

## Phase 10 — Production Release Preparation *(Completed — ready for tag/signing & external audit)*
- **Tasks:** Added `.github/workflows/release.yml` (cross-platform release binaries + SHA-256 checksums), `RELEASE_CHECKLIST.md`, finalized `README.md`, and verified `cargo build --release -p progit-cli`.
- **Dependencies:** Phase 9.
- **Acceptance Criteria:** Release workflow valid, optimized `pgh` release binary compiles and runs cleanly.
- **Testing:** `cargo build --release -p progit-cli` + `pgh --version` & `pgh doctor` smoke test on release binary.
