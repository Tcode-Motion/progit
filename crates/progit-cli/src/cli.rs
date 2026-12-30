//! Clap command-line interface definition for `pgh`.

use std::path::PathBuf;

use clap::{Args, Parser, Subcommand};

/// ProGit (`pgh`) — GitHub-powered Project Storage, Backup & Workspace Manager.
#[derive(Debug, Parser)]
#[command(
    name = "pgh",
    bin_name = "pgh",
    version,
    about = "ProGit (pgh) — GitHub-powered Project Storage, Backup & Workspace Manager",
    long_about = "ProGit (pgh) manages local development projects, Git/GitHub tooling, and (in later phases) encrypted Git-ignored backups inside .progit/.\n\nTool distinction:\n  git  Official Git CLI\n  gh   Official GitHub CLI\n  pgh  ProGit CLI"
)]
pub struct Cli {
    /// Emit structured JSON output where supported.
    #[arg(long, global = true)]
    pub json: bool,

    /// Suppress non-essential output.
    #[arg(short, long, global = true, conflicts_with = "verbose")]
    pub quiet: bool,

    /// Increase diagnostic verbosity (never logs secrets).
    #[arg(short, long, global = true, conflicts_with = "quiet")]
    pub verbose: bool,

    /// Override path to ProGit's TOML configuration file.
    #[arg(long, global = true, value_name = "PATH")]
    pub config: Option<PathBuf>,

    /// Command to execute.
    #[command(subcommand)]
    pub command: Commands,
}

/// Top-level `pgh` subcommands (Phase 1).
#[derive(Debug, Subcommand)]
pub enum Commands {
    /// Initialize ProGit configuration and local SQLite database.
    Init(InitArgs),

    /// Run real environment, configuration, database, Git, and GitHub CLI diagnostics.
    Doctor,

    /// Inspect ProGit configuration and resolved application paths.
    Config {
        /// Configuration subcommand.
        #[command(subcommand)]
        command: ConfigCommand,
    },

    /// Inspect the official Git CLI (`git`) used by ProGit.
    Git {
        /// Git subcommand.
        #[command(subcommand)]
        command: GitCommand,
    },

    /// Inspect official GitHub CLI (`gh`) status and authentication state.
    Github {
        /// GitHub subcommand.
        #[command(subcommand)]
        command: GithubCommand,
    },

    /// Check and safely install missing external tools (`git`, `gh`) with user consent.
    Setup {
        /// Setup subcommand.
        #[command(subcommand)]
        command: SetupCommand,
    },
}

/// Arguments for `pgh init`.
#[derive(Debug, Args)]
pub struct InitArgs {
    /// Reset an existing configuration file back to default values.
    #[arg(long)]
    pub force: bool,
}

/// Subcommands under `pgh config`.
#[derive(Debug, Subcommand)]
pub enum ConfigCommand {
    /// Display the active configuration (TOML by default, JSON with --json).
    Show,
    /// Print the resolved configuration file path (all app paths with --json).
    Path,
}

/// Subcommands under `pgh git`.
#[derive(Debug, Subcommand)]
pub enum GitCommand {
    /// Detect the official `git` CLI executable, version, minimum check, and LFS status.
    Version,
}

/// Subcommands under `pgh github`.
#[derive(Debug, Subcommand)]
pub enum GithubCommand {
    /// Check official GitHub CLI (`gh`) installation, version, and login state.
    Status,
}

/// Subcommands under `pgh setup`.
#[derive(Debug, Subcommand)]
pub enum SetupCommand {
    /// Detect missing `git` / `gh` tools and offer safe platform-native installation.
    Tools(SetupToolsArgs),
}

/// Arguments for `pgh setup tools`.
#[derive(Debug, Args)]
pub struct SetupToolsArgs {
    /// Only inspect and display the installation plan without installing anything.
    #[arg(long)]
    pub check: bool,

    /// Approve installing missing tools non-interactively (never reinstalls working tools).
    #[arg(long)]
    pub yes: bool,
}
