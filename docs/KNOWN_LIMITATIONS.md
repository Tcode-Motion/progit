# Known Limitations & Open Questions

> Record unresolved technical decisions, risks, and platform constraints here instead of silently guessing.

## 1. Open Technical Decisions

1. **AEAD Cipher Suite & Argon2id Parameters (ADR-0004):** Choose between `XChaCha20-Poly1305` (192-bit nonce, recommended default) and `AES-256-GCM` (hardware-accelerated). Benchmark Argon2id cost parameters (`m_cost`, `t_cost`, `p_cost`) before Phase 4.
2. **`.progit/` Git Commit Strategy (ADR-0006):** Decide between storing `.progit/` on the primary branch vs. a dedicated orphan branch (e.g., `progit-vault`). Affects GitHub branch protection rules, clone sizes, and conflict behavior.
3. **GitHub File Size & Repository Limits:** GitHub rejects individual files >100 MB and warns/throttles very large repos (multi-GB). Define exact chunk size (e.g., 16–32 MiB), warning thresholds, and whether future releases should support optional GitHub Releases/LFS/S3-compatible storage backends for oversized ignored assets.
4. **Recovery Phrase Standard:** Confirm exact BIP-39 word list crate, checksum handling, and whether to support 18 vs. 24 words by default (or allow user choice).
5. **Minimum Supported Git Version:** Default minimum in `config.toml` is `2.25.0` (configurable via `git.min_version`). Confirm exact floor when Phase 2 implements `--porcelain=v2 -z` ignored-file parsing.
6. **GitHub Auth Flow Priority:** Phase 1 integrates `gh auth status` safely without tokens. `pgh github login`/`logout` interactive wrappers and GitHub REST API / fine-grained token support are planned for Phase 3.
7. **CLI Naming for Deletion:** Decide whether safe local deletion lives under `pgh project remove --delete-local` or as a separate `pgh project archive` command.
8. **Ignored-File Classification Rules:** Design default built-in heuristic list (what is *important* like `.env*`, `*.pem`, `*.keystore`, `config.local.*` vs. *regenerable* like `node_modules/`, `target/`, `.venv/`, `dist/`, `.next/`) plus per-project override config (e.g., `.progitignore` / include rules).
9. **Backup Compression:** Evaluate optional zstd/gzip compression *before* encryption (noting BREACH/CRIME-style length-leakage considerations only apply in attacker-influenced chosen-plaintext contexts, while documenting metadata size leakage).
10. **OneDrive / Cloud-Synced Working Folders:** Note that this development workspace is currently located under `d:\OneDrive\Documents\progit`. When building or storing local Cargo `target/` or user SQLite databases, cloud-sync folders can cause file-locking issues and massive sync traffic.

## 2. Known Risks & Mitigations

| Risk | Severity | Mitigation Plan |
|------|----------|-----------------|
| User loses both passphrase and recovery phrase | High (unrecoverable by design) | Mandatory offline backup acknowledgment during vault init; zero key escrow means loss is permanent. |
| Large ignored directories mistakenly classified as important | Medium | Dry-run preview, size warnings, explicit classification rules before encryption/upload. |
| GitHub repo size bloat over many backup snapshots | Medium | Chunking + deduplication + future retention/pruning policy. |
| Headless Linux lacks Secret Service keyring | Low/Medium | Detect gracefully in `progit doctor`; never silently fall back to plaintext disk storage. |
| Windows long paths / reserved names / file locks | Medium | Store POSIX relative paths in manifests; validate reserved names on restore; handle locked files cleanly on delete. |
