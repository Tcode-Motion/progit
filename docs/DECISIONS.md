# Architecture Decision Records (ADR)

## ADR-0001: Primary Language — Rust (Stable)
- **Status:** Accepted (Phase 0)
- **Context:** ProGit needs strong memory safety, reliable cross-platform native binaries, first-class cryptography libraries, and seamless future integration with Tauri 2.
- **Decision:** Use stable Rust pinned via `rust-toolchain.toml` (`1.96.0`), with `unsafe_code = "forbid"` at the workspace level.
- **Consequences:** Slightly longer compile times, but strong compile-time safety, predictable binaries, and zero runtime VM dependency for users.

## ADR-0002: CLI-First with Modular Workspace Crates
- **Status:** Accepted (Phase 0)
- **Context:** ProGit starts as a CLI tool and will later add a Tauri 2 + React + TypeScript desktop GUI.
- **Decision:** Structure as a 10-crate Cargo workspace (`progit-cli` plus 9 focused library crates). Business logic never lives in `progit-cli`.
- **Consequences:** Clean separation of concerns, faster incremental checks, and direct reuse by the future Tauri backend.

## ADR-0003: Actual Git CLI Over Exclusive `libgit2`
- **Status:** Accepted (Phase 0)
- **Context:** Users rely on existing Git configs, credential helpers, SSH keys, commit signing, and Git LFS.
- **Decision:** Use the system `git` CLI via argument-vector execution for primary Git operations. Evaluate `git2` only later if a narrow, proven bottleneck warrants it.
- **Consequences:** Maximum fidelity with user environments and fewer C build dependencies; requires parsing machine-readable `git` outputs (`--porcelain=v2 -z`).

## ADR-0004: AEAD Cipher Suite & Argon2id Parameters
- **Status:** **Accepted (Phase 4)**
- **Decision:** Use **`XChaCha20-Poly1305`** (192-bit CSPRNG nonce via `OsRng`) as the v1 AEAD cipher suite inside the `PGT1` binary envelope (magic + version + suite ID + nonce + ciphertext + tag), binding header bytes and vault/slot/object context in Associated Data (AAD).
- **KDF:** **Argon2id** (`argon2` crate, default `64 MiB` memory, `3` iterations, `1` lane, unique 16-byte random salt per slot).
- **Recovery Credential:** 24-word English **BIP-39** mnemonic (`bip39` crate, 256 bits of CSPRNG entropy) wrapping the Vault Root Key (VK) in a separate recovery slot. Never persisted on disk.

## ADR-0005: Dependency Evaluation & Portability Strategy
- **Status:** Accepted for Planning (Phase 0 — crates added per phase)
- **Decision:** Evaluate and prefer pure-Rust, MIT/Apache-2.0 licensed, actively maintained crates:

| Area | Selected Candidate | Rationale |
|------|--------------------|-----------|
| CLI | `clap` (derive) | Standard, ergonomic, completions support |
| Async | `tokio` | Industry standard, required by `reqwest` & Tauri |
| Serialization | `serde`, `serde_json` | Standard, safe |
| SQLite | `rusqlite` (`bundled`) | Zero system SQLite dependency, simple sync API (avoids async SQLite complexity of `sqlx` for local single-user DB) |
| HTTP / GitHub API | `reqwest` (`rustls-tls`) | Pure-Rust TLS; eliminates OpenSSL build requirement |
| AEAD Crypto | `chacha20poly1305` (or `aes-gcm`) | RustCrypto audited crates |
| KDF | `argon2` | RustCrypto Argon2id implementation |
| Secret Hygiene | `zeroize`, `secrecy` | Prevents accidental secret logging and clears RAM on drop |
| OS Keyring | `keyring` | Native Credential Manager / Keychain / Secret Service |
| Hashing | `sha2` | Standard SHA-256 integrity checks |
| IDs | `uuid` (v4) | Globally unique project/vault/backup IDs |
| Logging | `tracing`, `tracing-subscriber` | Structured logging with redaction layers |
| Errors | `thiserror` (libs), `anyhow` (CLI) | Idiomatic typed library errors + rich CLI context |
| Temp Files | `tempfile` | Cross-platform safe temp files & atomic persist |
| Paths | `directories` | Standard XDG / AppData / Library paths |

## ADR-0006: `.progit/` Git Commit Strategy
- **Status:** **Proposed / Open (Decide in Phase 5)**
- **Options:**
  1. Dedicated orphan branch (e.g., `progit-vault`) keeping source history clean.
  2. Regular `.progit/` directory committed on the default/active branch.
  3. Git notes / refs.
- **Note:** Trade-offs involve visibility on GitHub, clone size, branch protection rules, and merge conflicts. Must be decided explicitly before Phase 5 implementation.
