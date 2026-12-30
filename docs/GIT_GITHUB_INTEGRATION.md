# Git & GitHub Integration Strategy

## 1. Git Strategy: Actual Git CLI First

ProGit invokes the user's installed **`git` CLI** as its primary engine for Git operations rather than reimplementing Git or relying exclusively on `libgit2` (`git2`).

**Why Git CLI first?**
- Full compatibility with user's Git config (credential helpers, SSH keys, signing keys, proxies, `core.autocrlf`, hooks).
- Native support for **Git LFS**, sparse-checkout, partial clones, and newer Git protocol features.
- Consistent behavior across Windows, macOS, and Linux.
- Avoids bundling C libraries (`libgit2`/`libssh2`/`openssl`) unless a narrow read-only use case later justifies it.

**Execution Safety:**
- Always pass arguments as discrete `argv` elements (`std::process::Command::args`), never through a shell string.
- Set explicit working directories and parse machine-readable outputs (`--porcelain=v2 -z`, `-z` NUL-delimited lists) to handle spaces, Unicode, and special characters in filenames cleanly.
- Require a minimum supported Git version (checked by `progit doctor`; TBD in `docs/KNOWN_LIMITATIONS.md`).

## 2. Planned Git Capabilities

- Repository initialization (`git init`) and cloning (`git clone`).
- Remote management and verification.
- Working-tree status and uncommitted-change detection.
- Branch listing, current branch / detached HEAD detection.
- Staging and commit creation (with clear separation between user source commits and `.progit/` vault commits — see ADR-0006 in `docs/DECISIONS.md`).
- Push and pull with conflict detection (ahead/behind/diverged checks).
- Remote synchronization verification (comparing local HEAD to remote tracking ref via `git ls-remote` / fetch).
- **Ignored-file discovery** using `git status --ignored=matching --porcelain=v2 -z` / `git check-ignore`, respecting `.gitignore`, `.git/info/exclude`, and global ignores.
- **Git LFS awareness:** detect `.gitattributes` `filter=lfs` patterns and `git lfs status` so un-pushed LFS objects block safe deletion.

## 3. GitHub Integration & Authentication

ProGit uses the **GitHub REST API** (via `reqwest` with `rustls-tls`) for repository operations that `git` itself does not handle:

- Listing, looking up, and verifying repositories (owner, name, private/public visibility, default branch, size).
- Creating new repositories (defaulting to **private**).
- Checking authenticated user identity and token permissions/rate limits.

### Authentication Options (in order of preference)

1. **GitHub CLI (`gh`) Integration (optional, recommended when installed):** Reuse the user's existing `gh` session via `gh auth token` (stored in memory only, zeroized after use, never logged or persisted by ProGit). No manual PAT creation required.
2. **OAuth Device Flow / Fine-Grained Token (evaluated in Phase 3):** Store securely in the OS credential manager via `keyring`.
3. **Environment variable (`PROGIT_GITHUB_TOKEN` / `GITHUB_TOKEN`):** For CI/headless scripting only; never echoed or persisted.

**Minimal Permissions Principle:** Request only the permissions required for repository management and read/write access (e.g., fine-grained repository contents + administration only if creating repos).

## 4. Critical Rule: Push ≠ Backed Up

A successful `git push` **never** guarantees that a project is safe to delete locally. ProGit requires separate verification for:

1. No uncommitted tracked or untracked source changes.
2. Local branch commits match the remote repository HEAD (no unpushed commits).
3. Any Git LFS objects are uploaded (if LFS is used).
4. All classified *important* Git-ignored files are encrypted, committed/stored in `.progit/`, pushed, and verified by manifest hash checks.

## 5. Large File & GitHub Limits Awareness

GitHub enforces practical limits (e.g., 100 MB hard file limit, repository size recommendations). Encrypted backup blobs inside `.progit/` must account for chunking and warn users before attempting to push oversized backups. Detailed limits and potential future backends are tracked in `docs/KNOWN_LIMITATIONS.md`.
