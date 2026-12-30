//! Extended safe Git CLI operations for GUI-first repository management.
//!
//! Uses discrete argument vectors (zero shell interpolation) and machine-readable
//! `-z` / delimited formats for reliability across Windows, macOS, and Linux.

use std::path::Path;

use serde::Serialize;

use progit_core::{ProGitError, Result};

use crate::GitCli;

/// Status of a single file in the working tree or index.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct ChangedFile {
    /// Repository-relative POSIX path.
    pub path: String,
    /// Index (staged) status code (`.` if unchanged, `M`, `A`, `D`, `R`, `C`, `?`, `U`).
    pub staged_status: String,
    /// Working-tree (unstaged) status code (`.` if unchanged, `M`, `D`, `?`, `U`).
    pub unstaged_status: String,
    /// Whether the file has staged changes.
    pub is_staged: bool,
    /// Whether the file has unstaged changes.
    pub is_unstaged: bool,
    /// Whether the file is untracked.
    pub is_untracked: bool,
    /// Whether the file is in a merge conflict state.
    pub is_conflict: bool,
}

/// Summary of a Git commit from history.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct CommitSummary {
    /// Full 40-char commit SHA.
    pub oid: String,
    /// Short 7-char commit SHA.
    pub short_oid: String,
    /// Author display name.
    pub author: String,
    /// Author date in ISO 8601 format.
    pub date: String,
    /// First line (subject) of the commit message.
    pub subject: String,
}

/// Local or remote-tracking branch record.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct BranchInfo {
    /// Branch name.
    pub name: String,
    /// Whether this is the currently checked-out branch.
    pub is_current: bool,
    /// Upstream tracking ref, if configured.
    pub upstream: Option<String>,
    /// Short commit SHA at branch tip.
    pub tip_short_oid: String,
}

impl GitCli {
    /// Initialize a new Git repository at `path` with `initial_branch`.
    pub fn init_repo(&self, path: &Path, initial_branch: &str) -> Result<()> {
        let branch = if initial_branch.trim().is_empty() {
            "main"
        } else {
            initial_branch.trim()
        };
        let out = self.run_in_dir(path, &["init", "-b", branch])?;
        if !out.success() {
            return Err(ProGitError::Process(format!(
                "git init failed: {}",
                out.combined_trimmed()
            )));
        }
        Ok(())
    }

    /// Return all staged, unstaged, untracked, and conflicted files.
    pub fn changed_files(&self, path: &Path) -> Result<Vec<ChangedFile>> {
        let root = self.repo_root(path)?;
        let out = self.run_in_dir(&root, &["status", "--porcelain=v2", "-z"])?;
        if !out.success() {
            return Err(ProGitError::Process(format!(
                "git status failed: {}",
                out.combined_trimmed()
            )));
        }
        Ok(parse_changed_files(&out.stdout))
    }

    /// Return a unified diff for `relative_path` (staged or unstaged).
    pub fn file_diff(&self, path: &Path, relative_path: &str, staged: bool) -> Result<String> {
        let root = self.repo_root(path)?;
        let args: Vec<&str> = if staged {
            vec!["diff", "--cached", "--no-color", "--", relative_path]
        } else {
            vec!["diff", "--no-color", "--", relative_path]
        };
        let out = self.run_in_dir(&root, &args)?;
        if !out.success() {
            return Err(ProGitError::Process(format!(
                "git diff failed: {}",
                out.combined_trimmed()
            )));
        }
        Ok(out.stdout)
    }

    /// Stage a single file path.
    pub fn stage_file(&self, path: &Path, relative_path: &str) -> Result<()> {
        let root = self.repo_root(path)?;
        let out = self.run_in_dir(&root, &["add", "--", relative_path])?;
        if !out.success() {
            return Err(ProGitError::Process(format!(
                "git add failed: {}",
                out.combined_trimmed()
            )));
        }
        Ok(())
    }

    /// Stage all changes (`git add -A`).
    pub fn stage_all(&self, path: &Path) -> Result<()> {
        let root = self.repo_root(path)?;
        let out = self.run_in_dir(&root, &["add", "-A"])?;
        if !out.success() {
            return Err(ProGitError::Process(format!(
                "git add -A failed: {}",
                out.combined_trimmed()
            )));
        }
        Ok(())
    }

    /// Unstage a single file path without discarding working-tree edits.
    pub fn unstage_file(&self, path: &Path, relative_path: &str) -> Result<()> {
        let root = self.repo_root(path)?;
        let out = self.run_in_dir(&root, &["restore", "--staged", "--", relative_path])?;
        if !out.success() {
            // Fallback for unborn HEAD where `git restore --staged` may fail.
            let fallback = self.run_in_dir(&root, &["rm", "--cached", "--", relative_path])?;
            if !fallback.success() {
                return Err(ProGitError::Process(format!(
                    "unstage failed: {}",
                    out.combined_trimmed()
                )));
            }
        }
        Ok(())
    }

