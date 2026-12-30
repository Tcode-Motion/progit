# Final Security Audit Report

**Date:** 2026-12-30  
**Scope:** Full Rust workspace (`crates/*`), Tauri 2 desktop IPC (`apps/desktop/src-tauri/`), GitHub Actions workflows, and dependencies.  
**Disclaimer:** This is an internal engineering security audit — **not** an external third-party cryptographic audit.

## 1. Automated Dependency Security Tools

| Tool | Status | Result |
|---|---|---|
| `cargo audit` | **Installed & Executed** | Initially found **1 vulnerability**: `RUSTSEC-2026-0459` (`libsqlite3-sys 0.30.1`, Medium 6.8). Upgraded `rusqlite` `0.32.1` → `0.44.0` (`libsqlite3-sys 0.41.0`). **Re-run result: 0 vulnerabilities (248 dependencies scanned).** |
| `cargo deny check` | **Not installed** | `deny.toml` is configured (`vulnerability = "deny"`, `yanked = "deny"`, `wildcards = "deny"`, allowed licenses). Install via `cargo install cargo-deny` to run locally. |

## 2. Cryptographic & Key Management Review

| Control | Implementation | Status |
|---|---|---|
| AEAD Cipher | `chacha20poly1305::XChaCha20Poly1305` (192-bit CSPRNG nonce via `OsRng`) | Pass |
| KDF | `argon2::Argon2id` (default 64 MiB memory, 3 iterations, 1 lane, random 16-byte salt) | Pass |
| Recovery Phrase | 24-word English `bip39` mnemonic (256-bit OS entropy, checksum validated, never written to disk) | Pass |
| Envelope Framing | `PGT1` header (magic + version + suite ID + nonce) authenticated in AAD | Pass |
| Context Binding (AAD) | Vault ID + slot ID / relative path + chunk index bound into AAD (blocks swap/transplant attacks) | Pass |
| Integrity Verification | Ciphertext SHA-256 + AEAD tag + reconstructed plaintext SHA-256 checked before restore write | Pass |
| Memory Hygiene | `SecretKey` uses `ZeroizeOnDrop`; `SecretString` & `Zeroizing` used for secrets; `unsafe_code = "forbid"` | Pass |
| Passphrase Rotation | `Vault::rotate_passphrase` re-wraps VK with fresh Argon2id salt, preserves recovery slot | Pass |

## 3. Credential, IPC & Filesystem Review

| Area | Finding / Control | Severity | Status |
|---|---|---|---|
| Arbitrary shell execution in Tauri | Replaced generic `args: Vec<String>` command with 19 explicit allowlisted Tauri commands using discrete `Command::args` (no shell) | High (fixed) | **Fixed** |
| Secrets in CLI args / env | Tauri bridge sends passphrases/recovery phrases over a **protected `stdin` pipe** and calls `zeroize()` immediately | Medium (fixed) | **Fixed** |
| `gh` token exposure | `pgh` never executes `gh auth token` for diagnostics; `redact_secrets` scrubs `gho_`/`ghp_`/`github_pat_`/`Bearer`/key-value secrets | Low | Pass |
| Path traversal & Windows reserved names | `validate_safe_relative_path` rejects `..`, absolute paths, drive prefixes, and `CON`/`PRN`/`AUX`/`NUL`/`COM1-9`/`LPT1-9` | Low | Pass |
| Atomic writes & permissions | `tempfile::NamedTempFile::persist` with `sync_all()`; `0700`/`0600` on Unix | Low | Pass |
| Deletion safeguard | `evaluate_deletion_gate` blocks deletion on dirty tree, unpushed commits, missing remote HEAD, or failed vault verification | Low | Pass |
| Frontend storage | No secrets written to `localStorage` or `sessionStorage`; React state cleared immediately on submit | Low | Pass |

## 4. Hardening Fixes Applied (2026-12-30, `v0.1.1`)

- **Argon2id parameter bounds validation (`crates/progit-security/src/lib.rs`):** `derive_key_argon2id` now enforces safe bounds (`memory_kib` 8 MiB–1 GiB, `iterations` 1–20, `parallelism` 1–16) to block OOM/CPU DoS from a maliciously crafted vault header. Covered by unit test `argon2id_rejects_out_of_bounds_params`.
- **Restore symlink escape rejection (`crates/progit-restore/src/lib.rs`):** `reject_symlink_components` walks every relative path component with `symlink_metadata()` before writing so a pre-existing symlink inside the destination directory cannot redirect restored files outside the destination root.
- **Zeroized restore buffer (`crates/progit-restore/src/lib.rs`):** Reconstructed plaintext buffers are now wrapped in `Zeroizing<Vec<u8>>` so decrypted `.env`/key bytes are wiped from memory immediately after atomic write.
- **Reproducible restore proof (`scripts/test-restore-proof.ps1`, `docs/RESTORE_PROOF.md`):** Verified `.env` + `signing.key` encryption, zero plaintext leakage in `.progit/objects`, wrong recovery-phrase rejection, and byte-identical SHA-256 recovery.

## 5. Remaining Risks (Documented Honestly)

- **Headless Linux keyring:** Optional session key caching via OS keyring is not yet enabled; users supply passphrase or recovery phrase interactively.
- **Unsigned release binaries:** `v0.1.1` builds are not yet Authenticode-signed or Apple-notarized; see [CODE_SIGNING.md](CODE_SIGNING.md).
- **No external cryptographic audit yet:** Complete an independent review before public `v1.0.0` release.
- **Metadata size leakage:** Git commit frequency and approximate encrypted chunk sizes remain visible to anyone with access to the Git repository.
