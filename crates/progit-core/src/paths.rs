//! Cross-platform application path resolution for ProGit.
//!
//! Resolves standard OS locations via `directories::ProjectDirs`, while also
//! honoring explicit environment overrides (`PROGIT_CONFIG_DIR`,
//! `PROGIT_DATA_DIR`, `PROGIT_CACHE_DIR`) for isolated tests and portable use.

use std::path::{Path, PathBuf};

use directories::ProjectDirs;
use serde::Serialize;

use crate::error::{ProGitError, Result};

/// Default configuration filename inside the config directory.
pub const CONFIG_FILE_NAME: &str = "config.toml";
/// Default SQLite database filename inside the data directory.
pub const DATABASE_FILE_NAME: &str = "progit.db";

/// Environment variable overriding the configuration directory.
pub const ENV_CONFIG_DIR: &str = "PROGIT_CONFIG_DIR";
/// Environment variable overriding the data directory.
pub const ENV_DATA_DIR: &str = "PROGIT_DATA_DIR";
/// Environment variable overriding the cache directory.
pub const ENV_CACHE_DIR: &str = "PROGIT_CACHE_DIR";

/// Resolved OS-specific paths for ProGit runtime state.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct AppPaths {
    /// Directory containing configuration files.
    pub config_dir: PathBuf,
    /// Full path to the active configuration file.
    pub config_file: PathBuf,
    /// Directory containing persistent application data (e.g., SQLite DB).
    pub data_dir: PathBuf,
    /// Full path to the local SQLite database file.
    pub database_file: PathBuf,
    /// Directory containing ephemeral cache data.
    pub cache_dir: PathBuf,
}

impl AppPaths {
    /// Resolve application paths from environment overrides or OS defaults.
    pub fn resolve() -> Result<Self> {
        let env_config = non_empty_env(ENV_CONFIG_DIR);
        let env_data = non_empty_env(ENV_DATA_DIR);
        let env_cache = non_empty_env(ENV_CACHE_DIR);

        let project_dirs = if env_config.is_none() || env_data.is_none() || env_cache.is_none() {
            Some(ProjectDirs::from("io", "progit", "ProGit").ok_or_else(|| {
                ProGitError::Path("could not determine OS user directories for ProGit".to_string())
            })?)
        } else {
            None
        };

        let config_dir = match (env_config, project_dirs.as_ref()) {
            (Some(dir), _) => dir,
            (None, Some(dirs)) => dirs.config_dir().to_path_buf(),
            (None, None) => {
                return Err(ProGitError::Path(
                    "failed to resolve config_dir".to_string(),
                ));
            }
        };

        let data_dir = match (env_data, project_dirs.as_ref()) {
            (Some(dir), _) => dir,
            (None, Some(dirs)) => dirs.data_local_dir().to_path_buf(),
            (None, None) => {
                return Err(ProGitError::Path("failed to resolve data_dir".to_string()));
            }
        };

        let cache_dir = match (env_cache, project_dirs.as_ref()) {
            (Some(dir), _) => dir,
            (None, Some(dirs)) => dirs.cache_dir().to_path_buf(),
            (None, None) => {
                return Err(ProGitError::Path("failed to resolve cache_dir".to_string()));
            }
        };

        Ok(Self {
            config_file: config_dir.join(CONFIG_FILE_NAME),
            config_dir,
            database_file: data_dir.join(DATABASE_FILE_NAME),
            data_dir,
            cache_dir,
        })
    }

    /// Return a copy of `AppPaths` using an explicit configuration file path.
    pub fn with_config_file(mut self, path: PathBuf) -> Self {
        if let Some(parent) = path.parent().filter(|p| !p.as_os_str().is_empty()) {
            self.config_dir = parent.to_path_buf();
        }
        self.config_file = path;
        self
    }

    /// Return a copy of `AppPaths` using an explicit database file path.
    pub fn with_database_file(mut self, path: PathBuf) -> Self {
        if let Some(parent) = path.parent().filter(|p| !p.as_os_str().is_empty()) {
            self.data_dir = parent.to_path_buf();
        }
        self.database_file = path;
        self
    }

    /// Return a copy of `AppPaths` using an explicit cache directory path.
    pub fn with_cache_dir(mut self, path: PathBuf) -> Self {
        self.cache_dir = path;
        self
    }

    /// Create `AppPaths` rooted inside an arbitrary base directory (useful for tests).
    pub fn from_root(root: &Path) -> Self {
        let config_dir = root.join("config");
        let data_dir = root.join("data");
        let cache_dir = root.join("cache");
        Self {
            config_file: config_dir.join(CONFIG_FILE_NAME),
            config_dir,
            database_file: data_dir.join(DATABASE_FILE_NAME),
            data_dir,
            cache_dir,
        }
    }
}

fn non_empty_env(name: &str) -> Option<PathBuf> {
    std::env::var_os(name)
        .filter(|value| !value.is_empty())
        .map(PathBuf::from)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn from_root_builds_expected_layout() {
        let root = Path::new("test-root");
        let paths = AppPaths::from_root(root);
        assert_eq!(paths.config_dir, root.join("config"));
        assert_eq!(
            paths.config_file,
            root.join("config").join(CONFIG_FILE_NAME)
        );
        assert_eq!(paths.data_dir, root.join("data"));
        assert_eq!(
            paths.database_file,
            root.join("data").join(DATABASE_FILE_NAME)
        );
        assert_eq!(paths.cache_dir, root.join("cache"));
    }

    #[test]
    fn with_config_file_updates_parent_dir() {
        let paths = AppPaths::from_root(Path::new("base"));
        let custom = PathBuf::from("custom-dir").join("my-pgh.toml");
        let updated = paths.with_config_file(custom.clone());
        assert_eq!(updated.config_file, custom);
        assert_eq!(updated.config_dir, PathBuf::from("custom-dir"));
    }
}
