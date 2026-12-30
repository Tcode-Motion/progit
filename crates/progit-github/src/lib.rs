//! `progit-github` — Integration with the official GitHub CLI (`gh`) and
//! GitHub REST API client (`reqwest` + `rustls-tls`).
//!
//! Never calls `gh auth token` for diagnostics and never prints or logs tokens.

pub mod api;

pub use api::{parse_github_repo_slug, GithubApiClient, GithubRepo, DEFAULT_API_BASE_URL};

use std::path::PathBuf;
use std::process::Command;

use serde::Serialize;

use progit_core::platform::{resolve_executable, run_command};
use progit_core::redact::redact_secrets;
use progit_core::{ProGitError, Result};

/// Authentication state reported by the official `gh` CLI.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum AuthState {
    /// `gh` is authenticated with at least one account.
    Authenticated,
    /// `gh` is installed but not currently authenticated.
    Unauthenticated,
    /// `gh` executable could not be found.
    Unavailable,
    /// `gh auth status` returned an unexpected error.
    Error,
}

/// Non-sensitive summary of the official GitHub CLI (`gh`) status.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct GhStatus {
    /// Configured `gh` binary name or explicit path.
    pub configured_path: String,
    /// Resolved executable path on disk, if found.
    pub resolved_path: Option<PathBuf>,
    /// Version line reported by `gh --version`, if available.
    pub version: Option<String>,
    /// Current authentication state.
    pub auth_state: AuthState,
    /// Active authenticated account name(s) parsed from `gh auth status`.
    pub accounts: Vec<String>,
    /// Redacted summary detail suitable for display.
    pub detail: Option<String>,
}

/// Adapter invoking the official GitHub CLI (`gh`).
#[derive(Debug, Clone)]
pub struct GhCli {
    binary_path: String,
}

impl GhCli {
    /// Create a new `GhCli` using a configured executable name or explicit path.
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
    pub fn discover(&self) -> Option<PathBuf> {
        resolve_executable(&self.binary_path)
    }

    /// Inspect `gh` installation, version, and authentication state safely.
    ///
    /// Never runs `gh auth token`; all captured text is passed through
    /// [`redact_secrets`].
    pub fn status(&self) -> GhStatus {
        let Some(resolved_path) = self.discover() else {
            return GhStatus {
                configured_path: self.binary_path.clone(),
                resolved_path: None,
                version: None,
                auth_state: AuthState::Unavailable,
                accounts: Vec::new(),
                detail: Some(format!(
                    "GitHub CLI '{}' was not found. Install it from https://cli.github.com/ or run `pgh setup tools`.",
                    self.binary_path
                )),
            };
        };

        let exe = resolved_path.to_string_lossy();
        let version = match run_command(&exe, &["--version"]) {
            Ok(out) if out.success() => out
                .stdout
                .lines()
                .next()
                .map(|l| l.trim().to_string())
                .filter(|l| !l.is_empty()),
            _ => None,
        };

        let auth_out = match run_command(&exe, &["auth", "status", "--hostname", "github.com"]) {
            Ok(out) => out,
            Err(err) => {
                return GhStatus {
                    configured_path: self.binary_path.clone(),
                    resolved_path: Some(resolved_path),
                    version,
                    auth_state: AuthState::Error,
                    accounts: Vec::new(),
                    detail: Some(redact_secrets(&err.to_string())),
                };
            }
        };

        let combined = redact_secrets(&auth_out.combined_trimmed());
        let parsed = parse_gh_auth_status(&combined, auth_out.success());

        GhStatus {
            configured_path: self.binary_path.clone(),
            resolved_path: Some(resolved_path),
            version,
            auth_state: parsed.state,
            accounts: parsed.accounts,
            detail: parsed.summary,
        }
    }

    /// Return the official interactive login command users should run.
    pub fn official_login_command(&self) -> String {
        format!("{} auth login", self.binary_path)
    }

    /// Launch the official interactive `gh auth login` workflow inheriting stdio.
    pub fn interactive_login(&self) -> Result<()> {
        let exe = self.require_installed()?;
        let status = Command::new(exe)
            .args(["auth", "login"])
            .status()
            .map_err(|err| {
                ProGitError::Process(format!("failed launching gh auth login: {err}"))
            })?;
        if !status.success() {
            return Err(ProGitError::Process(
                "gh auth login exited without succeeding".to_string(),
            ));
        }
        Ok(())
    }

