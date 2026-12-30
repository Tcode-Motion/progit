//! `progit-config` — Configuration schema, defaults, validation, migrations,
//! and atomic TOML persistence for ProGit (`pgh`).

pub mod schema;
pub mod store;

pub use schema::{
    parse_simple_semver, AppearanceConfig, BackupConfig, Config, GeneralConfig, GitConfig,
    GithubConfig, OutputFormat, RepoVisibility, StorageConfig, ThemePreference, UiDensity,
    WorkspaceConfig, CURRENT_CONFIG_VERSION,
};
pub use store::{
    init_default, load, load_or_default, render_json_redacted, render_toml_redacted, save_atomic,
    update, InitOutcome, LoadedConfig,
};
