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

## Phase 4 — Encrypted Vault & Ignored-File Discovery
- **Tasks:** Finalize ADR-0004 (AEAD suite & Argon2id params); implement `progit-security` (AEAD, Argon2id, CSPRNG, 18–24 word recovery credential, `zeroize`/`secrecy`, redaction, `tempfile`); ignored-file discovery & classification rules; `progit-vault` header/manifest/object format; `progit vault status`.
- **Dependencies:** Phase 3.
- **Acceptance Criteria:** Real client-side encryption with unique nonces, AAD binding, encrypted manifests, no plaintext secret leakage, accurate ignored-file classification.
- **Testing:** Security test suite in `tests/security/` (known-answer tests, tamper detection, wrong-key rejection, nonce uniqueness, memory/log redaction checks, path traversal rejection).

## Phase 5 — Remote Encrypted Backup & Verification
- **Tasks:** Implement `progit-backup` chunking, `.progit/` staging/commit strategy (ADR-0006), GitHub push/sync, snapshot history, and `progit backup` / `progit vault verify`.
- **Dependencies:** Phase 4.
- **Acceptance Criteria:** Encrypted ignored files & manifests pushed inside `.progit/`; full remote verification catches missing, corrupted, or tampered objects; clear warnings for GitHub file-size limits.
- **Testing:** End-to-end backup + corrupt-blob tamper tests + multi-snapshot history tests.

## Phase 6 — Safe Project Archival & Deletion
- **Tasks:** Implement mandatory pre-deletion verification gate (clean tree, remote HEAD match, LFS uploaded, `.progit/` verified), `--dry-run` preview, disk-space reclamation report, interactive confirmation, and archived status in SQLite.
- **Dependencies:** Phase 5.
- **Acceptance Criteria:** Impossible to delete via ProGit when any gate fails; dry-run shows exact space to be reclaimed; successful archive preserves full metadata in registry.
- **Testing:** Safety-gate failure tests (dirty file, unpushed commit, missing ignored file, unverified vault, bad confirmation).

## Phase 7 — Complete Project Restoration & Recovery
- **Tasks:** Implement `progit-restore` clone, manifest decryption, path-traversal guards, chunk reassembly, SHA-256 verification, ignored-file placement (preserving modes on Unix), `progit restore`, and `progit vault recover` (new-machine flow).
- **Dependencies:** Phase 6.
- **Acceptance Criteria:** Full round-trip archive → delete → restore yields byte-identical source & ignored files; recovery succeeds on a clean machine with zero prior SQLite DB using only repo URL + recovery phrase.
- **Testing:** Byte-for-byte round-trip tests; simulated clean-machine recovery tests; malicious-manifest path-traversal tests.

## Phase 8 — Security Auditing & Cross-Platform Testing
- **Tasks:** External/internal threat-model review, `cargo audit` & `cargo deny`, fuzzing manifest/framing parsers, full Windows/macOS/Linux matrix testing, key rotation verification, documentation audit.
- **Dependencies:** Phase 7.
- **Acceptance Criteria:** Zero known high/critical vulnerabilities; all security & integration tests green on Windows, macOS, and Linux; updated docs & threat model.
- **Testing:** CI matrix + fuzz targets + dependency audit + recovery drills.

## Phase 9 — Basic Desktop GUI
- **Tasks:** Add Tauri 2 + React + TypeScript desktop app reusing existing Rust library crates; dashboard for registered/archived projects, disk-space reclaimed, backup/restore workflows, and vault status.
- **Dependencies:** Phase 8.
- **Acceptance Criteria:** GUI wraps core engine cleanly without duplicating business logic; matches CLI security guarantees.
- **Testing:** Frontend component tests + Tauri IPC integration tests + cross-platform packaging checks.

## Phase 10 — Production Release Preparation
- **Tasks:** Release binaries (signed/checksummed), installers/package-manager manifests (winget, Homebrew, Cargo), user documentation/guides, final changelog, v1.0.0 release checklist.
- **Dependencies:** Phase 9 (or CLI-first v1.0 milestone if GUI ships separately).
- **Acceptance Criteria:** Reproducible release builds, verified checksums, tested clean install/upgrade/uninstall paths on all target OSes.
