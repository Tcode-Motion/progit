//! Cross-platform filesystem, permission, and process execution abstractions.

use std::ffi::OsStr;
use std::io::Write;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};

use serde::Serialize;
use tempfile::NamedTempFile;

use crate::error::{ProGitError, Result};

/// Result of inspecting directory existence, writability, and permissions.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct DirectoryPermissionStatus {
    /// Path inspected.
    pub path: PathBuf,
    /// Whether the path exists and is a directory.
    pub exists: bool,
    /// Whether the current process can create files in the directory.
    pub writable: bool,
    /// Human-readable permission summary (e.g., POSIX mode or Windows note).
    pub mode_summary: String,
    /// Optional warning (e.g., group/world-readable private directory on Unix).
    pub warning: Option<String>,
}

/// Captured output from running an external executable without a shell.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CommandOutput {
    /// Exit status code, or `None` if terminated by a signal.
    pub exit_code: Option<i32>,
    /// Captured UTF-8 (lossy) stdout.
    pub stdout: String,
    /// Captured UTF-8 (lossy) stderr.
    pub stderr: String,
}

impl CommandOutput {
    /// Returns `true` when the command exited with code `0`.
    pub fn success(&self) -> bool {
        self.exit_code == Some(0)
    }

    /// Return the combined stdout/stderr text trimmed.
    pub fn combined_trimmed(&self) -> String {
        let mut parts = Vec::new();
        let out = self.stdout.trim();
        let err = self.stderr.trim();
        if !out.is_empty() {
            parts.push(out);
        }
        if !err.is_empty() {
            parts.push(err);
        }
        parts.join("\n")
    }
}

/// Ensure a directory exists with private permissions where supported by the OS.
pub fn ensure_private_dir(path: &Path) -> Result<()> {
    if !path.exists() {
        std::fs::create_dir_all(path).map_err(|err| {
            ProGitError::Path(format!(
                "failed to create directory '{}': {err}",
                path.display()
            ))
        })?;
    }
    set_private_dir_permissions(path)?;
    Ok(())
}

/// Apply owner-only directory permissions on Unix (`0700`); no-op on Windows.
#[cfg(unix)]
pub fn set_private_dir_permissions(path: &Path) -> Result<()> {
    use std::os::unix::fs::PermissionsExt;
    let mut perms = std::fs::metadata(path)?.permissions();
    perms.set_mode(0o700);
    std::fs::set_permissions(path, perms)?;
    Ok(())
}

/// Apply owner-only directory permissions on Windows (relies on user-profile ACLs).
#[cfg(not(unix))]
pub fn set_private_dir_permissions(path: &Path) -> Result<()> {
    if !path.is_dir() {
        return Err(ProGitError::Path(format!(
            "expected directory at '{}'",
            path.display()
        )));
    }
    Ok(())
}

/// Apply owner-only file permissions on Unix (`0600`); no-op on Windows.
#[cfg(unix)]
pub fn set_private_file_permissions(path: &Path) -> Result<()> {
    use std::os::unix::fs::PermissionsExt;
    let mut perms = std::fs::metadata(path)?.permissions();
    perms.set_mode(0o600);
    std::fs::set_permissions(path, perms)?;
    Ok(())
}

/// Apply owner-only file permissions on Windows (relies on user-profile ACLs).
#[cfg(not(unix))]
pub fn set_private_file_permissions(path: &Path) -> Result<()> {
    if !path.is_file() {
        return Err(ProGitError::Path(format!(
            "expected file at '{}'",
            path.display()
        )));
    }
    Ok(())
}

