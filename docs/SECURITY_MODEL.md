# Security Model

> **Core Premise:** Security is a foundational product requirement, not an optional add-on.  
> **Status:** Architecture specification (Phase 0). No cryptographic code is implemented yet.

## 1. Security Boundary

- **`.progit/` being a hidden directory is purely a usability feature—NOT a security boundary.**
- All vault data must remain confidential and tamper-evident even if an attacker obtains a full copy of the GitHub repository (including its entire Git history).
- Even for **private** GitHub repositories, assume the remote host could be compromised, misconfigured to public, or accessed by an unintended collaborator.

## 2. Threat Model

| Threat | Impact | Mitigation |
|--------|--------|------------|
| Attacker downloads full GitHub repo | Exposure of `.env`, keys, configs | All backed-up files & manifests encrypted client-side with AEAD before staging/push. |
| Tampering / bit-rot in remote `.progit/` blobs | Corrupted or malicious restore | AEAD authentication tags + SHA-256 checksums + manifest integrity verification. |
| Weak user passphrase | Offline brute-force against vault | Argon2id memory-hard KDF + mandatory high-entropy 18–24 word recovery credential. |
| Original computer lost or destroyed | Permanent data loss | Separate master recovery credential (user-stored offline) allows full recovery on any new machine. |
| Secrets leaked in logs, panics, or crash dumps | Credential theft | `secrecy`/`zeroize` wrappers, redaction filter in `tracing`, no secret values in error strings. |
| Overly privileged GitHub token | Blast radius across all repos | Minimal scopes / fine-grained tokens; optional `gh` CLI keyring auth; OS credential storage. |
| Path traversal in restored manifest | Arbitrary file overwrite outside project | Strict relative path normalization; reject `..`, absolute paths, drive letters, and escaping symlinks. |
| Accidental deletion of unbacked-up files | Permanent local data loss | Mandatory pre-deletion verification gate + explicit interactive confirmation. |
| Temp file plaintext exposure | Local secret leak on disk | Restrictive permissions on temp dirs, RAII cleanup (`tempfile`), prefer streaming in-memory decryption where practical. |

### Out-of-Scope Threats (Documented Explicitly)

- Compromised local OS / malware with root or user-level memory access while the vault is unlocked.
- Metadata leakage inherent to Git commits (commit timestamps, approximate ciphertext sizes, commit frequency) unless padded/normalized in a future version.

## 3. Cryptographic Design

> Exact algorithm selection (XChaCha20-Poly1305 vs AES-256-GCM) and Argon2id cost parameters are tracked as pending confirmation in `docs/DECISIONS.md` (ADR-0004) and `docs/KNOWN_LIMITATIONS.md`.

- **No custom cryptography:** Use only established, maintained, pure-Rust audited crates.
- **Key Hierarchy (Envelope Encryption):**
  1. **Master Key / Vault Root Key (VK):** High-entropy 256-bit key generated from CSPRNG (`OsRng`).
  2. **Key Encryption Keys (KEKs):** One or more KEKs can wrap the VK:
     - Passphrase-derived KEK via **Argon2id** (unique random salt, stored parameters).
     - Recovery-phrase-derived KEK from an **18–24 word BIP-39-style mnemonic** (or equivalent 192–256 bit entropy recovery credential) stored offline by the user.
  3. **Data Encryption Keys (DEKs):** Per-backup or per-object 256-bit keys wrapped by the VK (enables efficient key rotation without re-encrypting every historical blob immediately).
- **Authenticated Encryption (AEAD):**
  - Primary candidate: **XChaCha20-Poly1305** (192-bit random nonce minimizes nonce-collision risk across multiple machines and offline backups).
  - Alternative candidate: **AES-256-GCM** (96-bit nonce; hardware-accelerated on modern CPUs, stricter nonce-uniqueness discipline required).
- **Nonces:** Unique per encryption operation, CSPRNG-generated (for XChaCha20-Poly1305) or strict counter/HKDF-derived (for AES-256-GCM), never reused under the same key.
- **Associated Data (AAD):** Bind ciphertexts to vault ID, format version, object ID, and backup ID to prevent swap/transplant attacks between repositories or manifests.
- **Integrity Hashing:** SHA-256 digests recorded in encrypted manifests for both plaintext (inside encrypted manifest only) and ciphertext (for fast unauthenticated corruption screening before decryption).
- **Encrypted Manifests:** File names, original relative paths, sizes, timestamps, and file metadata are encrypted—not stored in plaintext inside `.progit/`.

## 4. Key Storage, Rotation & Recovery

- **OS Credential Store:** Optional caching of unlocked session keys / GitHub tokens via `keyring` (Windows Credential Manager, macOS Keychain, Linux Secret Service).
- **Never commit keys:** Recovery phrases, raw keys, and tokens must never be written into any repository or `.progit/` directory.
- **Never store the only recovery key on the original computer:** Onboarding/init must require explicit acknowledgment that the user has recorded the recovery credential separately.
- **Key Rotation:** Re-wrap the VK with a new KEK (fast rotation) or generate a new VK/DEK epoch for new backups (full rotation), maintaining metadata in the vault header to decrypt historical snapshots when authorized.
- **New-Machine Recovery:** User clones repository (via Git/ProGit), supplies recovery phrase (and/or passphrase if enabled), ProGit unwraps VK, verifies manifest integrity, and restores files.

## 5. Secure Coding Guardrails

- `unsafe_code = "forbid"` at workspace level.
- Wrap secrets in `secrecy::SecretBox` / `zeroize::Zeroizing` where supported.
- Never format secrets in `Debug`, `Display`, or `tracing` fields.
- Validate all paths parsed from decrypted manifests before touching the filesystem.
- Use `tempfile` with restrictive permissions; clean up on success and error paths.
