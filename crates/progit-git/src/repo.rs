//! Real Git CLI repository inspection using machine-readable `-z` outputs.

use std::path::{Path, PathBuf};

use serde::Serialize;

use progit_core::platform::run_command_in_dir;
use progit_core::{ProGitError, Result};

use crate::GitCli;

/// A configured Git remote.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct GitRemote {
    /// Remote name (e.g., `origin`).
    pub name: String,
    /// Fetch URL.
    pub fetch_url: String,
    /// Push URL.
    pub push_url: String,
}

/// Live Git repository status gathered via the official `git` CLI.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct RepoStatus {
    /// Canonical repository root (`git rev-parse --show-toplevel`).
    pub root_path: PathBuf,
    /// Current HEAD commit SHA (if any commits exist).
    pub head_oid: Option<String>,
    /// Active branch name, or `None` for detached HEAD / unborn branch.
    pub branch: Option<String>,
    /// Whether HEAD is detached.
    pub detached_head: bool,
    /// Configured upstream tracking branch, if any.
    pub upstream: Option<String>,
    /// Commits ahead of upstream.
    pub ahead: u32,
    /// Commits behind upstream.
    pub behind: u32,
    /// Count of staged changes.
    pub staged_count: usize,
    /// Count of unstaged tracked changes.
    pub unstaged_count: usize,
    /// Count of untracked files.
    pub untracked_count: usize,
    /// Count of unmerged conflict entries.
    pub conflict_count: usize,
    /// `true` if any staged, unstaged, untracked, or conflicted files exist.
    pub is_dirty: bool,
    /// Configured remotes.
    pub remotes: Vec<GitRemote>,
    /// Whether `.gitattributes` indicates Git LFS usage.
    pub uses_lfs: bool,
}

impl RepoStatus {
    /// Return the fetch URL of `origin`, or the first configured remote if absent.
    pub fn primary_remote_url(&self) -> Option<&str> {
        self.remotes
            .iter()
            .find(|r| r.name == "origin")
            .or_else(|| self.remotes.first())
            .map(|r| r.fetch_url.as_str())
    }
}

impl GitCli {
    /// Run the official `git` executable inside `working_dir`.
    pub fn run_in_dir(
        &self,
        working_dir: &Path,
        args: &[&str],
    ) -> Result<progit_core::platform::CommandOutput> {
        let resolved = self.discover()?;
        let exe = resolved.to_string_lossy();
        run_command_in_dir(&exe, working_dir, args)
    }

    /// Resolve the repository root containing `path`, or return an error if not a Git repo.
    pub fn repo_root(&self, path: &Path) -> Result<PathBuf> {
        let out = self.run_in_dir(path, &["rev-parse", "--show-toplevel"])?;
        if !out.success() {
            return Err(ProGitError::Validation(format!(
                "'{}' is not inside a Git repository",
                path.display()
            )));
        }
        let root = out.stdout.trim();
        if root.is_empty() {
            return Err(ProGitError::Process(
                "git rev-parse --show-toplevel returned empty output".to_string(),
            ));
        }
        Ok(PathBuf::from(root))
    }

    /// Inspect live Git status, branch, upstream ahead/behind, remotes, and LFS usage.
    pub fn inspect_repo(&self, path: &Path) -> Result<RepoStatus> {
        let root_path = self.repo_root(path)?;

        let status_out =
            self.run_in_dir(&root_path, &["status", "--porcelain=v2", "--branch", "-z"])?;
        if !status_out.success() {
            return Err(ProGitError::Process(format!(
                "git status failed: {}",
                status_out.combined_trimmed()
            )));
        }

        let mut status = parse_porcelain_v2_status(&status_out.stdout, root_path.clone());

        if let Ok(remote_out) = self.run_in_dir(&root_path, &["remote", "-v"]) {
            if remote_out.success() {
                status.remotes = parse_git_remotes(&remote_out.stdout);
            }
        }

        status.uses_lfs = repo_uses_lfs(&root_path);
        Ok(status)
    }

    /// List ignored files/directories reported by `git status --ignored=matching --porcelain=v2 -z`.
    pub fn list_ignored_files(&self, path: &Path) -> Result<Vec<String>> {
        let root_path = self.repo_root(path)?;
        let out = self.run_in_dir(
            &root_path,
            &["status", "--ignored=matching", "--porcelain=v2", "-z"],
        )?;
        if !out.success() {
            return Err(ProGitError::Process(format!(
                "git status --ignored failed: {}",
                out.combined_trimmed()
            )));
        }
        Ok(parse_ignored_entries(&out.stdout))
    }

    /// Fetch updates from `remote` without modifying the working tree.
    pub fn fetch(&self, path: &Path, remote: &str) -> Result<()> {
        let root_path = self.repo_root(path)?;
        let out = self.run_in_dir(&root_path, &["fetch", remote])?;
        if !out.success() {
            return Err(ProGitError::Process(format!(
                "git fetch {remote} failed: {}",
                out.combined_trimmed()
            )));
        }
        Ok(())
    }