    /// Discard working-tree edits for a tracked file (caller MUST obtain user confirmation).
    pub fn discard_file(&self, path: &Path, relative_path: &str) -> Result<()> {
        let root = self.repo_root(path)?;
        let out = self.run_in_dir(&root, &["restore", "--", relative_path])?;
        if !out.success() {
            return Err(ProGitError::Process(format!(
                "git restore failed: {}",
                out.combined_trimmed()
            )));
        }
        Ok(())
    }

    /// Commit currently staged changes with `message`. Returns new commit SHA.
    pub fn commit_staged(&self, path: &Path, message: &str) -> Result<String> {
        let trimmed = message.trim();
        if trimmed.is_empty() {
            return Err(ProGitError::Validation(
                "commit message must not be empty".to_string(),
            ));
        }
        let root = self.repo_root(path)?;
        let out = self.run_in_dir(&root, &["commit", "-m", trimmed])?;
        if !out.success() {
            return Err(ProGitError::Process(format!(
                "git commit failed: {}",
                out.combined_trimmed()
            )));
        }
        let rev = self.run_in_dir(&root, &["rev-parse", "HEAD"])?;
        Ok(rev.stdout.trim().to_string())
    }

    /// List recent commit history (up to `limit` entries).
    pub fn commit_history(&self, path: &Path, limit: usize) -> Result<Vec<CommitSummary>> {
        let root = self.repo_root(path)?;
        let n_arg = format!("-n{}", limit.clamp(1, 500));
        let out = self.run_in_dir(
            &root,
            &[
                "log",
                &n_arg,
                "--pretty=format:%H%x1f%h%x1f%an%x1f%aI%x1f%s%x1e",
            ],
        )?;
        if !out.success() {
            // Unborn branch with zero commits returns empty list cleanly.
            if out.stderr.contains("does not have any commits yet") {
                return Ok(Vec::new());
            }
            return Err(ProGitError::Process(format!(
                "git log failed: {}",
                out.combined_trimmed()
            )));
        }
        Ok(parse_commit_history(&out.stdout))
    }

    /// Return formatted commit metadata + unified diff for `oid`.
    pub fn commit_detail(&self, path: &Path, oid: &str) -> Result<String> {
        let root = self.repo_root(path)?;
        let out = self.run_in_dir(&root, &["show", "--no-color", "--stat", "--patch", oid])?;
        if !out.success() {
            return Err(ProGitError::Process(format!(
                "git show failed: {}",
                out.combined_trimmed()
            )));
        }
        Ok(out.stdout)
    }

    /// List local branches with current indicator, tip SHA, and upstream tracking ref.
    pub fn list_branches(&self, path: &Path) -> Result<Vec<BranchInfo>> {
        let root = self.repo_root(path)?;
        let out = self.run_in_dir(
            &root,
            &[
                "for-each-ref",
                "--format=%(refname:short)%1f%(HEAD)%1f%(upstream:short)%1f%(objectname:short)",
                "refs/heads",
            ],
        )?;
        if !out.success() {
            return Err(ProGitError::Process(format!(
                "git for-each-ref failed: {}",
                out.combined_trimmed()
            )));
        }
        let mut branches = Vec::new();
        for line in out.stdout.lines() {
            let parts: Vec<&str> = line.split('\x1f').collect();
            if parts.len() < 4 {
                continue;
            }
            branches.push(BranchInfo {
                name: parts[0].to_string(),
                is_current: parts[1].trim() == "*",
                upstream: if parts[2].trim().is_empty() {
                    None
                } else {
                    Some(parts[2].trim().to_string())
                },
                tip_short_oid: parts[3].trim().to_string(),
            });
        }
        Ok(branches)
    }

    /// Create a new branch, optionally switching to it.
    pub fn create_branch(&self, path: &Path, name: &str, checkout: bool) -> Result<()> {
        let trimmed = name.trim();
        if trimmed.is_empty() {
            return Err(ProGitError::Validation(
                "branch name must not be empty".to_string(),
            ));
        }
        let root = self.repo_root(path)?;
        let out = if checkout {
            self.run_in_dir(&root, &["checkout", "-b", trimmed])?
        } else {
            self.run_in_dir(&root, &["branch", trimmed])?
        };
        if !out.success() {
            return Err(ProGitError::Process(format!(
                "create branch failed: {}",
                out.combined_trimmed()
            )));
        }
        Ok(())
    }

