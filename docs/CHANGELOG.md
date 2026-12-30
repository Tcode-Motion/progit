# Changelog

All notable changes to ProGit will be documented in this file.
Format follows [Keep a Changelog](https://keepachangelog.com/en/1.1.0/) and [Semantic Versioning](https://semver.org/spec/v2.0.0.html).

## [Unreleased]

### Phase 0 — 2026-12-30
#### Added
- Complete environment and toolchain audit (Windows 11 Pro, Rust 1.96.0, MSVC Build Tools 2022, Git 2.55.0, Git LFS 3.7.1, GitHub CLI 2.98.0, CMake 4.4.4, Node.js 24.19.0, SQLite CLI 3.50.6).
- Initialized Cargo workspace (`Cargo.toml`, `rust-toolchain.toml`, `.gitignore`, `.editorconfig`) with 10 modular crates (`progit-cli`, `progit-core`, `progit-config`, `progit-storage`, `progit-security`, `progit-git`, `progit-github`, `progit-vault`, `progit-backup`, `progit-restore`).
- Created `.github/workflows/ci.yml` cross-platform CI workflow (Linux, Windows, macOS).
- Created directory scaffolding for `config/`, `scripts/`, `tests/{integration,security,fixtures}/`, and `examples/`.
- Created permanent project context and architecture documentation (`AGENTS.md`, `README.md`, and 12 documents under `docs/`).

#### Notes
- Phase 0 only: no application features, encryption routines, or destructive workflows have been implemented.