    /// Push `branch` to `remote` (never force-pushes).
    pub fn push(&self, path: &Path, remote: &str, branch: &str) -> Result<()> {
        let root_path = self.repo_root(path)?;
        let out = self.run_in_dir(&root_path, &["push", remote, branch])?;
        if !out.success() {
            return Err(ProGitError::Process(format!(
                "git push {remote} {branch} failed: {}",
                out.combined_trimmed()
            )));
        }
        Ok(())
    }

    /// Pull updates using `--ff-only` so history is never silently rewritten or merged.
    pub fn pull_ff_only(&self, path: &Path, remote: &str, branch: &str) -> Result<()> {
        let root_path = self.repo_root(path)?;
        let out = self.run_in_dir(&root_path, &["pull", "--ff-only", remote, branch])?;
        if !out.success() {
            return Err(ProGitError::Process(format!(
                "git pull --ff-only {remote} {branch} failed: {}",
                out.combined_trimmed()
            )));
        }
        Ok(())
    }

    /// Query the remote HEAD commit SHA for `refs/heads/<branch>` via `git ls-remote`.
    pub fn remote_head_oid(
        &self,
        path: &Path,
        remote: &str,
        branch: &str,
    ) -> Result<Option<String>> {
        let root_path = self.repo_root(path)?;
        let refspec = format!("refs/heads/{branch}");
        let out = self.run_in_dir(&root_path, &["ls-remote", remote, &refspec])?;
        if !out.success() {
            return Err(ProGitError::Process(format!(
                "git ls-remote {remote} {refspec} failed: {}",
                out.combined_trimmed()
            )));
        }
        let oid = out
            .stdout
            .lines()
            .next()
            .and_then(|line| line.split_whitespace().next())
            .filter(|s| !s.is_empty())
            .map(str::to_string);
        Ok(oid)
    }

    /// Stage and commit specified paths (used later for `.progit/` vault snapshots).
    pub fn commit_paths(
        &self,
        path: &Path,
        paths_to_add: &[&str],
        message: &str,
    ) -> Result<String> {
        let root_path = self.repo_root(path)?;
        let mut add_args = vec!["add", "--"];
        add_args.extend_from_slice(paths_to_add);
        let add_out = self.run_in_dir(&root_path, &add_args)?;
        if !add_out.success() {
            return Err(ProGitError::Process(format!(
                "git add failed: {}",
                add_out.combined_trimmed()
            )));
        }
        let commit_out = self.run_in_dir(&root_path, &["commit", "-m", message])?;
        if !commit_out.success() {
            return Err(ProGitError::Process(format!(
                "git commit failed: {}",
                commit_out.combined_trimmed()
            )));
        }
        let rev = self.run_in_dir(&root_path, &["rev-parse", "HEAD"])?;
        if !rev.success() {
            return Err(ProGitError::Process(
                "git rev-parse HEAD failed".to_string(),
            ));
        }
        Ok(rev.stdout.trim().to_string())
    }

