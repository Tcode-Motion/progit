# Encrypted Backup & Recovery Proof (`.env` + Signing Key)

This proof verifies that ProGit (`pgh`) encrypts Git-ignored sensitive files client-side inside `.progit/`, detects zero plaintext leakage in ciphertext objects, rejects wrong recovery credentials, and restores byte-identical files after local deletion.

Reproduce anytime on Windows using [`scripts/test-restore-proof.ps1`](../scripts/test-restore-proof.ps1) (runs exclusively in an isolated temporary directory and deletes it afterward):

```powershell
.\scripts\test-restore-proof.ps1
```

## Verified Output (2026-12-30)

```text
pgh version: pgh 0.1.0
Before backup:
  .env        sha256=71066e43b9297b8dce229f032f6f6d02360853ef1e51b3e47be7b4f6b2466212
  signing.key sha256=289b0ffad4f0ac6cdf0b6af035703dc573a3f86e89748d17657ebf826e877ea8
Registered project 'dummy-app' (3e1105b0-9acb-41c8-b2fc-69ad9cdefba2)
  Branch: main
  Remote: (none)
Ignored-file scan:
  Important (2):
    + .env
    + signing.key
  Regenerable (0):
  Unknown / review (0):
Vault initialized: id=18bc6efb-f5d0-40c0-ab0a-0075b1210b07 recovery_words=24 (phrase NOT printed)
Created encrypted backup bf70df1a-df63-48c1-a323-1e9e3b68f06c: 2 file(s), 177 byte(s), 2 chunk(s)
Verification OK: bf70df1a-df63-48c1-a323-1e9e3b68f06c (2 files, 2 chunks)
Encrypted objects count: 2 | Plaintext leak in .progit/objects: False
Deleted local .env and signing.key (exists: False, False)
Wrong recovery phrase rejected: True (exit=1)
Restored 2 file(s) (177 byte(s))
After restore:
  .env        sha256=71066e43b9297b8dce229f032f6f6d02360853ef1e51b3e47be7b4f6b2466212 (match=True)
  signing.key sha256=289b0ffad4f0ac6cdf0b6af035703dc573a3f86e89748d17657ebf826e877ea8 (match=True)
PROOF RESULT: PASS
Temp dir removed.
```

> All values used in the proof script (`API_KEY=dummy_only_not_real_123456`, `NOT-A-REAL-PRIVATE-KEY-000000`) are synthetic dummy strings. No real keys, tokens, or recovery phrases are ever stored or committed.