/// Atomically write `bytes` to `path` via a synced temp file in the same directory.
pub fn write_file_atomic(path: &Path, bytes: &[u8]) -> Result<()> {
    let parent = path
        .parent()
        .filter(|p| !p.as_os_str().is_empty())
        .unwrap_or_else(|| Path::new("."));

    ensure_private_dir(parent)?;

    let mut temp = NamedTempFile::new_in(parent).map_err(|err| {
        ProGitError::Path(format!(
            "failed to create temporary file in '{}': {err}",
            parent.display()
        ))
    })?;

    temp.write_all(bytes)?;
    temp.as_file().sync_all()?;

    temp.persist(path).map_err(|err| {
        ProGitError::Path(format!(
            "failed to persist file '{}': {}",
            path.display(),
            err.error
        ))
    })?;

    set_private_file_permissions(path)?;
    Ok(())
}

/// Inspect a directory's existence, writability, and permission posture.
pub fn inspect_dir_permissions(path: &Path) -> DirectoryPermissionStatus {
    if !path.exists() {
        return DirectoryPermissionStatus {
            path: path.to_path_buf(),
            exists: false,
            writable: false,
            mode_summary: "missing".to_string(),
            warning: None,
        };
    }

    if !path.is_dir() {
        return DirectoryPermissionStatus {
            path: path.to_path_buf(),
            exists: true,
            writable: false,
            mode_summary: "not a directory".to_string(),
            warning: Some("path exists but is not a directory".to_string()),
        };
    }

    let writable = NamedTempFile::new_in(path).is_ok();

    #[cfg(unix)]
    let (mode_summary, warning) = {
        use std::os::unix::fs::PermissionsExt;
        match std::fs::metadata(path) {
            Ok(meta) => {
                let mode = meta.permissions().mode() & 0o777;
                let warn = if mode & 0o077 != 0 {
                    Some(format!(
                        "directory is accessible by group/others (mode {:04o}; recommended 0700)",
                        mode
                    ))
                } else {
                    None
                };
                (format!("{mode:04o}"), warn)
            }
            Err(err) => ("unknown".to_string(), Some(err.to_string())),
        }
    };

    #[cfg(not(unix))]
    let (mode_summary, warning) = {
        let warn = if writable {
            None
        } else {
            Some("directory is not writable by the current user".to_string())
        };
        ("user-acl".to_string(), warn)
    };

    DirectoryPermissionStatus {
        path: path.to_path_buf(),
        exists: true,
        writable,
        mode_summary,
        warning,
    }
}

/// Execute an external program directly with an argument vector (no shell).
pub fn run_command<S: AsRef<OsStr>>(program: &str, args: &[S]) -> Result<CommandOutput> {
    run_command_impl(program, None, args)
}

/// Strip Windows extended-length verbatim path prefix (`\\?\`) so external tools
/// such as `git.exe` and Explorer accept the path cleanly. No-op on Unix.
pub fn clean_verbatim_path(path: &Path) -> PathBuf {
    let raw = path.to_string_lossy();
    if let Some(stripped) = raw.strip_prefix(r"\\?\") {
        PathBuf::from(stripped)
    } else {
        path.to_path_buf()
    }
}

/// Execute an external program inside `working_dir` with an argument vector (no shell).
pub fn run_command_in_dir<S: AsRef<OsStr>>(
    program: &str,
    working_dir: &Path,
    args: &[S],
) -> Result<CommandOutput> {
    run_command_impl(program, Some(working_dir), args)
}

fn run_command_impl<S: AsRef<OsStr>>(
    program: &str,
    working_dir: Option<&Path>,
    args: &[S],
) -> Result<CommandOutput> {
    if program.trim().is_empty() {
        return Err(ProGitError::Process(
            "executable path must not be empty".to_string(),
        ));
    }

    let mut cmd = Command::new(program);
    cmd.args(args)
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped());

    if let Some(dir) = working_dir {
        let clean = clean_verbatim_path(dir);
        if !clean.is_dir() {
            return Err(ProGitError::Path(format!(
                "directory '{}' does not exist locally (clone this project first)",
                clean.display()
            )));
        }
        cmd.current_dir(&clean);
    }

    let output = cmd
        .output()
        .map_err(|err| ProGitError::Process(format!("failed to execute '{program}': {err}")))?;

    Ok(CommandOutput {
        exit_code: output.status.code(),
        stdout: String::from_utf8_lossy(&output.stdout).into_owned(),
        stderr: String::from_utf8_lossy(&output.stderr).into_owned(),
    })
}

