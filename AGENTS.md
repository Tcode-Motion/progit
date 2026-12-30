# AGENTS.md — Permanent Instructions for AI Coding Agents

Read this file and the relevant documents under `docs/` **before** making any change to the ProGit repository.

## 1. Product Summary

- **Name:** ProGit
- **Category:** GitHub-powered Project Storage, Backup & Workspace Manager
- **Platforms:** Windows 10/11, macOS (Intel & Apple Silicon), Linux (`x86_64` & `aarch64`)
- **Interface:** CLI-first (`pgh`), future desktop GUI via Tauri 2 + React + TypeScript
- **CLI Naming Distinction:**
  - `git` = Official Git CLI
  - `gh` = Official GitHub CLI
  - `pgh` = ProGit CLI executable (Cargo package remains `progit-cli`)
- **Language:** Rust (stable, pinned in `rust-toolchain.toml`)
- **Zero-backend principle:** No mandatory ProGit account, subscription, proprietary cloud, or ProGit-operated server. Users own their GitHub repositories, recovery credentials, and encrypted backups.

## 2. Core Problem

Developers often have hundreds of local projects occupying 10–20 GB each, while actual source code is only a few MB. The rest is generated artifacts, build outputs, caches, and dependencies. ProGit lets users sync source code to GitHub, **encrypt and back up important Git-ignored files** (e.g., `.env`, local configs, signing keys, assets) inside a hidden `.progit/` directory in each managed repository, verify integrity, safely delete local copies to reclaim disk space, and restore everything cleanly later—including on a new machine.

## 3. Required Reading Before Editing

| Topic | Document |
|-------|----------|
| Product identity & philosophy | `docs/PROJECT_IDENTITY.md` |
| Feature requirements | `docs/PRODUCT_REQUIREMENTS.md` |
| Workspace & crate architecture | `docs/ARCHITECTURE.md` |
| Threat model & cryptography | `docs/SECURITY_MODEL.md` |
| Git & GitHub strategy | `docs/GIT_GITHUB_INTEGRATION.md` |
| `.progit/` vault format | `docs/DATA_FORMAT.md` |
| CLI commands & UX | `docs/CLI_SPECIFICATION.md` |
| OS compatibility & abstractions | `docs/PLATFORM_SUPPORT.md` |
| Phased roadmap & acceptance criteria | `docs/DEVELOPMENT_ROADMAP.md` |
| Architecture Decision Records | `docs/DECISIONS.md` |
| Development history | `docs/CHANGELOG.md` |
| Constraints & open questions | `docs/KNOWN_LIMITATIONS.md` |

## 4. Non-Negotiable Engineering & Security Rules

1. **No fake implementations or placeholder security:** Never stub encryption, hashing, signing, verification, or destructive safeguards with mock/no-op code that appears to succeed.
2. **No custom cryptography:** Use vetted, audited Rust crates (`chacha20poly1305` or `aes-gcm`, `argon2`, `sha2`, `rand`, `zeroize`, `secrecy`).
3. **`.progit/` is NOT a security boundary:** Being hidden is purely usability. Ciphertexts and manifests must remain confidential and tamper-evident even if an attacker downloads the entire repository.
4. **Never leak secrets:** Never log, print, commit, or persist plaintext encryption keys, recovery phrases, or GitHub tokens. Never commit `.env`, `*.key`, `*.recovery`, or `*.db` files.
5. **No `unsafe` code:** Workspace enforces `unsafe_code = "forbid"`. Any future justified exception requires an ADR in `docs/DECISIONS.md`.
6. **Actual Git CLI first:** Use the system `git` binary for primary Git operations (status, branch, commit, push, pull, LFS, ignored-file discovery). Evaluate `git2` only where demonstrably necessary.
7. **Push ≠ Backed Up:** Never assume a successful `git push` means important Git-ignored files are backed up. Verification must check both Git sync state and encrypted `.progit/` manifest integrity.
8. **Safe deletion gate:** Never delete local project directories without passing all pre-deletion verification checks and obtaining explicit user confirmation (unless a documented, explicit non-interactive flag is passed after verification succeeds).
9. **Minimal GitHub permissions & optional `gh` auth:** Prefer the safest supported authentication flow; do not require users to create overly broad PATs when `gh` CLI auth or fine-grained tokens suffice.
10. **Cross-platform by design:** Do not hardcode path separators, home directories, shell syntax, or OS-specific permission bits outside the platform abstraction layer in `progit-core`.
11. **No unnecessary backend:** Do not introduce servers, telemetry, analytics, or proprietary cloud dependencies.
12. **Record decisions & uncertainties:** Log approved architectural changes in `docs/DECISIONS.md`, record open questions in `docs/KNOWN_LIMITATIONS.md`, and update `docs/CHANGELOG.md`.

## 5. Development Workflow

- Keep edits strictly scoped to the current approved phase in `docs/DEVELOPMENT_ROADMAP.md`.
- Always verify changes with:
  - `cargo fmt --all -- --check`
  - `cargo clippy --workspace --all-targets -- -D warnings`
  - `cargo test --workspace`
- Maintain clean separation between **ProGit's own source repository** and the **`.progit/` vault directory** that ProGit creates inside *managed* user repositories.
- Ask for explicit approval before advancing to a new phase or making irreversible/destructive changes.
