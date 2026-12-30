# CLI Specification

> **Official Executable:** `pgh` (Rust package name: `progit-cli`).  
> Tool distinction: `git` = official Git CLI, `gh` = official GitHub CLI, `pgh` = ProGit CLI.

## 1. Global Conventions

- Binary name: `pgh`
- Global flags:
  - `--json` — machine-readable JSON output where supported
  - `--quiet` / `-q` — suppress non-essential output
  - `--verbose` / `-v` — increase diagnostic verbosity (never logs secrets)
  - `--config <PATH>` — override default configuration file location
  - `--help` / `-h` and `--version` / `-V`
- **Destructive / installing operations:** Default to interactive confirmation and offer dry-run/check flags.
- **Exit codes:**
  - `0` — success (including `pgh doctor` with `OK`/`WARN` only)
  - `1` — general runtime error (including `pgh doctor` with `ERROR` checks)
  - `2` — invalid arguments / usage error
  - `3` — verification or integrity check failed
  - `4` — authentication / credential error (e.g., `pgh github status` when unauthenticated)
  - `5` — dirty working tree / unsafe state blocking action
  - `6` — user cancelled interactive confirmation

## 2. Implemented Commands (Phase 1)

| Command | Purpose |
|---------|---------|
| `pgh --help` / `pgh --version` | CLI help and version banner. |
| `pgh init [--force]` | Create OS-specific `config.toml`, initialize SQLite DB (schema v1), and create cache directory. |
| `pgh doctor [--json]` | Real diagnostics for OS, runtime, config, SQLite DB & integrity, directory permissions, `git`, `git-lfs`, and `gh` auth status (redacted; never calls `gh auth token`). |
| `pgh config show [--json]` | Show active redacted configuration (TOML by default, JSON with `--json`). |
| `pgh config path [--json]` | Print resolved `config.toml` path (all OS paths with `--json`). |
| `pgh git version [--json]` | Discover official `git` CLI, validate against `git.min_version`, and check Git LFS. |
| `pgh github status [--json]` | Discover official `gh` CLI, version, and authentication state without exposing tokens. |
| `pgh setup tools [--check] [--yes] [--json]` | Detect missing `git` / `gh`, show platform-appropriate install plan (WinGet / Homebrew / apt / dnf / pacman), ask consent before installing, and verify afterward. |

## 3. Planned Commands (Phases 2–7)

| Command | Planned Phase | Purpose |
|---------|---------------|---------|
| `pgh project add [path]` | 2 | Register an existing local project folder in the local SQLite registry. |
| `pgh project list` | 2 | List registered projects with status (active/archived, path, remote, last backup). |
| `pgh project info <project>` | 2 | Show detailed project metadata, Git status, ignored-file summary, and backup history. |
| `pgh project remove <project>` | 2, 6 | Remove a project from registry (and optionally archive/delete local files *only* after verification gates + confirmation). |
| `pgh sync [project]` | 3 | Synchronize source code with GitHub. |
| `pgh github login` / `pgh github logout` | 3 | Interactive wrapper around official `gh auth login` / `logout` flows. |
| `pgh vault status [project]` | 4–5 | Show vault header info, encryption status, snapshot count, and local/remote state. |
| `pgh backup [project]` | 5 | Discover & classify ignored files, encrypt into `.progit/`, commit/push, and verify integrity. |
| `pgh vault verify [project]` | 5 | Verify manifest authenticity, AEAD tags, SHA-256 hashes, and remote completeness. |
| `pgh restore <project\|repo-url>` | 7 | Clone repository, verify `.progit/` integrity, decrypt and restore ignored files to original paths. |
| `pgh vault recover <repo-url>` | 7 | Disaster recovery flow for a new machine using recovery credentials. |
