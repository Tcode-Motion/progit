//! Loading, saving, initializing, safely updating, and rendering config files.

use std::path::Path;

use progit_core::platform::write_file_atomic;
use progit_core::redact::redact_secrets;
use progit_core::{ProGitError, Result};

use crate::schema::{migrate_toml_value, Config};

/// Result of loading a configuration file from disk.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LoadedConfig {
    /// Parsed and validated configuration.
    pub config: Config,
    /// Whether the file was migrated from an older/unversioned schema.
    pub migrated: bool,
}

/// Outcome of initializing the default configuration file.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum InitOutcome {
    /// A new configuration file was created.
    Created,
    /// A configuration file already existed and was left untouched.
    AlreadyExists,
    /// An existing configuration file was overwritten because `force` was set.
    Overwritten,
}

/// Load, migrate if needed, and validate configuration from `path`.
pub fn load(path: &Path) -> Result<LoadedConfig> {
    if !path.exists() {
        return Err(ProGitError::Config(format!(
            "configuration file not found at '{}'; run `pgh init` to create it",
            path.display()
        )));
    }

    let raw = std::fs::read_to_string(path).map_err(|err| {
        ProGitError::Config(format!(
            "failed to read configuration '{}': {err}",
            path.display()
        ))
    })?;

    let value: toml::Value = toml::from_str(&raw).map_err(|err| {
        ProGitError::Config(format!(
            "failed to parse TOML configuration '{}': {err}",
            path.display()
        ))
    })?;

    let (config, migrated) = migrate_toml_value(value)?;
    Ok(LoadedConfig { config, migrated })
}

/// Load configuration if it exists, or return defaults if it does not yet exist.
pub fn load_or_default(path: &Path) -> Result<Config> {
    if path.exists() {
        Ok(load(path)?.config)
    } else {
        Ok(Config::default())
    }
}

/// Validate and atomically write `config` to `path` as TOML.
pub fn save_atomic(path: &Path, config: &Config) -> Result<()> {
    config.validate()?;
    let toml_text = toml::to_string_pretty(config)
        .map_err(|err| ProGitError::Config(format!("failed to serialize configuration: {err}")))?;
    write_file_atomic(path, toml_text.as_bytes())
}

/// Create a default configuration file at `path` unless one already exists.
pub fn init_default(path: &Path, force: bool) -> Result<InitOutcome> {
    let existed = path.exists();
    if existed && !force {
        return Ok(InitOutcome::AlreadyExists);
    }
    let config = Config::default();
    save_atomic(path, &config)?;
    Ok(if existed {
        InitOutcome::Overwritten
    } else {
        InitOutcome::Created
    })
}

/// Safely update an existing configuration file (load -> mutate -> validate -> atomic save).
pub fn update<F>(path: &Path, updater: F) -> Result<Config>
where
    F: FnOnce(&mut Config) -> Result<()>,
{
    let mut config = load(path)?.config;
    updater(&mut config)?;
    save_atomic(path, &config)?;
    Ok(config)
}

/// Render configuration as redacted pretty TOML safe for stdout/logs.
pub fn render_toml_redacted(config: &Config) -> Result<String> {
    let text = toml::to_string_pretty(config)
        .map_err(|err| ProGitError::Config(format!("failed to serialize configuration: {err}")))?;
    Ok(redact_secrets(&text))
}

/// Render configuration as redacted pretty JSON safe for stdout/logs.
pub fn render_json_redacted(config: &Config) -> Result<String> {
    let text = serde_json::to_string_pretty(config)
        .map_err(|err| ProGitError::Config(format!("failed to serialize configuration: {err}")))?;
    Ok(redact_secrets(&text))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::schema::{RepoVisibility, CURRENT_CONFIG_VERSION};

    #[test]
    fn init_load_and_update_round_trip() {
        let dir = match tempfile::tempdir() {
            Ok(dir) => dir,
            Err(err) => panic!("tempdir failed: {err}"),
        };
        let path = dir.path().join("config.toml");

        assert_eq!(init_default(&path, false).ok(), Some(InitOutcome::Created));
        assert_eq!(
            init_default(&path, false).ok(),
            Some(InitOutcome::AlreadyExists)
        );

        let loaded = match load(&path) {
            Ok(l) => l,
            Err(err) => panic!("load failed: {err}"),
        };
        assert!(!loaded.migrated);
        assert_eq!(loaded.config.schema_version, CURRENT_CONFIG_VERSION);
        assert_eq!(loaded.config.git.binary_path, "git");
        assert_eq!(
            loaded.config.github.default_visibility,
            RepoVisibility::Private
        );

        let updated = match update(&path, |cfg| {
            cfg.general.log_level = "debug".to_string();
            Ok(())
        }) {
            Ok(cfg) => cfg,
            Err(err) => panic!("update failed: {err}"),
        };
        assert_eq!(updated.general.log_level, "debug");

        assert_eq!(
            init_default(&path, true).ok(),
            Some(InitOutcome::Overwritten)
        );
        let reset = match load(&path) {
            Ok(l) => l,
            Err(err) => panic!("reload failed: {err}"),
        };
        assert_eq!(reset.config.general.log_level, "info");
    }

    #[test]
    fn migrates_unversioned_toml_to_v1() {
        let dir = match tempfile::tempdir() {
            Ok(dir) => dir,
            Err(err) => panic!("tempdir failed: {err}"),
        };
        let path = dir.path().join("legacy.toml");
        let write_res = std::fs::write(&path, "[general]\nlog_level = \"warn\"\n");
        assert!(write_res.is_ok());

        let loaded = match load(&path) {
            Ok(l) => l,
            Err(err) => panic!("migration failed: {err}"),
        };
        assert!(loaded.migrated);
        assert_eq!(loaded.config.schema_version, CURRENT_CONFIG_VERSION);
        assert_eq!(loaded.config.general.log_level, "warn");
    }

    #[test]
    fn rejects_invalid_toml_and_future_schema_version() {
        let dir = match tempfile::tempdir() {
            Ok(dir) => dir,
            Err(err) => panic!("tempdir failed: {err}"),
        };
        let bad_toml = dir.path().join("bad.toml");
        assert!(std::fs::write(&bad_toml, "not = [valid").is_ok());
        assert!(load(&bad_toml).is_err());

        let future = dir.path().join("future.toml");
        assert!(std::fs::write(&future, "schema_version = 999\n").is_ok());
        match load(&future) {
            Ok(_) => panic!("future version must fail"),
            Err(err) => assert!(err.to_string().contains("newer than supported")),
        }

        let bad_level = dir.path().join("bad_level.toml");
        assert!(std::fs::write(
            &bad_level,
            "schema_version = 2\n[general]\nlog_level = \"verbose\"\n"
        )
        .is_ok());
        assert!(load(&bad_level).is_err());
    }
}
