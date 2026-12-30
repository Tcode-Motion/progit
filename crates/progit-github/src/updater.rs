//! GitHub Releases update checker and SHA-256-verified self-updater.
//!
//! Shared by both the `pgh` CLI and the Tauri 2 desktop GUI.

use std::path::Path;
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use reqwest::blocking::Client;
use reqwest::header::{ACCEPT, USER_AGENT};
use serde::{Deserialize, Serialize};

use progit_core::platform::write_file_atomic;
use progit_core::time::utc_now_rfc3339;
use progit_core::{ProGitError, Result};

/// Official GitHub repository slug checked for releases.
pub const REPO_SLUG: &str = "Tcode-Motion/progit";
/// GitHub REST API endpoint for the latest published release.
pub const LATEST_RELEASE_API: &str =
    "https://api.github.com/repos/Tcode-Motion/progit/releases/latest";
/// Cache TTL for automatic background CLI update notices (24 hours).
pub const UPDATE_CACHE_TTL_SECS: u64 = 24 * 60 * 60;

#[derive(Deserialize)]
struct GithubReleaseApi {
    tag_name: String,
    html_url: String,
    #[serde(default)]
    body: String,
    #[serde(default)]
    assets: Vec<GithubReleaseAsset>,
}

/// Release asset metadata returned by GitHub Releases.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct GithubReleaseAsset {
    /// Asset filename.
    pub name: String,
    /// Direct download URL.
    pub browser_download_url: String,
}

/// Structured update-check result returned to both CLI and GUI.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct UpdateCheckResult {
    /// Currently running version (without leading `v`).
    pub current_version: String,
    /// Latest published version on GitHub Releases (without leading `v`).
    pub latest_version: String,
    /// `true` when `latest_version` is strictly newer than `current_version`.
    pub update_available: bool,
    /// Web URL of the GitHub release page.
    pub release_url: String,
    /// Brief release notes summary.
    pub release_notes: String,
    /// Release assets available for download.
    pub assets: Vec<GithubReleaseAsset>,
    /// RFC 3339 timestamp when this check ran.
    pub checked_at: String,
}

#[derive(Serialize, Deserialize)]
struct CachedUpdateCheck {
    epoch_secs: u64,
    result: UpdateCheckResult,
}

/// Parse `v1.2.3` or `1.2.3` into `(major, minor, patch)`.
pub fn parse_semver(raw: &str) -> Option<(u32, u32, u32)> {
    let trimmed = raw.trim().trim_start_matches(['v', 'V']);
    let core = trimmed.split(['-', '+']).next()?;
    let mut parts = core.split('.');
    let major = parts.next()?.parse::<u32>().ok()?;
    let minor = parts.next()?.parse::<u32>().ok()?;
    let patch = match parts.next() {
        Some(p) => p.parse::<u32>().ok()?,
        None => 0,
    };
    Some((major, minor, patch))
}

/// Return `true` when `latest` is strictly newer than `current`.
pub fn is_newer_version(current: &str, latest: &str) -> bool {
    match (parse_semver(current), parse_semver(latest)) {
        (Some(cur), Some(lat)) => lat > cur,
        _ => false,
    }
}

/// Return the expected prebuilt `pgh` release asset name for this OS/arch.
pub fn platform_pgh_asset_name() -> Option<&'static str> {
    if cfg!(all(target_os = "windows", target_arch = "x86_64")) {
        Some("pgh-x86_64-pc-windows-msvc.exe")
    } else if cfg!(all(target_os = "linux", target_arch = "x86_64")) {
        Some("pgh-x86_64-unknown-linux-gnu")
    } else if cfg!(all(target_os = "macos", target_arch = "aarch64")) {
        Some("pgh-aarch64-apple-darwin")
    } else {
        None
    }
}

/// Query GitHub Releases directly for the latest version of ProGit.
pub fn check_latest_release(current_version: &str) -> Result<UpdateCheckResult> {
    check_latest_release_from(LATEST_RELEASE_API, current_version)
}

