//! `progit-core` — Core domain types, error contracts, cross-platform path
//! resolution, process execution, secret redaction, and safe tool installation
//! planning shared across all ProGit crates.

pub mod error;
pub mod installer;
pub mod paths;
pub mod platform;
pub mod redact;
pub mod time;

pub use error::{ExitCode, ProGitError, Result};
pub use paths::AppPaths;