    /// Switch to `name` safely (refuses when working tree is dirty).
    pub fn switch_branch(&self, path: &Path, name: &str) -> Result<()> {
        let status = self.inspect_repo(path)?;
        if status.is_dirty {
            return Err(ProGitError::Validation(
                "cannot switch branches with uncommitted changes; commit or stash them first"
                    .to_string(),
            ));
        }
        let out = self.run_in_dir(&status.root_path, &["switch", name.trim()])?;
        if !out.success() {
            return Err(ProGitError::Process(format!(
                "git switch failed: {}",
                out.combined_trimmed()
            )));
        }
        Ok(())
    }

    /// Safely delete a merged local branch (`-d`).
    pub fn delete_branch(&self, path: &Path, name: &str) -> Result<()> {
        let root = self.repo_root(path)?;
        let out = self.run_in_dir(&root, &["branch", "-d", name.trim()])?;
        if !out.success() {
            return Err(ProGitError::Process(format!(
                "git branch -d failed: {}",
                out.combined_trimmed()
            )));
        }
        Ok(())
    }

    /// Add a new remote.
    pub fn add_remote(&self, path: &Path, name: &str, url: &str) -> Result<()> {
        let root = self.repo_root(path)?;
        let out = self.run_in_dir(&root, &["remote", "add", name.trim(), url.trim()])?;
        if !out.success() {
            return Err(ProGitError::Process(format!(
                "git remote add failed: {}",
                out.combined_trimmed()
            )));
        }
        Ok(())
    }

    /// Update an existing remote's URL.
    pub fn set_remote_url(&self, path: &Path, name: &str, url: &str) -> Result<()> {
        let root = self.repo_root(path)?;
        let out = self.run_in_dir(&root, &["remote", "set-url", name.trim(), url.trim()])?;
        if !out.success() {
            return Err(ProGitError::Process(format!(
                "git remote set-url failed: {}",
                out.combined_trimmed()
            )));
        }
        Ok(())
    }

    /// Remove a remote.
    pub fn remove_remote(&self, path: &Path, name: &str) -> Result<()> {
        let root = self.repo_root(path)?;
        let out = self.run_in_dir(&root, &["remote", "remove", name.trim()])?;
        if !out.success() {
            return Err(ProGitError::Process(format!(
                "git remote remove failed: {}",
                out.combined_trimmed()
            )));
        }
        Ok(())
    }

    /// Read global Git identity (`user.name` and `user.email`).
    pub fn global_identity(&self) -> Result<(Option<String>, Option<String>)> {
        let name = self
            .run(&["config", "--global", "--get", "user.name"])
            .ok()
            .filter(|o| o.success())
            .map(|o| o.stdout.trim().to_string())
            .filter(|s| !s.is_empty());
        let email = self
            .run(&["config", "--global", "--get", "user.email"])
            .ok()
            .filter(|o| o.success())
            .map(|o| o.stdout.trim().to_string())
            .filter(|s| !s.is_empty());
        Ok((name, email))
    }

    /// Update global Git identity (`user.name` and `user.email`).
    pub fn set_global_identity(&self, name: &str, email: &str) -> Result<()> {
        let n = name.trim();
        let e = email.trim();
        if n.is_empty() || e.is_empty() {
            return Err(ProGitError::Validation(
                "both Git user.name and user.email are required".to_string(),
            ));
        }
        if !e.contains('@') {
            return Err(ProGitError::Validation(
                "Git user.email must contain '@'".to_string(),
            ));
        }
        let out_n = self.run(&["config", "--global", "user.name", n])?;
        if !out_n.success() {
            return Err(ProGitError::Process(format!(
                "failed setting user.name: {}",
                out_n.combined_trimmed()
            )));
        }
        let out_e = self.run(&["config", "--global", "user.email", e])?;
        if !out_e.success() {
            return Err(ProGitError::Process(format!(
                "failed setting user.email: {}",
                out_e.combined_trimmed()
            )));
        }
        Ok(())
    }
}

