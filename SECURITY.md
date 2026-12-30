# Security Policy

## Reporting a Vulnerability

**Please do NOT open public GitHub issues for security vulnerabilities.**

Instead, report vulnerabilities privately through **GitHub Security Advisories** at:
https://github.com/Tcode-Motion/progit/security/advisories/new

Include:
- Affected component (`pgh` CLI, crate name, or desktop GUI)
- Reproduction steps or proof of concept
- Potential impact

## Security Architecture Summary

- **No `unsafe` Rust:** Workspace enforces `unsafe_code = "forbid"`.
- **Client-side encryption:** `XChaCha20-Poly1305` (`PGT1` envelope) with 192-bit CSPRNG nonces and AAD binding.
- **Key derivation:** `Argon2id` (default 64 MiB memory, 3 iterations, 1 lane).
- **Recovery phrase:** 24-word English `BIP-39` mnemonic (never persisted on disk).
- **Zero-backend:** No ProGit server, no key escrow, no telemetry.
- **Secret redaction:** Diagnostics and logs scrub known token prefixes and sensitive key-value patterns.

## Supported Versions

Only the latest release on `main` receives security fixes.
