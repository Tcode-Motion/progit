# ProGit GUI ↔ CLI Feature Parity Matrix

| CLI Capability (`pgh`) | GUI Location | Tauri Command (Direct Rust Crate) | Shared Crate | Status |
|---|---|---|---|---|
| `pgh init` | Overview → Initialize ProGit | `app_init` | `progit-config`, `progit-storage` | Complete |
| `pgh doctor` | Settings & Diagnostics / Overview | `get_doctor` | `progit-config`, `progit-storage`, `progit-git`, `progit-github` | Complete |
| `pgh config show/path` | Settings → Inspect Config & Paths | `get_config_and_paths` | `progit-core`, `progit-config` | Complete |
| `pgh git version` | Overview / Status Bar / Diagnostics | `get_git_info` | `progit-git` | Complete |
| `pgh github status` | GitHub / Status Bar | `get_github_status` | `progit-github` | Complete |
| `pgh github login/logout` | GitHub (terminal link note) | Official interactive `gh auth login/logout` | `progit-github` | CLI interactive (documented) |
| `pgh project add` | Projects → Browse Folder / Register | `inspect_folder`, `project_add` | `progit-git`, `progit-storage` | Complete |
| `pgh project list` | Projects / Sidebar Recent | `project_list` | `progit-storage` | Complete |
| `pgh project info` | Repositories (live status) | `git_repo_status` | `progit-git` | Complete |
| `pgh project remove` | Projects → Unregister icon | `project_remove` | `progit-storage` | Complete |
| `git init` | Projects → Initialize Git | `git_init_repo` | `progit-git` | Complete |
| `git status/diff/stage/unstage/discard/commit` | Repositories → Changes | `git_changed_files`, `git_file_diff`, `git_stage_file`, `git_unstage_file`, `git_discard_file`, `git_commit` | `progit-git` | Complete |
| `git log/show` | Repositories → History | `git_history`, `git_commit_detail` | `progit-git` | Complete |
| `git branch` | Repositories → Branches | `git_branches`, `git_create_branch`, `git_switch_branch`, `git_delete_branch` | `progit-git` | Complete |
| `git clone` | GitHub → Clone & Register | `git_clone_and_register` | `progit-git`, `progit-storage` | Complete |
| `pgh sync` | Sync Center | `git_sync` | `progit-git` | Complete |
| `pgh ignored scan` | Repositories → Ignored | `ignored_scan` | `progit-git`, `progit-vault` | Complete |
| `pgh vault init/status/verify` | Vault | `vault_init`, `vault_status`, `vault_verify` | `progit-vault`, `progit-backup` | Complete |
| `pgh vault rotate-passphrase` | Vault | `vault_rotate_passphrase` | `progit-vault` | Complete |
| `pgh backup` | Backups & Storage | `backup_create` | `progit-backup` | Complete |
| `pgh restore` | Vault → Restore | `backup_restore` | `progit-restore` | Complete |
| Storage size & deletion gate | Backups & Storage | `storage_summary`, `deletion_gate_check` | `progit-backup` | Complete |
| Activity history | Activity | `activity_list` | `progit-storage` (Migration 3) | Complete |
