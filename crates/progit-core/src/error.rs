//! Core error types and exit codes shared across ProGit crates.

use thiserror::Error;

/// Shared result type for ProGit library crates.
pub type Result<T> = std::result::Result<T, ProGitError>;

/// Standardized CLI exit codes documented in `docs/CLI_SPECIFICATION.md`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[repr(i32)]
pub enum ExitCode {
    /// Operation completed successfully.
    Success = 0,
    /// General runtime error.
    GeneralError = 1,
    /// Invalid CLI arguments or usage error.
    UsageError = 2,
    /// Verification or integrity check failed.
    VerificationFailed = 3,
    /// Authentication or credential error.
    AuthError = 4,
    /// Dirty working tree or unsafe state blocking operation.
    UnsafeState = 5,
    /// User cancelled an interactive confirmation.
    Cancelled = 6,
}

impl ExitCode {
    /// Return the integer exit status code.
    pub fn as_i32(self) -> i32 {
        self as i32
    }
}

/// Core error type returned by ProGit library crates.
#[derive(Debug, Error)]
pub enum ProGitError {
    /// Configuration error (missing, malformed, unsupported version, or invalid values).
    #[error("configuration error: {0}")]
    Config(String),

    /// Local storage / SQLite database error.
    #[error("storage error: {0}")]
    Storage(String),

    /// External executable discovery or execution error.
    #[error("process error: {0}")]
    Process(String),

    /// Required external tool (e.g., `git`, `gh`) is missing or incompatible.
    #[error("dependency error: {0}")]
    Dependency(String),

    /// Path resolution or filesystem permission error.
    #[error("path error: {0}")]
    Path(String),

    /// Validation error on user-supplied or loaded data.
    #[error("validation error: {0}")]
    Validation(String),

    /// Standard I/O failure.
    #[error("I/O error: {0}")]
    Io(#[from] std::io::Error),
}
