# `.progit/` Vault Data Format Specification

> **Status:** Draft v0 (Phase 0). Defines the planned layout inside **managed user project repositories**.  
> **Important:** Do NOT confuse a managed project's `.progit/` directory with ProGit's own source code repository.

## 1. Design Goals

- Self-contained inside each managed Git repository (no external database needed for disaster recovery).
- Versioned and forward-compatible (`format_version` in header).
- All sensitive metadata (filenames, original paths, sizes, timestamps, file attributes) is **encrypted**.
- Content-addressed or UUID-addressed encrypted blobs to avoid leaking filenames and to allow deduplication/chunking.
- Respects GitHub file-size limits via configurable chunking (chunk size TBD; e.g., 16–32 MiB to stay well below GitHub's 100 MiB per-file hard limit).
- Tamper-evident: AEAD tags + SHA-256 checksums + AAD binding.

## 2. Planned Directory Layout

```text
<managed-project-root>/
├── .git/
├── .gitignore
├── <project source files...>
└── .progit/
    ├── vault.json               # Public non-sensitive header: format version, vault_id, KDF params, wrapped VK slots, AEAD suite ID
    ├── manifests/
    │   └── <backup_id>.enc      # Encrypted backup manifest (file list, original paths, modes, timestamps, DEK, chunk refs, SHA-256 hashes)
    ├── objects/
    │   └── <2-char-prefix>/
    │       └── <object_hash>.enc # Encrypted blob/chunk (opaque binary with header + nonce + AEAD ciphertext/tag)
    ├── history/
    │   └── index.enc            # Optional encrypted snapshot index for fast history listing (rebuildable from manifests/)
    └── README.txt               # Optional brief non-sensitive notice explaining this directory is an encrypted ProGit vault
```

## 3. Header File (`vault.json`) — Non-Sensitive Metadata Only

Allowed fields:
- `format_version` (integer, starting at `1`)
- `vault_id` (UUID v4 — used in AEAD Associated Data to prevent cross-repo replay)
- `cipher_suite` (e.g., `xchacha20-poly1305` or `aes-256-gcm` — finalized in ADR-0004)
- `kdf` (`algorithm: "argon2id"`, memory cost, time cost, parallelism, random base64 salt)
- `key_slots` (list of wrapped Vault Root Key slots: slot ID, type `passphrase` | `recovery`, wrapped VK ciphertext + nonce, creation timestamp)
- `created_at` (RFC 3339 UTC timestamp; optional/coarse if privacy-sensitive)

**Forbidden in `vault.json`:** plaintext filenames, local absolute paths, usernames, hostnames, plaintext keys, recovery phrases, or GitHub tokens.

## 4. Encrypted Manifest Schema (Decrypted In-Memory Only)

After decrypting `<backup_id>.enc`, the manifest contains:
- `manifest_version`
- `backup_id` (UUID)
- `vault_id` (must match `vault.json`)
- `parent_backup_id` (nullable, links snapshot history)
- `git_commit` (SHA of the source tree commit associated with this snapshot)
- `created_at` (RFC 3339 UTC)
- `wrapped_dek` / `key_epoch`
- `entries`: array of backed-up files:
  - `relative_path` (normalized POSIX-style forward slashes, strictly relative, no `..`)
  - `size_bytes`
  - `plaintext_sha256`
  - `unix_mode` (optional, Unix platforms)
  - `modified_at` (RFC 3339 UTC)
  - `chunks`: ordered list of `{ object_id, ciphertext_sha256, offset, length }`

## 5. Binary Object Envelope (`.enc`)

Each encrypted object file begins with a compact, versioned unencrypted framing header authenticated via AEAD Associated Data (AAD):
- Magic bytes (e.g., `PGT1`)
- Framing version (`u8`)
- Cipher suite ID (`u8`)
- Nonce (24 bytes for XChaCha20-Poly1305, 12 bytes for AES-256-GCM)
- Ciphertext + 16-byte authentication tag

## 6. Path Security Rules on Restore

When restoring entries from a decrypted manifest:
- Reject any path that is absolute, contains a drive prefix (`C:`), starts with `/`, or contains `..` components.
- Reject any path that resolves outside the target project root (including via symlinks).
- Warn or reject on Windows reserved device names (`CON`, `PRN`, `AUX`, `NUL`, `COM1`–`COM9`, `LPT1`–`LPT9`) and illegal characters (`<>:"|?*`).