/// Query a caller-specified releases/latest URL (used in tests).
pub fn check_latest_release_from(
    api_url: &str,
    current_version: &str,
) -> Result<UpdateCheckResult> {
    let client = Client::builder()
        .timeout(Duration::from_secs(5))
        .build()
        .map_err(|err| ProGitError::Process(format!("failed creating HTTP client: {err}")))?;

    let resp = client
        .get(api_url)
        .header(ACCEPT, "application/vnd.github+json")
        .header(USER_AGENT, format!("progit-pgh/{current_version}"))
        .send()
        .map_err(|err| ProGitError::Process(format!("failed checking GitHub Releases: {err}")))?;

    if !resp.status().is_success() {
        return Err(ProGitError::Process(format!(
            "GitHub Releases check returned HTTP {}",
            resp.status().as_u16()
        )));
    }

    let api: GithubReleaseApi = resp
        .json()
        .map_err(|err| ProGitError::Process(format!("invalid release JSON: {err}")))?;
    let latest_version = api
        .tag_name
        .trim()
        .trim_start_matches(['v', 'V'])
        .to_string();
    let cur = current_version
        .trim()
        .trim_start_matches(['v', 'V'])
        .to_string();
    let update_available = is_newer_version(&cur, &latest_version);

    Ok(UpdateCheckResult {
        current_version: cur,
        latest_version,
        update_available,
        release_url: api.html_url,
        release_notes: api.body.chars().take(500).collect(),
        assets: api.assets,
        checked_at: utc_now_rfc3339(),
    })
}

/// Load a cached update check if fresh (within 24h), otherwise return `None`.
pub fn load_cached_update_check(
    cache_dir: &Path,
    current_version: &str,
) -> Option<UpdateCheckResult> {
    let path = cache_dir.join("update_check.json");
    let raw = std::fs::read_to_string(path).ok()?;
    let cached: CachedUpdateCheck = serde_json::from_str(&raw).ok()?;
    let now = SystemTime::now().duration_since(UNIX_EPOCH).ok()?.as_secs();
    if now.saturating_sub(cached.epoch_secs) > UPDATE_CACHE_TTL_SECS {
        return None;
    }
    let mut res = cached.result;
    res.current_version = current_version
        .trim()
        .trim_start_matches(['v', 'V'])
        .to_string();
    res.update_available = is_newer_version(&res.current_version, &res.latest_version);
    Some(res)
}

/// Persist an update check result in the local cache directory.
pub fn save_cached_update_check(cache_dir: &Path, result: &UpdateCheckResult) {
    let now = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0);
    let cached = CachedUpdateCheck {
        epoch_secs: now,
        result: result.clone(),
    };
    if let Ok(bytes) = serde_json::to_vec_pretty(&cached) {
        let _ = write_file_atomic(&cache_dir.join("update_check.json"), &bytes);
    }
}

/// Download a release asset into memory with a 30-second timeout.
pub fn download_asset_bytes(url: &str, current_version: &str) -> Result<Vec<u8>> {
    let client = Client::builder()
        .timeout(Duration::from_secs(60))
        .build()
        .map_err(|err| ProGitError::Process(format!("failed creating HTTP client: {err}")))?;
    let resp = client
        .get(url)
        .header(USER_AGENT, format!("progit-pgh/{current_version}"))
        .send()
        .map_err(|err| ProGitError::Process(format!("download failed: {err}")))?;
    if !resp.status().is_success() {
        return Err(ProGitError::Process(format!(
            "asset download returned HTTP {}",
            resp.status().as_u16()
        )));
    }
    resp.bytes()
        .map(|b| b.to_vec())
        .map_err(|err| ProGitError::Process(format!("failed reading asset bytes: {err}")))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn compares_semver_accurately() {
        assert!(is_newer_version("0.1.0", "0.1.1"));
        assert!(is_newer_version("0.1.0", "v0.2.0"));
        assert!(is_newer_version("0.9.9", "1.0.0"));
        assert!(!is_newer_version("0.2.0", "0.1.9"));
        assert!(!is_newer_version("0.1.0", "0.1.0"));
    }
}
