# CLI Specification

> **Status:** Draft (Phase 0). Command surface is planned and will be implemented incrementally starting in Phase 1.

## 1. Global Conventions

- Binary name: `progit`
- Global flags:
  - `--json` — machine-readable JSON output where applicable
  - `--quiet` / `-q` — suppress non-essential output
  - `--verbose` / `-v` — increase diagnostic verbosity (never logs secrets)
  - `--config <path>` — override default configuration file location
  - `--help` / `-h` and `--version` / `-V`
- **Destructive operations:** Always default to interactive confirmation and offer `--dry-run`. Non-interactive confirmation requires an explicit flag (e.g., `--yes`) and **never** bypasses safety verification gates.
- **Exit codes:**
  - `0` — success
  - `1` — general runtime error
  - `2` — invalid arguments / usage error
  - `3` — verification or integrity check failed
  - `4` — authentication / credential error
  - `5` — dirty working tree / unsafe state blocking action
  - `6` — user cancelled interactive confirmation

## 2. Planned Command Hierarchy

| Command | Phase | Purpose |
|---------|-------|---------|
| `progit init` | 1, 4 | Initialize ProGit local config/DB; optionally initialize a vault in a project repository. |
| `progit project add [path]` | 2 | Register an existing local project folder in the local SQLite registry. |
| `progit project list` | 2 | List registered projects with status (active/archived, path, remote, last backup). |
| `progit project info <project>` | 2 | Show detailed project metadata, Git status, ignored-file summary, and backup history. |
| `progit project remove <project>` | 2, 6 | Remove a project from ProGit's registry (and optionally archive/delete local files *only* after verification gates + confirmation). |
| `progit sync [project]` | 3 | Synchronize source code with GitHub (inspect status, fetch/pull/push, conflict checks). |
| `progit backup [project]` | 5 | Discover & classify ignored files, encrypt into `.progit/`, commit/push, and verify integrity. |
| `progit restore <project\|repo-url>` | 7 | Clone repository, verify `.progit/` integrity, decrypt and restore ignored files to original paths. |
| `progit vault status [project]` | 4–5 | Show vault header info, encryption status, snapshot count, and local/remote state. |
| `progit vault verify [project]` | 5 | Verify manifest authenticity, AEAD tags, SHA-256 hashes, and remote completeness. |
| `progit vault recover <repo-url>` | 7 | Disaster recovery flow for a new machine using recovery credentials (no prior local registry needed). |
| `progit github login` | 3 | Authenticate with GitHub (prefers `gh` CLI or secure keyring storage). |
| `progit github status` | 3 | Show active GitHub auth source, user identity, token scopes, and rate limit status. |
| `progit doctor` | 1 | Audit environment: Rust/binary version, `git`, `git-lfs`, `gh`, SQLite DB health, OS keyring availability, and permissions. |

## 3. Evaluation Notes on Naming & Arguments

- `project remove` handles both unregistering (`--unregister-only`) and safe local deletion after backup verification (`--delete-local`, or a future alias `progit project archive` if UX testing prefers separation — tracked in `docs/KNOWN_LIMITATIONS.md`).
- `<project>` accepts project ID, unique alias/name, or current working directory when omitted.
- Consider adding `progit vault rotate-key` in Phase 4/8 once key-rotation UX is finalized.
- Consider adding `progit ignored scan [project]` as a read-only preview helper in Phase 4 so users can inspect classification rules before encrypting.