    /// Launch the official interactive `gh auth logout` workflow inheriting stdio.
    pub fn interactive_logout(&self) -> Result<()> {
        let exe = self.require_installed()?;
        let status = Command::new(exe)
            .args(["auth", "logout"])
            .status()
            .map_err(|err| {
                ProGitError::Process(format!("failed launching gh auth logout: {err}"))
            })?;
        if !status.success() {
            return Err(ProGitError::Process(
                "gh auth logout exited without succeeding".to_string(),
            ));
        }
        Ok(())
    }

    /// Require `gh` to exist on disk or return a structured error.
    pub fn require_installed(&self) -> Result<PathBuf> {
        self.discover().ok_or_else(|| {
            ProGitError::Dependency(format!(
                "GitHub CLI '{}' was not found. Install it from https://cli.github.com/ or run `pgh setup tools`.",
                self.binary_path
            ))
        })
    }
}

/// Parsed non-sensitive result of `gh auth status`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ParsedAuthStatus {
    /// Detected authentication state.
    pub state: AuthState,
    /// Authenticated GitHub account names.
    pub accounts: Vec<String>,
    /// Redacted one-line summary.
    pub summary: Option<String>,
}

/// Parse redacted `gh auth status` output without retaining any token fields.
pub fn parse_gh_auth_status(output: &str, exited_zero: bool) -> ParsedAuthStatus {
    let mut accounts = Vec::new();
    let lower = output.to_ascii_lowercase();

    for line in output.lines() {
        let trimmed = line.trim();
        if let Some(pos) = trimmed.find("account ") {
            let after = &trimmed[pos + "account ".len()..];
            let username = after
                .split_whitespace()
                .next()
                .unwrap_or_default()
                .trim_matches(|c: char| matches!(c, '(' | ')' | ',' | '.' | ':'));
            if !username.is_empty() && !accounts.iter().any(|a| a == username) {
                accounts.push(username.to_string());
            }
        }
    }

    if exited_zero || lower.contains("logged in to ") {
        let summary = if accounts.is_empty() {
            Some("authenticated with GitHub".to_string())
        } else {
            Some(format!("authenticated as {}", accounts.join(", ")))
        };
        ParsedAuthStatus {
            state: AuthState::Authenticated,
            accounts,
            summary,
        }
    } else if lower.contains("not logged into")
        || lower.contains("no oauth token")
        || lower.contains("you are not logged in")
    {
        ParsedAuthStatus {
            state: AuthState::Unauthenticated,
            accounts: Vec::new(),
            summary: Some("not logged in — run `gh auth login` to authenticate".to_string()),
        }
    } else {
        let fallback = output
            .lines()
            .find(|l| !l.trim().is_empty())
            .map(|l| redact_secrets(l.trim()));
        ParsedAuthStatus {
            state: AuthState::Error,
            accounts: Vec::new(),
            summary: fallback,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_authenticated_gh_status_without_tokens() {
        let sample = "\
github.com
  ✓ Logged in to github.com account alice (keyring)
  - Active account: true
  - Token: gho_secretvalue123456
";
        let redacted = redact_secrets(sample);
        assert!(!redacted.contains("secretvalue123456"));

        let parsed = parse_gh_auth_status(&redacted, true);
        assert_eq!(parsed.state, AuthState::Authenticated);
        assert_eq!(parsed.accounts, vec!["alice"]);
        assert_eq!(parsed.summary.as_deref(), Some("authenticated as alice"));
    }

    #[test]
    fn parses_unauthenticated_gh_status() {
        let sample = "You are not logged into any GitHub hosts. Run gh auth login to authenticate.";
        let parsed = parse_gh_auth_status(sample, false);
        assert_eq!(parsed.state, AuthState::Unauthenticated);
        assert!(parsed.accounts.is_empty());
    }

    #[test]
    fn missing_gh_binary_reports_unavailable() {
        let gh = GhCli::new("/definitely/missing/gh-binary-xyz");
        let status = gh.status();
        assert_eq!(status.auth_state, AuthState::Unavailable);
        assert!(status.resolved_path.is_none());
    }
}