    /// Clone a repository URL into `destination` (strips Windows `\\?\` verbatim prefix).
    pub fn clone_repo(&self, repo_url: &str, destination: &Path) -> Result<()> {
        let resolved = self.discover()?;
        let exe = resolved.to_string_lossy();
        let raw_dest = destination.to_string_lossy();
        let clean_dest = raw_dest.strip_prefix(r"\\?\").unwrap_or(raw_dest.as_ref());
        let out = progit_core::platform::run_command(&exe, &["clone", repo_url, clean_dest])?;
        if !out.success() {
            return Err(ProGitError::Process(format!(
                "git clone failed: {}",
                out.combined_trimmed()
            )));
        }
        Ok(())
    }
}

/// Parse `git status --porcelain=v2 --branch -z` output into [`RepoStatus`].
pub fn parse_porcelain_v2_status(raw: &str, root_path: PathBuf) -> RepoStatus {
    let mut head_oid = None;
    let mut branch = None;
    let mut detached_head = false;
    let mut upstream = None;
    let mut ahead = 0u32;
    let mut behind = 0u32;
    let mut staged_count = 0usize;
    let mut unstaged_count = 0usize;
    let mut untracked_count = 0usize;
    let mut conflict_count = 0usize;

    let mut records = raw.split('\0').peekable();
    while let Some(record) = records.next() {
        if record.is_empty() {
            continue;
        }
        if let Some(rest) = record.strip_prefix("# ") {
            if let Some(oid) = rest.strip_prefix("branch.oid ") {
                if oid != "(initial)" {
                    head_oid = Some(oid.to_string());
                }
            } else if let Some(head) = rest.strip_prefix("branch.head ") {
                if head == "(detached)" {
                    detached_head = true;
                    branch = None;
                } else {
                    branch = Some(head.to_string());
                }
            } else if let Some(up) = rest.strip_prefix("branch.upstream ") {
                upstream = Some(up.to_string());
            } else if let Some(ab) = rest.strip_prefix("branch.ab ") {
                for part in ab.split_whitespace() {
                    if let Some(a) = part.strip_prefix('+') {
                        ahead = a.parse().unwrap_or(0);
                    } else if let Some(b) = part.strip_prefix('-') {
                        behind = b.parse().unwrap_or(0);
                    }
                }
            }
        } else if let Some(rest) = record.strip_prefix("1 ") {
            // Ordinary changed entry: `1 XY ...`
            if let Some(xy) = rest.split_whitespace().next() {
                let mut chars = xy.chars();
                if let Some(x) = chars.next() {
                    if x != '.' {
                        staged_count += 1;
                    }
                }
                if let Some(y) = chars.next() {
                    if y != '.' {
                        unstaged_count += 1;
                    }
                }
            }
        } else if let Some(rest) = record.strip_prefix("2 ") {
            // Rename/copy entry consumes an extra NUL-terminated path record.
            let _orig_path = records.next();
            if let Some(xy) = rest.split_whitespace().next() {
                let mut chars = xy.chars();
                if let Some(x) = chars.next() {
                    if x != '.' {
                        staged_count += 1;
                    }
                }
                if let Some(y) = chars.next() {
                    if y != '.' {
                        unstaged_count += 1;
                    }
                }
            }
        } else if record.starts_with("u ") {
            conflict_count += 1;
        } else if record.starts_with("? ") {
            untracked_count += 1;
        }
    }

    let is_dirty =
        staged_count > 0 || unstaged_count > 0 || untracked_count > 0 || conflict_count > 0;
    RepoStatus {
        root_path,
        head_oid,
        branch,
        detached_head,
        upstream,
        ahead,
        behind,
        staged_count,
        unstaged_count,
        untracked_count,
        conflict_count,
        is_dirty,
        remotes: Vec::new(),
        uses_lfs: false,
    }
}

/// Parse ignored entry paths (`! <path>`) from `--porcelain=v2 -z`.
pub fn parse_ignored_entries(raw: &str) -> Vec<String> {
    raw.split('\0')
        .filter_map(|rec| rec.strip_prefix("! "))
        .filter(|p| !p.is_empty())
        .map(str::to_string)
        .collect()
}

/// Parse `git remote -v` output into unique [`GitRemote`] records.
pub fn parse_git_remotes(raw: &str) -> Vec<GitRemote> {
    let mut remotes: Vec<GitRemote> = Vec::new();
    for line in raw.lines() {
        let mut parts = line.split_whitespace();
        let (Some(name), Some(url), Some(kind)) = (parts.next(), parts.next(), parts.next()) else {
            continue;
        };
        let entry = if let Some(existing) = remotes.iter_mut().find(|r| r.name == name) {
            existing
        } else {
            remotes.push(GitRemote {
                name: name.to_string(),
                fetch_url: String::new(),
                push_url: String::new(),
            });
            match remotes.last_mut() {
                Some(r) => r,
                None => continue,
            }
        };
        if kind.contains("fetch") {
            entry.fetch_url = url.to_string();
        } else if kind.contains("push") {
            entry.push_url = url.to_string();
        }
    }
    remotes
}

fn repo_uses_lfs(root: &Path) -> bool {
    let attrs = root.join(".gitattributes");
    if let Ok(content) = std::fs::read_to_string(attrs) {
        if content.contains("filter=lfs") {
            return true;
        }
    }
    false
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_porcelain_v2_branch_and_changes() {
        let sample = "# branch.oid 1234567890abcdef\x00# branch.head main\x00# branch.upstream origin/main\x00# branch.ab +2 -1\x001 M. N... 100644 100644 100644 aaaa bbbb src/main.rs\x001 .M N... 100644 100644 100644 cccc dddd README.md\x00? notes.txt\x00u UU N... 100644 100644 100644 100644 a b c conflict.rs\x00";
        let status = parse_porcelain_v2_status(sample, PathBuf::from("repo"));
        assert_eq!(status.branch.as_deref(), Some("main"));
        assert!(!status.detached_head);
        assert_eq!(status.upstream.as_deref(), Some("origin/main"));
        assert_eq!(status.ahead, 2);
        assert_eq!(status.behind, 1);
        assert_eq!(status.staged_count, 1);
        assert_eq!(status.unstaged_count, 1);
        assert_eq!(status.untracked_count, 1);
        assert_eq!(status.conflict_count, 1);
        assert!(status.is_dirty);
    }

    #[test]
    fn parses_remotes_and_ignored_entries() {
        let remotes = parse_git_remotes(
            "origin\thttps://github.com/alice/app.git (fetch)\norigin\thttps://github.com/alice/app.git (push)\n",
        );
        assert_eq!(remotes.len(), 1);
        assert_eq!(remotes[0].name, "origin");
        assert_eq!(remotes[0].fetch_url, "https://github.com/alice/app.git");

        let ignored = parse_ignored_entries("! .env\0! target/\0? untracked.txt\0");
        assert_eq!(ignored, vec![".env", "target/"]);
    }
}
