# Platform Support & Compatibility

## 1. Target Platforms

| Platform | Architectures | Tier | Notes |
|----------|--------------|------|-------|
| Windows 10 / 11 | `x86_64-pc-windows-msvc` | Tier 1 | Primary development host audited in Phase 0. Requires MSVC Build Tools for compiling Rust (and optional WebView2 for future Tauri GUI). |
| macOS | `aarch64-apple-darwin` (Apple Silicon), `x86_64-apple-darwin` (Intel) | Tier 1 | Tested via GitHub Actions CI (`macos-latest`). |
| Linux | `x86_64-unknown-linux-gnu`, `aarch64-unknown-linux-gnu` | Tier 1 / 2 | `x86_64` on CI (`ubuntu-latest`); `aarch64` supported where dependencies permit (bundled SQLite + `rustls` avoid OpenSSL/libsqlite3 mismatches). |

## 2. Platform Abstraction Matrix

| Platform | Windows | macOS | Linux | Abstraction |
|---------|---------|-------|-------|-------------|
| Config directory | `%APPDATA%\progit\ProGit\config` | `~/Library/Application Support/io.progit.ProGit` | `$XDG_CONFIG_HOME/progit` | `AppPaths` (`directories` crate) |
| Data directory (SQLite) | `%LOCALAPPDATA%\progit\ProGit\data` | `~/Library/Application Support/io.progit.ProGit` | `$XDG_DATA_HOME/progit` | `AppPaths` |
| Cache / temp | `%LOCALAPPDATA%\progit\ProGit\cache` | `~/Library/Caches/io.progit.ProGit` | `$XDG_CACHE_HOME/progit` | `AppPaths` |
| Tool Installer | `winget` (`Git.Git`, `GitHub.cli`) | `brew` (`git`, `gh`) | `apt-get` / `dnf` / `pacman` (`sudo`) | `progit_core::installer` |
| Credential storage | Windows Credential Manager | macOS Keychain | Secret Service (D-Bus / GNOME Keyring / KWallet) | `CredentialStore` (`keyring` crate) |
| File permissions | ACLs / read-only flag; no POSIX `0600` | POSIX modes (`0700`/`0600`) | POSIX modes (`0700`/`0600`) | `FilePermissions` |
| Path separators & casing | `\`, case-insensitive by default, long paths (`\\?\`), reserved names | `/`, usually case-insensitive APFS | `/`, case-sensitive | `FileSystem` (store normalized POSIX paths inside manifests) |
| Process execution | `.exe`/`.cmd` resolution via `PATH`, UTF-16 env/args | POSIX `execvp`, UTF-8 | POSIX `execvp`, UTF-8 | `ProcessRunner` (argument vectors, no shell) |
| Atomic file writes | `ReplaceFile` / atomic rename nuances (antivirus/locks) | `fsync` + `rename` | `fsync` + `rename` + dir fsync | `AtomicFs` (`tempfile::NamedTempFile::persist`) |
| Advisory locking | `LockFileEx` | `flock` | `flock` | `FileLock` |
| Symlinks | Require Developer Mode or elevated privileges | Standard | Standard | `FileSystem` (never blindly follow escaping symlinks) |

## 3. Dependency Portability Strategy

- **SQLite:** Use `rusqlite` with `bundled` feature so no system `libsqlite3` installation is required on Windows, macOS, or Linux.
- **TLS:** Use `reqwest` with `rustls-tls` (pure Rust) so **OpenSSL** is NOT required on Windows or Linux cross-builds.
- **Cryptography:** Use pure-Rust RustCrypto crates (`chacha20poly1305` / `aes-gcm`, `argon2`, `sha2`) with zero C/OpenSSL dependency.
- **Headless Linux note:** `keyring` on headless Linux servers/containers without D-Bus Secret Service requires a clear fallback warning (never silently falling back to insecure plaintext storage on disk).

## 4. Phase 0 Host Audit Snapshot

- OS: Microsoft Windows 11 Pro (`NT 10.0.26300.0`, `AMD64`)
- Rust: `1.96.0` (`x86_64-pc-windows-msvc`), `clippy` & `rustfmt` installed
- MSVC: Visual Studio Build Tools 2022 (`17.14.37827.9`)
- Git: `2.55.0.windows.3` + `git-lfs/3.7.1`
- GitHub CLI: `2.98.0` (authenticated via keyring)
- CMake: `4.4.4`
- Node.js / npm: `v24.19.0` / `11.17.0` (for future Phase 9 Tauri/React GUI)
- SQLite CLI: `3.50.6` (available on PATH)
- OpenSSL / pkg-config: Not present on PATH (not required with `rustls` + pure-Rust crypto)
