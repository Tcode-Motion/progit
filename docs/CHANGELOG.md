# Changelog

All notable changes to ProGit will be documented in this file.
Format follows [Keep a Changelog](https://keepachangelog.com/en/1.1.0/) and [Semantic Versioning](https://semver.org/spec/v2.0.0.html).

## [Unreleased]

## [0.1.1] — 2026-12-31
#### Added
- **Interactive `pgh` Launcher Mode (`pgh` / `pgh launcher` / `scripts/ProGit-Launcher.bat`):** colorful single-screen menu automatically grouped by parent folder, green/yellow/red `.progit/` backup badges (`[BK:OK]`, `[BK:EMPT]`, `[NO BK]`), live `LOCAL`/`CLOUD` counts, and real repo numbers.
- **Hidden Git Ref Vault Storage (`refs/progit/vault`):** `progit-git` commits `.progit/` using an isolated temporary `GIT_INDEX_FILE` and `-c core.autocrlf=false` (binary-safe on Windows/macOS/Linux), keeping `main`'s file tree, commit log, and GitHub Branches tab completely clean.
- **Automated Sequential Backup/Push (`[B]` → `0`):** fast metadata-only shallow clones (`--no-checkout --filter=blob:none`), live visual progress bar, private-only default, explicit `yes` confirmation for public repos, and Enter-to-auto-generate strong 24-word batch passphrase.
- **Zero-Account 64-Character Workspace Key:** `pgh key generate --sync`, `pgh key sync`, `pgh key login`, launcher **`[W]`** menu, and Desktop Launchpad **Connect & Sync** bar (384-bit `OsRng`, `XChaCha20-Poly1305` + `Argon2id` + GitHub-login AAD binding inside private `<you>/progit-workspace`).
- **One-Command Desktop Launch (`pgh gui`):** auto-discovers installed `progit-desktop` or starts `dev-preview.ps1 -Mode tauri`.
- **Launcher Menus:** `[E]` Edit Project (with GitHub URL validation, `gh repo view` verification, local `origin` update & duplicate detection), `[K]` Security & Keys, `[S]` Git Sync Check, `[G]` GitHub Account, `[H]` colorful Help.
- **Cross-Platform Desktop GUI Installers in CI:** `.github/workflows/release.yml` builds Windows `x86_64` (`.msi` / NSIS `.exe`), macOS ARM64 (`.dmg`), and Linux `x86_64` (`.AppImage` / `.deb`) + `.sha256` checksums alongside all 3 `pgh` CLI binaries.
- `docs/COMMANDS_REFERENCE.md`, `docs/CODE_SIGNING.md`, `docs/RESTORE_PROOF.md`, `scripts/test-restore-proof.ps1`, and `docs/images/progit-demo.gif`.

#### Fixed
- Root-fixed Windows `os error 267` (`The directory name is invalid`) and `\\?\` verbatim path handling in `progit-core` (`clean_verbatim_path` + `is_dir()` check in `run_command_impl`), `progit-storage`, `progit-git`, `progit-cli`, and Tauri Desktop (`open_in_explorer`, `git_clone_and_register`).
- Fixed UTF-8 BOM parsing in `pgh import-registry` for PowerShell 5.1-generated `projects_registry.json`.
- Fixed Desktop GUI defaulting to a `CLOUD` project, redundant `refreshAll` loop, and missing dismiss button on error banner.
- Fixed `clippy::useless_borrows_in_formatting` in `apps/desktop/src-tauri/src/main.rs`.

#### Security
- `progit-security`: enforced safe Argon2id parameter bounds (`memory_kib` 8 MiB–1 GiB, `iterations` 1–20, `parallelism` 1–16) to prevent header-driven OOM/CPU DoS.
- `progit-restore`: added pre-write symlink-component escape rejection and `Zeroizing<Vec<u8>>` plaintext buffers.

## [0.1.0] — 2026-12-30
- Initial public GPL-3.0 release (CLI binaries for Windows `x86_64`, macOS ARM64, and Linux `x86_64`).

### Phase 10 — 2026-12-30
#### Added
- `.github/workflows/release.yml` cross-platform release workflow building `pgh` for Linux, macOS (Apple Silicon), and Windows with SHA-256 checksums.
- `RELEASE_CHECKLIST.md` for pre-v1.0.0 verification and third-party security audit tracking.
- Updated `README.md` with complete CLI, security, and desktop GUI documentation.
- Verified optimized release build (`cargo build --release -p progit-cli`).

### Phase 9 — 2026-12-30
#### Added
- `apps/desktop/`: Tauri 2 + React 19 + TypeScript + Vite desktop GUI scaffold (`Projects`, `Encrypted Vault`, `Diagnostics`, `CLI Reference`).
- `apps/desktop/src-tauri/`: Tauri 2 backend shell bridging IPC calls to local `pgh --json` (zero duplicated business logic or backend servers).
- Verified TypeScript typecheck and Vite production build (`npm run build`).

### Phase 8 — 2026-12-30
#### Added
- `progit-vault`: `Vault::rotate_passphrase` re-wraps the Vault Root Key with a fresh Argon2id salt while preserving the BIP-39 recovery slot.
- `pgh vault rotate-passphrase` CLI command.
- `deny.toml` security and license policy configuration for `cargo-deny` (denying vulnerabilities, yanked crates, wildcards, and unknown registries).
- Key-rotation security regression test confirming old passphrase fails, new passphrase unlocks identical VK, and recovery phrase remains valid.

### Phases 6–7 — 2026-12-30
#### Added
- `progit-restore`: verified decryption and safe restoration engine (`restore_backup`) enforcing strict relative path validation, ciphertext SHA-256 verification, AEAD decryption with AAD binding, plaintext SHA-256 verification before write, atomic writes, and Unix mode restoration.
- `pgh` CLI commands: `pgh ignored scan`, `pgh vault init`, `pgh vault status`, `pgh vault verify`, `pgh backup`, and `pgh restore [--recovery] [--dest]`.
- Added end-to-end CLI round-trip test: `ignored scan` → `vault init` → `backup` → `vault verify` → delete `.env` → `restore --recovery` → byte-identical `.env`.

### Phase 5 — 2026-12-30
#### Added
- `progit-backup`: multi-chunk `XChaCha20-Poly1305` encrypted backup creation (`create_backup`), encrypted manifest loading (`load_manifest`), full cryptographic & SHA-256 verification (`verify_backup`), mandatory pre-deletion verification gate (`evaluate_deletion_gate`), and directory size calculation.
- Added end-to-end backup → multi-chunk verify → single-byte tamper detection → missing-object detection tests.

### Phase 4 — 2026-12-30
#### Added
- `progit-security`: real audited `XChaCha20-Poly1305` AEAD (`PGT1` binary envelope with AAD binding), `Argon2id` KDF, `SHA-256` hashing, `bip39` 24-word recovery phrases, `OsRng` CSPRNG, and `zeroize`/`secrecy` memory-clearing wrappers.
- `progit-vault`: `.progit/vault.json` header format with dual wrapped Vault Root Key slots (`passphrase` + `recovery`), encrypted manifest & chunk schema, strict path-traversal and Windows reserved-name validation, and ignored-file heuristic classifier (`Important`, `Regenerable`, `Unknown`).
- Finalized ADR-0004 in `docs/DECISIONS.md`.
- Security unit tests: nonce uniqueness, wrong-key rejection, AAD transplant rejection, ciphertext tampering rejection, Argon2id/BIP-39 round-trip, SHA-256 known vector, path traversal & reserved name rejection, and ignored-file classification.

### Phase 3 — 2026-12-30
#### Added
- `progit-git`: added `fetch`, `push`, `pull_ff_only`, `remote_head_oid` (`git ls-remote`), `commit_paths`, and `clone_repo` via real Git CLI (no force-push).
- `progit-github`: added pure-Rust `GithubApiClient` (`reqwest` + `rustls-tls`, `secrecy::SecretString`) with `get_repo`, `create_repo`, `parse_github_repo_slug`, and interactive `gh auth login`/`logout` pass-throughs.
- `pgh` CLI commands: `pgh github login`, `pgh github logout`, and `pgh sync [project] [--push] [--pull] [--fetch-only] [--json]`.
- Added local TCP mock HTTP tests for GitHub API (200/404/401, no token leak) and real bare-remote `pgh sync --push` HEAD verification test.

### Phase 2 — 2026-12-30
#### Added
- `progit-core`: `run_command_in_dir` for argv-safe execution inside arbitrary project directories.
- `progit-git`: real Git CLI repository inspection (`repo.rs`) using `--porcelain=v2 --branch -z`, remote parsing, detached HEAD & ahead/behind tracking, dirty/conflict counts, `.gitattributes` LFS detection, and ignored-file listing.
- `progit-storage`: Migration 2 (`002_projects_registry`, `schema_version = 2`) with `projects` table and CRUD methods (`add_project`, `list_projects`, `find_project`, `remove_project`, `update_project_git_info`, `set_project_status`).
- `pgh` CLI commands: `pgh project add [path] [--name]`, `pgh project list [--json]`, `pgh project info <project> [--json]`, and `pgh project remove <project> [--yes]` (unregister only; never deletes local files).
- Unit tests for porcelain v2 parsing, remote/ignored parsing, and project registry CRUD; end-to-end integration test against a real ephemeral `git init` repository with spaces in its path, remote, `.gitignore`, ignored `.env`, and untracked changes.

### Phase 1 — 2026-12-30
#### Added
- Official CLI executable renamed to `pgh` (Rust package remains `progit-cli`).
- `progit-core`: `ProGitError`/`ExitCode`, `AppPaths` (OS-native via `directories` + `PROGIT_*_DIR` overrides), atomic file writes (`tempfile`), permission helpers/inspection, argv-safe process runner, `redact_secrets`, UTC RFC 3339 timestamp helper, and safe OS dependency installer planner (`winget`, `brew`, `apt-get`, `dnf`, `pacman`).
- `progit-config`: versioned TOML configuration schema (`v1`), validation, safe migration hook, atomic save/update, and redacted TOML/JSON renderers.
- `progit-storage`: bundled SQLite database (`rusqlite`), WAL mode, transactional versioned migrations (`schema_migrations`, `app_metadata`), metadata CRUD, `PRAGMA integrity_check`, and non-destructive read-only inspection.
- `progit-git`: official `git` CLI discovery, version parsing & minimum check, configurable executable path, safe execution, and Git LFS detection.
- `progit-github`: official `gh` CLI discovery, version check, and safe `gh auth status` inspection (never calls `gh auth token`; all output redacted).
- `pgh` CLI commands: `--help`, `--version`, `init`, `doctor [--json]`, `config show [--json]`, `config path [--json]`, `git version [--json]`, `github status [--json]`, and `setup tools [--check] [--yes] [--json]`.
- Unit tests across library crates and end-to-end `pgh` integration tests in `crates/progit-cli/tests/cli_tests.rs`.

### Phase 0 — 2026-12-30
#### Added
- Complete environment and toolchain audit (Windows 11 Pro, Rust 1.96.0, MSVC Build Tools 2022, Git 2.55.0, Git LFS 3.7.1, GitHub CLI 2.98.0, CMake 4.4.4, Node.js 24.19.0, SQLite CLI 3.50.6).
- Initialized Cargo workspace (`Cargo.toml`, `rust-toolchain.toml`, `.gitignore`, `.editorconfig`) with 10 modular crates (`progit-cli`, `progit-core`, `progit-config`, `progit-storage`, `progit-security`, `progit-git`, `progit-github`, `progit-vault`, `progit-backup`, `progit-restore`).
- Created `.github/workflows/ci.yml` cross-platform CI workflow (Linux, Windows, macOS).
- Created directory scaffolding for `config/`, `scripts/`, `tests/{integration,security,fixtures}/`, and `examples/`.
- Created permanent project context and architecture documentation (`AGENTS.md`, `README.md`, and 12 documents under `docs/`).

#### Notes
- Phase 0 only: no application features, encryption routines, or destructive workflows have been implemented.
