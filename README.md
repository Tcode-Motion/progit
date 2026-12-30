# ProGit (`pgh`)

**GitHub-powered Project Storage, Backup & Workspace Manager**

> **Status:** All engineering phases (0–10) implemented and verified on `main`. See [`docs/DEVELOPMENT_ROADMAP.md`](docs/DEVELOPMENT_ROADMAP.md) and [`RELEASE_CHECKLIST.md`](RELEASE_CHECKLIST.md).

## CLI Naming Distinction

| Executable | Tool |
|---|---|
| `git` | Official Git CLI |
| `gh` | Official GitHub CLI |
| `pgh` | **ProGit CLI** (this project; Cargo package remains `progit-cli`) |

## Core CLI Commands (`pgh`)

```sh
pgh --help
pgh --version

# Setup & diagnostics
pgh init [--force]
pgh doctor [--json]
pgh config show [--json]
pgh config path [--json]
pgh git version [--json]
pgh github status [--json]
pgh github login
pgh github logout
pgh setup tools [--check] [--yes] [--json]

# Project registry & Git sync
pgh project add [path] [--name <NAME>]
pgh project list [--json]
pgh project info <project> [--json]
pgh project remove <project> [--yes]
pgh sync [project] [--push] [--pull] [--fetch-only] [--json]

# Encrypted vault (.progit/), backup, verification & recovery
pgh ignored scan [project] [--json]
pgh vault init [project] [--json]
pgh vault status [project] [--json]
pgh vault verify [project] [--backup-id <ID>] [--recovery] [--json]
pgh vault rotate-passphrase [project] [--json]
pgh backup [project] [--json]
pgh restore <project> [--backup-id <ID>] [--dest <DIR>] [--recovery] [--json]
```

## Security Highlights

- **Zero-backend, user-owned:** No mandatory ProGit account, subscription, or proprietary cloud.
- **Client-side AEAD:** `XChaCha20-Poly1305` (`PGT1` binary envelope) with 192-bit CSPRNG nonces and AAD binding.
- **Key derivation & recovery:** `Argon2id` + 24-word English `BIP-39` recovery phrase wrapping the Vault Root Key (never persisted on disk).
- **Tamper detection:** Ciphertext SHA-256 + AEAD tags + reconstructed plaintext SHA-256 verified before restoring.
- **Path safety:** Rejects `..`, absolute paths, drive prefixes, and Windows reserved device names on restore.
- **Safe logging:** `unsafe_code = "forbid"`, secret redaction, never runs `gh auth token` for diagnostics.

## Desktop GUI (`apps/desktop`)

Tauri 2 + React 19 + TypeScript + Vite shell reusing the local `pgh` CLI engine over JSON IPC:

```sh
cd apps/desktop
npm install
npm run build
```

## Documentation

- [AGENTS.md](AGENTS.md) • [Architecture](docs/ARCHITECTURE.md) • [Security Model](docs/SECURITY_MODEL.md)
- [Data Format](docs/DATA_FORMAT.md) • [CLI Specification](docs/CLI_SPECIFICATION.md) • [Platform Support](docs/PLATFORM_SUPPORT.md)
- [Roadmap](docs/DEVELOPMENT_ROADMAP.md) • [Decisions](docs/DECISIONS.md) • [Changelog](docs/CHANGELOG.md)
- [Known Limitations](docs/KNOWN_LIMITATIONS.md) • [Release Checklist](RELEASE_CHECKLIST.md)

## License

Dual-licensed under MIT OR Apache-2.0.