/// Parse changed files from `git status --porcelain=v2 -z`.
pub fn parse_changed_files(raw: &str) -> Vec<ChangedFile> {
    let mut files = Vec::new();
    let mut records = raw.split('\0');
    while let Some(rec) = records.next() {
        if rec.is_empty() || rec.starts_with("# ") || rec.starts_with("! ") {
            continue;
        }
        if let Some(rest) = rec.strip_prefix("? ") {
            files.push(ChangedFile {
                path: rest.to_string(),
                staged_status: "?".to_string(),
                unstaged_status: "?".to_string(),
                is_staged: false,
                is_unstaged: false,
                is_untracked: true,
                is_conflict: false,
            });
        } else if let Some(rest) = rec.strip_prefix("1 ") {
            let parts: Vec<&str> = rest.splitn(8, ' ').collect();
            if parts.len() == 8 {
                let xy = parts[0];
                let x = xy.chars().next().unwrap_or('.');
                let y = xy.chars().nth(1).unwrap_or('.');
                files.push(ChangedFile {
                    path: parts[7].to_string(),
                    staged_status: x.to_string(),
                    unstaged_status: y.to_string(),
                    is_staged: x != '.',
                    is_unstaged: y != '.',
                    is_untracked: false,
                    is_conflict: false,
                });
            }
        } else if let Some(rest) = rec.strip_prefix("2 ") {
            let _orig = records.next();
            let parts: Vec<&str> = rest.splitn(9, ' ').collect();
            if parts.len() == 9 {
                let xy = parts[0];
                let x = xy.chars().next().unwrap_or('.');
                let y = xy.chars().nth(1).unwrap_or('.');
                files.push(ChangedFile {
                    path: parts[8].to_string(),
                    staged_status: x.to_string(),
                    unstaged_status: y.to_string(),
                    is_staged: x != '.',
                    is_unstaged: y != '.',
                    is_untracked: false,
                    is_conflict: false,
                });
            }
        } else if let Some(rest) = rec.strip_prefix("u ") {
            let parts: Vec<&str> = rest.splitn(10, ' ').collect();
            if parts.len() == 10 {
                files.push(ChangedFile {
                    path: parts[9].to_string(),
                    staged_status: "U".to_string(),
                    unstaged_status: "U".to_string(),
                    is_staged: false,
                    is_unstaged: false,
                    is_untracked: false,
                    is_conflict: true,
                });
            }
        }
    }
    files
}

fn parse_commit_history(raw: &str) -> Vec<CommitSummary> {
    let mut commits = Vec::new();
    for entry in raw.split('\x1e') {
        let trimmed = entry.trim_start_matches(['\r', '\n']);
        if trimmed.is_empty() {
            continue;
        }
        let parts: Vec<&str> = trimmed.split('\x1f').collect();
        if parts.len() >= 5 {
            commits.push(CommitSummary {
                oid: parts[0].to_string(),
                short_oid: parts[1].to_string(),
                author: parts[2].to_string(),
                date: parts[3].to_string(),
                subject: parts[4].to_string(),
            });
        }
    }
    commits
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn git_ops_round_trip_with_spaces_branches_diffs_and_remotes() {
        let dir = match tempfile::tempdir() {
            Ok(d) => d,
            Err(e) => panic!("tempdir: {e}"),
        };
        let git = GitCli::new("git");
        assert!(git.init_repo(dir.path(), "main").is_ok());
        assert!(git
            .run_in_dir(dir.path(), &["config", "user.name", "Test"])
            .is_ok());
        assert!(git
            .run_in_dir(dir.path(), &["config", "user.email", "t@example.com"])
            .is_ok());

        let file_name = "my notes.txt";
        assert!(std::fs::write(dir.path().join(file_name), "hello\n").is_ok());

        let untracked = match git.changed_files(dir.path()) {
            Ok(f) => f,
            Err(e) => panic!("changed_files: {e}"),
        };
        assert_eq!(untracked.len(), 1);
        assert!(untracked[0].is_untracked);
        assert_eq!(untracked[0].path, file_name);

        assert!(git.stage_file(dir.path(), file_name).is_ok());
        let diff_staged = git
            .file_diff(dir.path(), file_name, true)
            .unwrap_or_default();
        assert!(diff_staged.contains("+hello"));

        let oid = match git.commit_staged(dir.path(), "initial commit") {
            Ok(o) => o,
            Err(e) => panic!("commit: {e}"),
        };
        assert!(!oid.is_empty());

        let history = match git.commit_history(dir.path(), 10) {
            Ok(h) => h,
            Err(e) => panic!("history: {e}"),
        };
        assert_eq!(history.len(), 1);
        assert_eq!(history[0].subject, "initial commit");

        assert!(git.create_branch(dir.path(), "feature/gui", true).is_ok());
        let branches = git.list_branches(dir.path()).unwrap_or_default();
        assert_eq!(branches.len(), 2);
        assert!(branches
            .iter()
            .any(|b| b.name == "feature/gui" && b.is_current));

        assert!(git.switch_branch(dir.path(), "main").is_ok());
        assert!(git.delete_branch(dir.path(), "feature/gui").is_ok());

        assert!(git
            .add_remote(dir.path(), "origin", "https://github.com/a/b.git")
            .is_ok());
        assert!(git
            .set_remote_url(dir.path(), "origin", "https://github.com/a/c.git")
            .is_ok());
        assert!(git.remove_remote(dir.path(), "origin").is_ok());
    }
}
