//! `progit-github` — Integration with the official GitHub CLI (`gh`) and
//! GitHub REST API client (`reqwest` + `rustls-tls`).
//!
//! Never calls `gh auth token` for diagnostics and never prints or logs tokens.

pub mod api;
pub mod updater;

pub use api::{parse_github_repo_slug, GithubApiClient, GithubRepo, DEFAULT_API_BASE_URL};
pub use updater::{
    check_latest_release, download_asset_bytes, is_newer_version, load_cached_update_check,
    platform_pgh_asset_name, save_cached_update_check, GithubReleaseAsset, UpdateCheckResult,
};

use std::path::PathBuf;
use std::process::Command;

use serde::Serialize;

use progit_core::platform::{resolve_executable, run_command};
use progit_core::redact::redact_secrets;
use progit_core::time::utc_now_rfc3339;
use progit_core::{ProGitError, Result};

/// Detailed installation & authentication health state for the GitHub CLI control centre.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum GhHealthState {
    /// `gh` is installed, runnable, and authenticated with verified API access.
    InstalledWorking,
    /// `gh` executable could not be found on PATH or standard install locations.
    NotInstalled,
    /// `gh` exists on disk but failed to execute.
    CannotExecute,
    /// `gh` is installed and runnable, but authentication is required.
    AuthRequired,
    /// `gh` is authenticated locally, or check failed due to expired/revoked credentials or network error.
    CheckFailed,
}

/// Verified GitHub account identity retrieved via official `gh api user` (zero token exposure).
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct GhAccountProfile {
    /// GitHub username (`login`).
    pub login: String,
    /// Display name, if set on GitHub.
    pub name: Option<String>,
    /// Public avatar URL, if available.
    pub avatar_url: Option<String>,
    /// Public profile URL (`html_url`).
    pub html_url: String,
}

/// Complete non-sensitive diagnostic snapshot for Settings → GitHub & Account.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct GhDiagnostics {
    /// Overall health state.
    pub health_state: GhHealthState,
    /// Configured binary path or name.
    pub configured_path: String,
    /// Resolved executable path on disk (checking PATH + standard OS install locations).
    pub resolved_path: Option<PathBuf>,
    /// Installed `gh` version line, if executable.
    pub version: Option<String>,
    /// GitHub host checked (e.g., `github.com`).
    pub host: String,
    /// Detected Git operations protocol (`https` or `ssh`).
    pub protocol: Option<String>,
    /// Accounts reported by `gh auth status`.
    pub accounts: Vec<String>,
    /// Verified API account profile from `gh api user`.
    pub profile: Option<GhAccountProfile>,
    /// Whether an authenticated GitHub API call succeeded.
    pub api_reachable: bool,
    /// RFC 3339 timestamp when this health check completed.
    pub checked_at: String,
    /// Redacted human-readable diagnostic detail or failure reason.
    pub detail: Option<String>,
}

/// Discover `gh` using PATH first, then standard OS installation locations (handles GUI PATH differences).
pub fn discover_gh_executable(configured: &str) -> Option<PathBuf> {
    if let Some(found) = resolve_executable(configured) {
        return Some(found);
    }
    if configured.trim() != "gh" {
        return None;
    }
    standard_gh_locations()
        .into_iter()
        .find(|candidate| candidate.is_file())
}

#[cfg(target_os = "windows")]
fn standard_gh_locations() -> Vec<PathBuf> {
    let mut paths = Vec::new();
    if let Some(pf) = std::env::var_os("ProgramFiles") {
        paths.push(PathBuf::from(pf).join("GitHub CLI").join("gh.exe"));
    }
    if let Some(pf86) = std::env::var_os("ProgramFiles(x86)") {
        paths.push(PathBuf::from(pf86).join("GitHub CLI").join("gh.exe"));
    }
    if let Some(local) = std::env::var_os("LOCALAPPDATA") {
        paths.push(
            PathBuf::from(local)
                .join("Programs")
                .join("GitHub CLI")
                .join("gh.exe"),
        );
    }
    paths
}

#[cfg(target_os = "macos")]
fn standard_gh_locations() -> Vec<PathBuf> {
    vec![
        PathBuf::from("/opt/homebrew/bin/gh"),
        PathBuf::from("/usr/local/bin/gh"),
        PathBuf::from("/usr/bin/gh"),
    ]
}

