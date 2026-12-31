//! `progit-git` — Wrapper around the official system Git CLI.
//!
//! Phase 1–2 implement executable discovery, version detection and validation,
//! configurable executable paths, real Git process execution, Git LFS
//! detection, live repository inspection, and ignored-file discovery.

pub mod ops;
pub mod repo;
pub mod vault_ref;

pub use ops::{parse_changed_files, BranchInfo, ChangedFile, CommitSummary};
pub use repo::{
    parse_git_remotes, parse_ignored_entries, parse_porcelain_v2_status, GitRemote, RepoStatus,
};
pub use vault_ref::VAULT_GIT_REF;

use std::path::PathBuf;

use serde::Serialize;

use progit_core::platform::{resolve_executable, run_command, CommandOutput};
use progit_core::{ProGitError, Result};

/// Parsed semantic version for the official Git CLI.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Serialize)]
pub struct GitVersion {
    /// Major version component.
    pub major: u32,
    /// Minor version component.
    pub minor: u32,
    /// Patch version component.
    pub patch: u32,
}

impl std::fmt::Display for GitVersion {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "{}.{}.{}", self.major, self.minor, self.patch)
    }
}

/// Information about a discovered Git CLI executable.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct GitInfo {
    /// Configured binary name or explicit path.
    pub configured_path: String,
    /// Resolved executable path on disk.
    pub resolved_path: PathBuf,
    /// Raw `git --version` output line.
    pub raw_version: String,
    /// Parsed `major.minor.patch` version, if recognized.
    pub version: Option<GitVersion>,
    /// Whether the version satisfies the configured minimum requirement.
    pub meets_minimum: bool,
    /// Configured minimum required version string.
    pub min_version: String,
    /// Optional Git LFS version string if `git lfs` is installed.
    pub lfs_version: Option<String>,
}

/// Adapter invoking the official `git` CLI executable.
#[derive(Debug, Clone)]
pub struct GitCli {
    binary_path: String,
}

impl GitCli {
    /// Create a new `GitCli` using a configured executable name or explicit path.
    pub fn new(binary_path: impl Into<String>) -> Self {
        Self {
            binary_path: binary_path.into(),
        }
    }

    /// Return the configured binary name or path.
    pub fn configured_path(&self) -> &str {
        &self.binary_path
    }

    /// Resolve the executable path on disk without running it.
    pub fn discover(&self) -> Result<PathBuf> {
        resolve_executable(&self.binary_path).ok_or_else(|| {
            ProGitError::Dependency(format!(
                "Git executable '{}' was not found. Install Git (https://git-scm.com/downloads) or run `pgh setup tools`.",
                self.binary_path
            ))
        })
    }

    /// Execute the real `git` executable with discrete argument vectors.
    pub fn run(&self, args: &[&str]) -> Result<CommandOutput> {
        let resolved = self.discover()?;
        let exe = resolved.to_string_lossy();
        run_command(&exe, args)
    }

    /// Detect Git version, validate against `min_version`, and check Git LFS.
    pub fn inspect(&self, min_version: &str) -> Result<GitInfo> {
        let resolved_path = self.discover()?;
        let exe = resolved_path.to_string_lossy();
        let output = run_command(&exe, &["--version"])?;
        if !output.success() {
            return Err(ProGitError::Process(format!(
                "`{} --version` exited with {:?}: {}",
                self.binary_path,
                output.exit_code,
                output.combined_trimmed()
            )));
        }

        let raw_version = output
            .stdout
            .lines()
            .next()
            .unwrap_or_default()
            .trim()
            .to_string();
        let version = parse_git_version(&raw_version);
        let required = parse_required_version(min_version);
        let meets_minimum = match (version, required) {
            (Some(actual), Some(min)) => actual >= min,
            _ => false,
        };

        let lfs_version = match run_command(&exe, &["lfs", "version"]) {
            Ok(out) if out.success() => out
                .stdout
                .lines()
                .next()
                .map(|l| l.trim().to_string())
                .filter(|l| !l.is_empty()),
            _ => None,
        };

        Ok(GitInfo {
            configured_path: self.binary_path.clone(),
            resolved_path,
            raw_version,
            version,
            meets_minimum,
            min_version: min_version.to_string(),
            lfs_version,
        })
    }
}

/// Parse `git version X.Y.Z...` (including Windows/macOS suffixes) into [`GitVersion`].
pub fn parse_git_version(raw: &str) -> Option<GitVersion> {
    let token = raw
        .split_whitespace()
        .find(|part| part.chars().next().is_some_and(|c| c.is_ascii_digit()))?;
    let mut nums = token.split('.');
    let major = parse_leading_digits(nums.next()?)?;
    let minor = parse_leading_digits(nums.next()?)?;
    let patch = nums.next().and_then(parse_leading_digits).unwrap_or(0);
    Some(GitVersion {
        major,
        minor,
        patch,
    })
}

fn parse_required_version(raw: &str) -> Option<GitVersion> {
    let mut nums = raw.trim().split('.');
    let major = nums.next()?.parse::<u32>().ok()?;
    let minor = nums.next()?.parse::<u32>().ok()?;
    let patch = match nums.next() {
        Some(p) => p.parse::<u32>().ok()?,
        None => 0,
    };
    Some(GitVersion {
        major,
        minor,
        patch,
    })
}

fn parse_leading_digits(part: &str) -> Option<u32> {
    let digits: String = part.chars().take_while(|c| c.is_ascii_digit()).collect();
    if digits.is_empty() {
        None
    } else {
        digits.parse::<u32>().ok()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_cross_platform_git_versions() {
        assert_eq!(
            parse_git_version("git version 2.55.0.windows.3"),
            Some(GitVersion {
                major: 2,
                minor: 55,
                patch: 0
            })
        );
        assert_eq!(
            parse_git_version("git version 2.39.5 (Apple Git-154)"),
            Some(GitVersion {
                major: 2,
                minor: 39,
                patch: 5
            })
        );
        assert_eq!(
            parse_git_version("git version 2.43.0"),
            Some(GitVersion {
                major: 2,
                minor: 43,
                patch: 0
            })
        );
        assert_eq!(parse_git_version("not a version"), None);
    }

    #[test]
    fn missing_executable_returns_dependency_error() {
        let git = GitCli::new("/definitely/missing/git-binary-xyz");
        let err = git.inspect("2.25.0").err();
        assert!(matches!(err, Some(ProGitError::Dependency(_))));
    }

    #[test]
    fn version_comparison_checks_minimum() {
        let actual = GitVersion {
            major: 2,
            minor: 24,
            patch: 9,
        };
        let min = GitVersion {
            major: 2,
            minor: 25,
            patch: 0,
        };
        assert!(actual < min);
    }
}
