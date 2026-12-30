# Final Pre-Release Project Audit

**Date:** 2026-12-30  
**Repository:** `https://github.com/Tcode-Motion/progit`  
**CLI Executable:** `pgh` (package `progit-cli`)

## 1. Completed & Verified Functionality

- **Core workspace (`progit-core`, `progit-config`, `progit-storage`):** OS path resolution, atomic writes, permission checks, argv-safe process runner, secret redaction, TOML config v1 with validation/migration, SQLite storage v2 (`schema_migrations`, `app_metadata`, `projects`) with WAL & `PRAGMA integrity_check`.
- **Git & GitHub integration (`progit-git`, `progit-github`):** Real `git` CLI discovery/version/LFS, `--porcelain=v2 -z` status & ignored-file listing, safe `fetch`/`push`/`pull --ff-only`/`ls-remote`/`clone_repo`, `gh` CLI discovery/status/login/logout, pure-Rust `GithubApiClient` (`reqwest` + `rustls-tls`, `secrecy`).
- **Vault, Backup, Restore & Rotation (`progit-security`, `progit-vault`, `progit-backup`, `progit-restore`):** `XChaCha20-Poly1305` (`PGT1` envelope + AAD), `Argon2id` (64 MiB / 3 / 1), `BIP-39` 24-word recovery phrases, `SHA-256`, multi-chunk backup (16 MiB), full integrity & tamper verification, path traversal & Windows reserved-name guards, mandatory pre-deletion verification gate, passphrase rotation.
- **CLI (`pgh`):** `init`, `doctor`, `config show/path`, `git version`, `github status/login/logout`, `setup tools`, `project add/list/info/remove`, `sync`, `ignored scan`, `vault init/status/verify/rotate-passphrase`, `backup`, `restore`.
- **Desktop GUI (`apps/desktop/`):** Tauri 2 + React 19 + TypeScript + Vite with 15 real screens and explicit allowlisted IPC invoking `pgh --json` via protected `stdin` pipe (no arbitrary shell execution).

## 2. Issues Found & Fixed During This Audit

1. **SQLite Security Advisory (`RUSTSEC-2026-0459` / `CVE-2026-119375`, Medium 6.8):** `rusqlite 0.32.1` bundled `libsqlite3-sys 0.30.1`. **Fixed:** upgraded `rusqlite` to `0.44.0` (`libsqlite3-sys 0.41.0`). Re-ran full test suite (43/43 pass) and `cargo audit` (**0 vulnerabilities**).
2. **Tauri IPC Hardening:** Replaced generic `run_pgh_json(args: Vec<String>)` with 19 explicit allowlisted Tauri commands using discrete argument vectors and protected `stdin` secret piping + `zeroize`.
3. **CI Workflow Coverage:** Upgraded `.github/workflows/ci.yml` to add workspace `--all-targets`, `cargo audit`, and desktop frontend `npm ci && npx tsc --noEmit && npm run build`. Tightened top-level `permissions: contents: read` on both CI and release workflows.
4. **Desktop GUI Completeness:** Replaced the 4-tab placeholder shell with all 15 planned screens backed by real `pgh` IPC (zero mock data).
5. **No-Install Preview:** Added `dev-preview.ps1` and `docs/GUI_PREVIEW.md`.
6. **Logo Exploration:** Generated 12 distinct original concepts (`dark`/`light`/`mono` SVGs + contact sheet + Concept 01 AI JPG) and `branding/LOGO_CONCEPTS.md`.

## 3. Known External Blockers & Limitations

- **GitHub Actions Execution:** Blocked by account-level GitHub **Billing & plans** restriction (see `docs/GITHUB_ACTIONS_AUDIT.md`). Workflow YAML itself is repaired and locally validated.
- **`cargo-deny`:** Not installed locally (policy file `deny.toml` is committed and ready).
- **Native Tauri CLI (`tauri dev`):** Not pre-installed globally; `dev-preview.ps1 -Mode tauri` detects and instructs cleanly (`npm install -D @tauri-apps/cli@^2` inside `apps/desktop/`).
- **Destructive `pgh project remove --delete-local`:** Intentionally kept out of destructive auto-execution until owner approves final CLI UX; the underlying `evaluate_deletion_gate` safety engine is implemented and tested.
- **External Third-Party Cryptographic Audit:** Not performed; recommended prior to public `v1.0.0`.
