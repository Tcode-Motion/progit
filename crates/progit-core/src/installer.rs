//! Safe cross-platform dependency installation planning and execution.
//!
//! Supports Windows (`winget`), macOS (`brew`), and Linux (`apt-get`, `dnf`,
//! `pacman`). Never reinstalls working tools and never executes an install
//! command without explicit caller confirmation.

use serde::Serialize;

use crate::error::{ProGitError, Result};
use crate::platform::{resolve_executable, run_command};

/// External developer tools managed by `pgh setup tools`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum ManagedTool {
    /// Official Git CLI (`git`).
    Git,
    /// Official GitHub CLI (`gh`).
    GitHubCli,
}

impl ManagedTool {
    /// Human-readable display name.
    pub fn display_name(self) -> &'static str {
        match self {
            Self::Git => "Git CLI",
            Self::GitHubCli => "GitHub CLI",
        }
    }

    /// Default executable name searched on `PATH`.
    pub fn binary_name(self) -> &'static str {
        match self {
            Self::Git => "git",
            Self::GitHubCli => "gh",
        }
    }
}

/// Detected OS package manager for safe tool installation.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum PackageManager {
    /// Windows Package Manager (`winget`).
    WinGet,
    /// Homebrew on macOS (or Linuxbrew).
    Homebrew,
    /// Debian / Ubuntu `apt-get`.
    Apt,
    /// Fedora / RHEL `dnf`.
    Dnf,
    /// Arch Linux `pacman`.
    Pacman,
}

impl PackageManager {
    /// Executable name for this package manager.
    pub fn binary_name(self) -> &'static str {
        match self {
            Self::WinGet => "winget",
            Self::Homebrew => "brew",
            Self::Apt => "apt-get",
            Self::Dnf => "dnf",
            Self::Pacman => "pacman",
        }
    }

    /// Human-readable name.
    pub fn display_name(self) -> &'static str {
        match self {
            Self::WinGet => "WinGet",
            Self::Homebrew => "Homebrew",
            Self::Apt => "apt-get",
            Self::Dnf => "dnf",
            Self::Pacman => "pacman",
        }
    }
}

/// A concrete, transparent installation plan for a single tool.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct InstallPlan {
    /// Tool to install.
    pub tool: ManagedTool,
    /// Package manager that would be invoked.
    pub package_manager: PackageManager,
    /// Command executable (e.g., `winget`, `brew`, `sudo`).
    pub program: String,
    /// Argument vector passed without a shell.
    pub args: Vec<String>,
    /// Whether this command requests elevated privileges (`sudo`).
    pub requires_elevation: bool,
    /// Official manual fallback URL if automatic installation is unavailable.
    pub manual_url: &'static str,
}

impl InstallPlan {
    /// Format the exact command for display before asking user permission.
    pub fn display_command(&self) -> String {
        let mut parts = Vec::with_capacity(self.args.len() + 1);
        parts.push(self.program.as_str());
        for arg in &self.args {
            parts.push(arg.as_str());
        }
        parts.join(" ")
    }
}

/// Official manual download/installation URL for a managed tool.
pub fn manual_install_url(tool: ManagedTool) -> &'static str {
    match tool {
        ManagedTool::Git => "https://git-scm.com/downloads",
        ManagedTool::GitHubCli => "https://cli.github.com/",
    }
}

/// Detect the preferred available package manager on the current OS.
pub fn detect_package_manager() -> Option<PackageManager> {
    if cfg!(target_os = "windows") {
        resolve_executable("winget").map(|_| PackageManager::WinGet)
    } else if cfg!(target_os = "macos") {
        resolve_executable("brew").map(|_| PackageManager::Homebrew)
    } else {
        for (bin, pm) in [
            ("apt-get", PackageManager::Apt),
            ("dnf", PackageManager::Dnf),
            ("pacman", PackageManager::Pacman),
            ("brew", PackageManager::Homebrew),
        ] {
            if resolve_executable(bin).is_some() {
                return Some(pm);
            }
        }
        None
    }
}

/// Build an installation plan for `tool` using the given `package_manager`.
pub fn build_install_plan(tool: ManagedTool, package_manager: PackageManager) -> InstallPlan {
    let (program, args, requires_elevation) = match (package_manager, tool) {
        (PackageManager::WinGet, ManagedTool::Git) => (
            "winget",
            vec![
                "install",
                "--id",
                "Git.Git",
                "-e",
                "--source",
                "winget",
                "--accept-source-agreements",
                "--accept-package-agreements",
            ],
            false,
        ),
        (PackageManager::WinGet, ManagedTool::GitHubCli) => (
            "winget",
            vec![
                "install",
                "--id",
                "GitHub.cli",
                "-e",
                "--source",
                "winget",
                "--accept-source-agreements",
                "--accept-package-agreements",
            ],
            false,
        ),
        (PackageManager::Homebrew, ManagedTool::Git) => ("brew", vec!["install", "git"], false),
        (PackageManager::Homebrew, ManagedTool::GitHubCli) => {
            ("brew", vec!["install", "gh"], false)
        }
        (PackageManager::Apt, ManagedTool::Git) => {
            ("sudo", vec!["apt-get", "install", "-y", "git"], true)
        }
        (PackageManager::Apt, ManagedTool::GitHubCli) => {
            ("sudo", vec!["apt-get", "install", "-y", "gh"], true)
        }
        (PackageManager::Dnf, ManagedTool::Git) => {
            ("sudo", vec!["dnf", "install", "-y", "git"], true)
        }
        (PackageManager::Dnf, ManagedTool::GitHubCli) => {
            ("sudo", vec!["dnf", "install", "-y", "gh"], true)
        }
        (PackageManager::Pacman, ManagedTool::Git) => {
            ("sudo", vec!["pacman", "-S", "--noconfirm", "git"], true)
        }
        (PackageManager::Pacman, ManagedTool::GitHubCli) => (
            "sudo",
            vec!["pacman", "-S", "--noconfirm", "github-cli"],
            true,
        ),
    };

    InstallPlan {
        tool,
        package_manager,
        program: program.to_string(),
        args: args.into_iter().map(str::to_string).collect(),
        requires_elevation,
        manual_url: manual_install_url(tool),
    }
}

/// Execute an approved `InstallPlan` and verify the command exited cleanly.
pub fn execute_install_plan(plan: &InstallPlan) -> Result<()> {
    let output = run_command(&plan.program, &plan.args)?;
    if !output.success() {
        return Err(ProGitError::Dependency(format!(
            "installation command `{}` failed (exit {:?}): {}",
            plan.display_command(),
            output.exit_code,
            output.combined_trimmed()
        )));
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn builds_expected_winget_plans() {
        let git_plan = build_install_plan(ManagedTool::Git, PackageManager::WinGet);
        assert_eq!(git_plan.program, "winget");
        assert!(git_plan.args.contains(&"Git.Git".to_string()));
        assert!(!git_plan.requires_elevation);

        let gh_plan = build_install_plan(ManagedTool::GitHubCli, PackageManager::WinGet);
        assert!(gh_plan.args.contains(&"GitHub.cli".to_string()));
    }

    #[test]
    fn marks_linux_package_managers_as_requiring_elevation() {
        let apt_plan = build_install_plan(ManagedTool::Git, PackageManager::Apt);
        assert!(apt_plan.requires_elevation);
        assert_eq!(apt_plan.program, "sudo");

        let brew_plan = build_install_plan(ManagedTool::GitHubCli, PackageManager::Homebrew);
        assert!(!brew_plan.requires_elevation);
        assert_eq!(brew_plan.display_command(), "brew install gh");
    }
}
