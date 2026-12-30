# ProGit (`pgh`)

**GitHub-powered Project Storage, Backup & Workspace Manager**

> **Status:** Phase 1 complete — CLI Foundation, Configuration, Local SQLite Storage, Git & GitHub CLI Integration.  
> Encryption, backup, archival deletion, and restore workflows are planned for Phases 4–7. See [`docs/DEVELOPMENT_ROADMAP.md`](docs/DEVELOPMENT_ROADMAP.md).

## CLI Naming Distinction

| Executable | Tool |
|---|---|
| `git` | Official Git CLI |
| `gh` | Official GitHub CLI |
| `pgh` | **ProGit CLI** (this project; Cargo package remains `progit-cli`) |

## Implemented Phase 1 Commands

```sh
pgh --help
pgh --version

pgh init                  # Create config.toml, SQLite DB (schema v1), and cache dir
pgh init --force          # Reset config.toml to defaults

pgh doctor                # Real environment, config, DB, Git, and gh diagnostics
pgh doctor --json         # Structured JSON diagnostics

pgh config show           # Show active TOML config (redacted)
pgh config show --json    # Show active config as JSON (redacted)
pgh config path           # Print config.toml path (--json for all OS paths)

pgh git version           # Discover official git CLI, check min version & Git LFS
pgh github status         # Discover official gh CLI & safe login status (no tokens)

pgh setup tools --check   # Preview safe install plan for missing git/gh
pgh setup tools           # Prompt user before installing missing git/gh
```

## Configuration & Database Locations

ProGit uses standard OS directories (overridable via `PROGIT_CONFIG_DIR`, `PROGIT_DATA_DIR`, and `PROGIT_CACHE_DIR`):

| Platform | Config (`config.toml`) | Data (`progit.db`) |
|---|---|---|
| Windows | `%APPDATA%\progit\ProGit\config\` | `%LOCALAPPDATA%\progit\ProGit\data\` |
| macOS | `~/Library/Application Support/io.progit.ProGit/` | `~/Library/Application Support/io.progit.ProGit/` |
| Linux | `$XDG_CONFIG_HOME/progit/` | `$XDG_DATA_HOME/progit/` |

The SQLite database uses versioned transactional migrations (`schema_migrations`, `app_metadata`) and **never** stores plaintext API tokens or encryption keys.

## Documentation Index

- [Project Identity](docs/PROJECT_IDENTITY.md)
- [Product Requirements](docs/PRODUCT_REQUIREMENTS.md)
- [Architecture](docs/ARCHITECTURE.md)
- [Security Model](docs/SECURITY_MODEL.md)
- [Git & GitHub Integration](docs/GIT_GITHUB_INTEGRATION.md)
- [Data Format (`.progit/`)](docs/DATA_FORMAT.md)
- [CLI Specification](docs/CLI_SPECIFICATION.md)
- [Platform Support](docs/PLATFORM_SUPPORT.md)
- [Development Roadmap](docs/DEVELOPMENT_ROADMAP.md)
- [Architecture Decisions](docs/DECISIONS.md)
- [Changelog](docs/CHANGELOG.md)
- [Known Limitations & Open Questions](docs/KNOWN_LIMITATIONS.md)

## Development Verification

```sh
cargo fmt --all -- --check
cargo check --workspace
cargo clippy --workspace --all-targets -- -D warnings
cargo test --workspace
```

## License

Dual-licensed under MIT OR Apache-2.0.