/// Discover an executable by checking an explicit path first, then `PATH`.
pub fn resolve_executable(candidate: &str) -> Option<PathBuf> {
    let trimmed = candidate.trim();
    if trimmed.is_empty() {
        return None;
    }

    let candidate_path = Path::new(trimmed);
    if candidate_path.is_absolute()
        || trimmed.contains(std::path::MAIN_SEPARATOR)
        || trimmed.contains('/')
        || trimmed.contains('\\')
    {
        return candidate_path
            .is_file()
            .then(|| candidate_path.to_path_buf());
    }

    let path_var = std::env::var_os("PATH")?;
    let extensions = executable_extensions();

    for dir in std::env::split_paths(&path_var) {
        let direct = dir.join(trimmed);
        if direct.is_file() {
            return Some(direct);
        }
        for ext in extensions {
            let with_ext = dir.join(format!("{trimmed}{ext}"));
            if with_ext.is_file() {
                return Some(with_ext);
            }
        }
    }

    None
}

#[cfg(windows)]
fn executable_extensions() -> &'static [&'static str] {
    &[".exe", ".cmd", ".bat", ".com"]
}

#[cfg(not(windows))]
fn executable_extensions() -> &'static [&'static str] {
    &[]
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn write_file_atomic_creates_and_overwrites() {
        let dir = match tempfile::tempdir() {
            Ok(dir) => dir,
            Err(err) => panic!("tempdir failed: {err}"),
        };
        let file = dir.path().join("nested").join("config.toml");
        assert!(write_file_atomic(&file, b"version = 1\n").is_ok());
        assert_eq!(
            std::fs::read_to_string(&file).ok().as_deref(),
            Some("version = 1\n")
        );

        assert!(write_file_atomic(&file, b"version = 2\n").is_ok());
        assert_eq!(
            std::fs::read_to_string(&file).ok().as_deref(),
            Some("version = 2\n")
        );
    }

    #[test]
    fn inspect_dir_reports_missing_and_existing() {
        let dir = match tempfile::tempdir() {
            Ok(dir) => dir,
            Err(err) => panic!("tempdir failed: {err}"),
        };
        let missing = dir.path().join("does-not-exist");
        let missing_status = inspect_dir_permissions(&missing);
        assert!(!missing_status.exists);
        assert!(!missing_status.writable);

        let existing_status = inspect_dir_permissions(dir.path());
        assert!(existing_status.exists);
        assert!(existing_status.writable);
    }

    #[test]
    fn resolve_executable_rejects_empty_and_missing_path() {
        assert!(resolve_executable("").is_none());
        assert!(resolve_executable("   ").is_none());
        assert!(resolve_executable("/definitely/missing/binary-xyz-123").is_none());
    }

    #[test]
    fn run_command_rejects_empty_program() {
        assert!(run_command("", &["--version"]).is_err());
    }

    #[test]
    fn clean_verbatim_path_strips_windows_prefix() {
        let p = Path::new(r"\\?\D:\OneDrive\Documents\progit");
        assert_eq!(
            clean_verbatim_path(p),
            PathBuf::from(r"D:\OneDrive\Documents\progit")
        );
        let normal = Path::new("relative/dir");
        assert_eq!(clean_verbatim_path(normal), PathBuf::from("relative/dir"));
    }

    #[test]
    fn run_command_in_dir_rejects_missing_directory_cleanly() {
        let missing = Path::new("this-directory-does-not-exist-progit-test");
        let err = run_command_in_dir("git", missing, &["status"]);
        assert!(err.is_err());
        let msg = err.err().map(|e| e.to_string()).unwrap_or_default();
        assert!(msg.contains("does not exist locally"));
    }
}