#[cfg(all(unix, not(target_os = "macos")))]
fn standard_gh_locations() -> Vec<PathBuf> {
    vec![
        PathBuf::from("/usr/bin/gh"),
        PathBuf::from("/usr/local/bin/gh"),
        PathBuf::from("/snap/bin/gh"),
    ]
}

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

    /// Resolve the executable path on disk (checking PATH + standard OS install locations).
    pub fn discover(&self) -> Option<PathBuf> {
        discover_gh_executable(&self.binary_path)
    }

    /// Perform a full, non-sensitive health check including live `gh api user` verification.
    ///
    /// Never runs `gh auth token` and never exposes credentials.
    pub fn diagnostics(&self, host: &str) -> GhDiagnostics {
        let host = if host.trim().is_empty() {
            "github.com".to_string()
        } else {
            host.trim().to_string()
        };
        let checked_at = utc_now_rfc3339();

        let Some(resolved_path) = self.discover() else {
            return GhDiagnostics {
                health_state: GhHealthState::NotInstalled,
                configured_path: self.binary_path.clone(),
                resolved_path: None,
                version: None,
                host,
                protocol: None,
                accounts: Vec::new(),
                profile: None,
                api_reachable: false,
                checked_at,
                detail: Some(
                    "GitHub CLI (gh) was not found on PATH or standard install locations. Install from https://cli.github.com/.".to_string(),
                ),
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
            Ok(out) => {
                return GhDiagnostics {
                    health_state: GhHealthState::CannotExecute,
                    configured_path: self.binary_path.clone(),
                    resolved_path: Some(resolved_path),
                    version: None,
                    host,
                    protocol: None,
                    accounts: Vec::new(),
                    profile: None,
                    api_reachable: false,
                    checked_at,
                    detail: Some(redact_secrets(&out.combined_trimmed())),
                };
            }
            Err(err) => {
                return GhDiagnostics {
                    health_state: GhHealthState::CannotExecute,
                    configured_path: self.binary_path.clone(),
                    resolved_path: Some(resolved_path),
                    version: None,
                    host,
                    protocol: None,
                    accounts: Vec::new(),
                    profile: None,
                    api_reachable: false,
                    checked_at,
                    detail: Some(redact_secrets(&err.to_string())),
                };
            }
        };

        let auth_out = match run_command(&exe, &["auth", "status", "--hostname", &host]) {
            Ok(out) => out,
            Err(err) => {
                return GhDiagnostics {
                    health_state: GhHealthState::CheckFailed,
                    configured_path: self.binary_path.clone(),
                    resolved_path: Some(resolved_path),
                    version,
                    host,
                    protocol: None,
                    accounts: Vec::new(),
                    profile: None,
                    api_reachable: false,
                    checked_at,
                    detail: Some(redact_secrets(&err.to_string())),
                };
            }
        };

        let combined = redact_secrets(&auth_out.combined_trimmed());
        let protocol = combined.lines().find_map(|l| {
            let lower = l.to_ascii_lowercase();
            if lower.contains("git operations protocol:") {
                l.split(':').nth(1).map(|p| p.trim().to_string())
            } else {
                None
            }
        });
        let parsed = parse_gh_auth_status(&combined, auth_out.success());

        if parsed.state == AuthState::Unauthenticated {
            return GhDiagnostics {
                health_state: GhHealthState::AuthRequired,
                configured_path: self.binary_path.clone(),
                resolved_path: Some(resolved_path),
                version,
                host,
                protocol,
                accounts: Vec::new(),
                profile: None,
                api_reachable: false,
                checked_at,
                detail: parsed.summary,
            };
        }

        if parsed.state == AuthState::Error {
            return GhDiagnostics {
                health_state: GhHealthState::CheckFailed,
                configured_path: self.binary_path.clone(),
                resolved_path: Some(resolved_path),
                version,
                host,
                protocol,
                accounts: parsed.accounts,
                profile: None,
                api_reachable: false,
                checked_at,
                detail: parsed.summary,
            };
        }

        // Verify live API connectivity & fetch non-sensitive account profile via official `gh api user`.
        let api_args = if host == "github.com" {
            vec!["api", "user"]
        } else {
            vec!["api", "--hostname", &host, "user"]
        };
        match run_command(&exe, &api_args) {
            Ok(out) if out.success() => {
                let profile = serde_json::from_str::<serde_json::Value>(&out.stdout)
                    .ok()
                    .and_then(|v| {
                        let login = v.get("login")?.as_str()?.to_string();
                        let name = v
                            .get("name")
                            .and_then(|n| n.as_str())
                            .map(str::to_string)
                            .filter(|s| !s.is_empty());
                        let avatar_url = v
                            .get("avatar_url")
                            .and_then(|n| n.as_str())
                            .map(str::to_string);
                        let html_url = v
                            .get("html_url")
                            .and_then(|n| n.as_str())
                            .map(str::to_string)
                            .unwrap_or_else(|| format!("https://{host}/{login}"));
                        Some(GhAccountProfile {
                            login,
                            name,
                            avatar_url,
                            html_url,
                        })
                    });
                GhDiagnostics {
                    health_state: GhHealthState::InstalledWorking,
                    configured_path: self.binary_path.clone(),
                    resolved_path: Some(resolved_path),
                    version,
                    host,
                    protocol,
                    accounts: parsed.accounts,
                    profile,
                    api_reachable: true,
                    checked_at,
                    detail: Some("authenticated and verified via GitHub API".to_string()),
                }
            }
            Ok(out) => GhDiagnostics {
                health_state: GhHealthState::CheckFailed,
                configured_path: self.binary_path.clone(),
                resolved_path: Some(resolved_path),
                version,
                host,
                protocol,
                accounts: parsed.accounts,
                profile: None,
                api_reachable: false,
                checked_at,
                detail: Some(format!(
                    "authenticated locally, but GitHub API verification failed: {}",
                    redact_secrets(&out.combined_trimmed())
                )),
            },
            Err(err) => GhDiagnostics {
                health_state: GhHealthState::CheckFailed,
                configured_path: self.binary_path.clone(),
                resolved_path: Some(resolved_path),
                version,
                host,
                protocol,
                accounts: parsed.accounts,
                profile: None,
                api_reachable: false,
                checked_at,
                detail: Some(redact_secrets(&err.to_string())),
            },
        }
    }

    /// Log out of `host` using the official `gh auth logout` command (non-interactive for GUI).
    pub fn logout_host(&self, host: &str) -> Result<()> {
        let exe = self.require_installed()?;
        let exe_s = exe.to_string_lossy();
        let target_host = if host.trim().is_empty() {
            "github.com"
        } else {
            host.trim()
        };
        let out = run_command(&exe_s, &["auth", "logout", "--hostname", target_host])?;
        if !out.success() {
            return Err(ProGitError::Process(format!(
                "gh auth logout failed: {}",
                redact_secrets(&out.combined_trimmed())
            )));
        }
        Ok(())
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
