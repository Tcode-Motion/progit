# CLI Verification Report (`pgh`)

**Official Executable:** `pgh` (`target\debug\pgh.exe` / `target\release\pgh.exe`)  
**Tool Distinction:** `git` = official Git CLI • `gh` = official GitHub CLI • `pgh` = ProGit CLI

## Verified Command Matrix

| Command | Status | Verification Method |
|---|---|---|
| `pgh --help` / `pgh --version` | Verified | Integration test (`help_and_version_advertise_pgh`) + release binary smoke test (`pgh 0.1.0`) |
| `pgh init [--force]` | Verified | Creates `config.toml`, SQLite DB (schema v2), cache dir; idempotent re-run verified |
| `pgh doctor [--json]` | Verified | Real diagnostics: `11 ok, 0 warning(s), 0 error(s)` on host; distinguishes `ok`/`warn`/`error`; zero tokens leaked |
| `pgh config show [--json]` | Verified | Redacted TOML & JSON output; fails cleanly before init and on invalid TOML/future schema |
| `pgh config path [--json]` | Verified | Prints resolved OS path (`--json` emits all 5 resolved paths) |
| `pgh git version [--json]` | Verified | Real `git version 2.55.0.windows.3`, min check `2.25.0 (ok)`, LFS `3.7.1`, missing path error tested |
| `pgh github status [--json]` | Verified | Real `gh` status (`authenticated`), missing binary reports `unavailable`, never runs `gh auth token` |
| `pgh github login` / `logout` | Implemented | Delegates interactively to official `gh auth login` / `gh auth logout` (inherits stdio) |
| `pgh setup tools [--check] [--yes]` | Verified | Detects installed `git`/`gh` (`will not reinstall`) and WinGet; dry-run `--check` tested |
| `pgh project add/list/info/remove` | Verified | Real ephemeral `git init` repo with spaces, remote, `.gitignore`, dirty check, duplicate rejection, unregister without file deletion |
| `pgh sync [--push/--pull/--fetch-only]` | Verified | Real bare-remote `pgh sync --push` verified `local_head == remote_head` |
| `pgh ignored scan [--json]` | Verified | Classifies `.env` as `important`, caches as `regenerable` |
| `pgh vault init/status/verify/rotate-passphrase` | Verified | Unit + end-to-end CLI tests; passphrase rotation verified in `progit-vault` |
| `pgh backup [--json]` | Verified | Multi-chunk `XChaCha20-Poly1305` backup + tamper/missing-object detection tested |
| `pgh restore [--recovery] [--dest]` | Verified | End-to-end delete → 24-word BIP-39 recovery → byte-identical restored `.env` verified |

## Automated Checks Summary

- `cargo fmt --all -- --check` — pass
- `cargo check --workspace --all-targets` — pass
- `cargo clippy --workspace --all-targets -- -D warnings` — pass (0 warnings)
- `cargo test --workspace` — **43 passed, 0 failed** (post `rusqlite 0.44.0` upgrade)
- `cargo audit` — **0 vulnerabilities** (post `libsqlite3-sys 0.41.0` upgrade)
