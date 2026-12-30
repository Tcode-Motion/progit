//! Configuration schema, defaults, validation, and version migrations.

use std::path::PathBuf;

use serde::{Deserialize, Serialize};

use progit_core::{ProGitError, Result};

/// Current supported configuration schema version.
pub const CURRENT_CONFIG_VERSION: u32 = 1;

const VALID_LOG_LEVELS: &[&str] = &["error", "warn", "info", "debug", "trace"];

/// Root ProGit TOML configuration.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct Config {
    /// Configuration schema version for safe migrations.
    pub schema_version: u32,
    /// General CLI preferences.
    pub general: GeneralConfig,
    /// Local storage path overrides.
    pub storage: StorageConfig,
    /// Official Git CLI settings.
    pub git: GitConfig,
    /// Official GitHub CLI settings.
    pub github: GithubConfig,
}

impl Default for Config {
    fn default() -> Self {
        Self {
            schema_version: CURRENT_CONFIG_VERSION,
            general: GeneralConfig::default(),
            storage: StorageConfig::default(),
            git: GitConfig::default(),
            github: GithubConfig::default(),
        }
    }
}

/// General CLI preferences.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct GeneralConfig {
    /// Default output format (`text` or `json`).
    pub output_format: OutputFormat,
    /// Default diagnostic log level (`error`, `warn`, `info`, `debug`, `trace`).
    pub log_level: String,
}

impl Default for GeneralConfig {
    fn default() -> Self {
        Self {
            output_format: OutputFormat::Text,
            log_level: "info".to_string(),
        }
    }
}

/// Supported CLI output formats.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "lowercase")]
pub enum OutputFormat {
    /// Human-readable terminal output.
    #[default]
    Text,
    /// Structured JSON output.
    Json,
}

/// Optional local storage directory/file overrides.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(default)]
pub struct StorageConfig {
    /// Optional explicit SQLite database path override.
    pub database_path: Option<PathBuf>,
    /// Optional explicit cache directory override.
    pub cache_dir: Option<PathBuf>,
}

/// Official Git CLI configuration.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct GitConfig {
    /// Executable name or explicit path to the official `git` CLI.
    pub binary_path: String,
    /// Minimum required Git version (`major.minor.patch`).
    pub min_version: String,
}

impl Default for GitConfig {
    fn default() -> Self {
        Self {
            binary_path: "git".to_string(),
            min_version: "2.25.0".to_string(),
        }
    }
}

/// Official GitHub CLI configuration.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct GithubConfig {
    /// Executable name or explicit path to the official `gh` CLI.
    pub gh_binary_path: String,
    /// Prefer official `gh` CLI for GitHub integration when installed.
    pub use_gh_cli: bool,
    /// Default visibility for newly created GitHub repositories (future phases).
    pub default_visibility: RepoVisibility,
}

impl Default for GithubConfig {
    fn default() -> Self {
        Self {
            gh_binary_path: "gh".to_string(),
            use_gh_cli: true,
            default_visibility: RepoVisibility::Private,
        }
    }
}

/// Default visibility for newly created GitHub repositories.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "lowercase")]
pub enum RepoVisibility {
    /// Private repository (secure default).
    #[default]
    Private,
    /// Public repository.
    Public,
}

impl Config {
    /// Validate all configuration fields and invariants.
    pub fn validate(&self) -> Result<()> {
        if self.schema_version == 0 {
            return Err(ProGitError::Config(
                "schema_version must be >= 1".to_string(),
            ));
        }
        if self.schema_version > CURRENT_CONFIG_VERSION {
            return Err(ProGitError::Config(format!(
                "unsupported configuration schema_version {} (this build supports up to {})",
                self.schema_version, CURRENT_CONFIG_VERSION
            )));
        }

        let level = self.general.log_level.to_ascii_lowercase();
        if !VALID_LOG_LEVELS.contains(&level.as_str()) {
            return Err(ProGitError::Config(format!(
                "invalid general.log_level '{}'; expected one of: {}",
                self.general.log_level,
                VALID_LOG_LEVELS.join(", ")
            )));
        }

        if self.git.binary_path.trim().is_empty() {
            return Err(ProGitError::Config(
                "git.binary_path must not be empty".to_string(),
            ));
        }

        if parse_simple_semver(&self.git.min_version).is_none() {
            return Err(ProGitError::Config(format!(
                "invalid git.min_version '{}'; expected major.minor or major.minor.patch",
                self.git.min_version
            )));
        }

        if self.github.gh_binary_path.trim().is_empty() {
            return Err(ProGitError::Config(
                "github.gh_binary_path must not be empty".to_string(),
            ));
        }

        if let Some(ref db_path) = self.storage.database_path {
            if db_path.as_os_str().is_empty() {
                return Err(ProGitError::Config(
                    "storage.database_path must not be empty when set".to_string(),
                ));
            }
        }

        Ok(())
    }
}

/// Migrate a raw TOML value to the current `Config` schema version.
///
/// Returns `(config, migrated)` where `migrated` is `true` if the on-disk file
/// was upgraded from an older/unversioned layout.
pub fn migrate_toml_value(mut value: toml::Value) -> Result<(Config, bool)> {
    let table = value.as_table_mut().ok_or_else(|| {
        ProGitError::Config("configuration root must be a TOML table".to_string())
    })?;

    let mut migrated = false;
    match table.get("schema_version") {
        None => {
            table.insert(
                "schema_version".to_string(),
                toml::Value::Integer(i64::from(CURRENT_CONFIG_VERSION)),
            );
            migrated = true;
        }
        Some(toml::Value::Integer(ver)) => {
            if *ver <= 0 {
                return Err(ProGitError::Config(
                    "schema_version must be a positive integer".to_string(),
                ));
            }
            if *ver > i64::from(CURRENT_CONFIG_VERSION) {
                return Err(ProGitError::Config(format!(
                    "configuration schema_version {ver} is newer than supported version {CURRENT_CONFIG_VERSION}; please upgrade pgh"
                )));
            }
        }
        Some(_) => {
            return Err(ProGitError::Config(
                "schema_version must be an integer".to_string(),
            ));
        }
    }

    let config: Config = value
        .try_into()
        .map_err(|err: toml::de::Error| ProGitError::Config(format!("invalid config: {err}")))?;
    config.validate()?;
    Ok((config, migrated))
}

/// Parse a simple `major.minor` or `major.minor.patch` version tuple.
pub fn parse_simple_semver(raw: &str) -> Option<(u32, u32, u32)> {
    let trimmed = raw.trim();
    if trimmed.is_empty() {
        return None;
    }
    let mut parts = trimmed.split('.');
    let major = parts.next()?.parse::<u32>().ok()?;
    let minor = parts.next()?.parse::<u32>().ok()?;
    let patch = match parts.next() {
        Some(p) => p.parse::<u32>().ok()?,
        None => 0,
    };
    if parts.next().is_some() {
        return None;
    }
    Some((major, minor, patch))
}
