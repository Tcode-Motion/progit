# Privacy Policy

**ProGit (`pgh`) collects zero telemetry, analytics, or personal data.**

## What ProGit Stores Locally

- Configuration file (`config.toml`) inside your OS user config directory.
- SQLite database (`progit.db`) containing your registered project metadata and **redacted** operation activity summaries.
- No plaintext GitHub tokens, passphrases, or 24-word recovery phrases are ever stored by ProGit.

## Network Connections

ProGit only contacts services you explicitly use:
- Your configured **Git remote** (e.g., GitHub) during fetch/pull/push/clone.
- **GitHub API / `gh` CLI** when checking account status, browsing repositories, or performing GitHub operations.

There is **no ProGit-operated backend, account system, tracking endpoint, or cloud storage service**.

## Your Data Ownership

You own your GitHub repositories, your encrypted `.progit/` vault blobs, and your offline recovery phrase. Uninstalling ProGit leaves your Git repositories untouched.
