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

    /// Command to execute (defaults to interactive launcher when run in a terminal).
    #[command(subcommand)]
    pub command: Option<Commands>,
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

    /// Synchronize a registered Git project with its remote (source only — Push != Backed Up).
    Sync(SyncArgs),

    /// Discover and classify Git-ignored files (read-only preview).
    Ignored {
        /// Ignored-file subcommand.
        #[command(subcommand)]
        command: IgnoredCommand,
    },

    /// Manage a project's encrypted `.progit/` vault.
    Vault {
        /// Vault subcommand.
        #[command(subcommand)]
        command: VaultCommand,
    },

    /// Encrypt important Git-ignored files into `.progit/`.
    Backup(BackupArgs),

    /// Restore encrypted Git-ignored files from `.progit/` into their original paths.
    Restore(RestoreArgs),

    /// Register and inspect local Git projects in ProGit's registry.
    Project {
        /// Project subcommand.
        #[command(subcommand)]
        command: ProjectCommand,
    },

    /// Check and safely install missing external tools (`git`, `gh`) with user consent.
    Setup {
        /// Setup subcommand.
        #[command(subcommand)]
        command: SetupCommand,
    },

    /// Print a concise, example-driven user guide right in the terminal.
    Guide(GuideArgs),

    /// Check for and install the latest ProGit (`pgh`) release from GitHub.
    Update(UpdateArgs),

    /// Open the simple interactive numbered workspace menu (same as running `pgh` with no args).
    Launcher,

    /// Launch the ProGit Desktop GUI window.
    Gui,

    /// Manage watched workspace folders and discover unregistered projects.
    Workspace {
        /// Workspace subcommand.
        #[command(subcommand)]
        command: WorkspaceCommand,
    },

    /// Import projects (read-only) from a `projects_registry.json` file.
    ImportRegistry(ImportRegistryArgs),

    /// Clone a cloud project and auto-restore its encrypted `.progit/` ignored files.
    BringLocal(BringLocalArgs),

    /// Backup, verify, gate-check, and safely remove a local project (keeping its cloud entry).
    Offload(OffloadArgs),

    /// Zero-account 64-character Workspace Key & encrypted cross-device sync (`progit-workspace`).
    Key {
        /// Key subcommand.
        #[command(subcommand)]
        command: KeyCommand,
    },
}

/// Subcommands under `pgh key`.
#[derive(Debug, Subcommand)]
pub enum KeyCommand {
    /// Generate a fresh 64-character copy-safe Workspace Key (384-bit CSPRNG).
    Generate(KeyGenerateArgs),
    /// Encrypt & upload your workspace snapshot (`workspace.pgw`) to private `progit-workspace`.
    Sync,
    /// Paste your 64-char key on any PC (same `gh` account) to restore your full workspace.
    Login,
}

/// Arguments for `pgh key generate`.
#[derive(Debug, Args)]
pub struct KeyGenerateArgs {
    /// Immediately encrypt & push your workspace to private `progit-workspace` after generating.
    #[arg(long)]
    pub sync: bool,
}

/// Subcommands under `pgh workspace`.
#[derive(Debug, Subcommand)]
pub enum WorkspaceCommand {
    /// Add a watched workspace root folder (e.g. your Documents directory).
    AddRoot(WorkspaceRootArgs),
    /// Scan watched workspace roots for unregistered folders.
    Scan(WorkspaceScanArgs),
}

/// Arguments for `pgh workspace add-root`.
#[derive(Debug, Args)]
pub struct WorkspaceRootArgs {
    /// Path to an existing directory containing project folders.
    pub path: PathBuf,
}

/// Arguments for `pgh workspace scan`.
#[derive(Debug, Args)]
pub struct WorkspaceScanArgs {
    /// Optional explicit root folder to scan.
    #[arg(long)]
    pub root: Option<PathBuf>,
}

/// Arguments for `pgh import-registry`.
#[derive(Debug, Args)]
pub struct ImportRegistryArgs {
    /// Path to `projects_registry.json`.
    pub file: PathBuf,
    /// Optional workspace root folder (defaults to parent directory of the JSON file).
    #[arg(long)]
    pub root: Option<PathBuf>,
}

/// Arguments for `pgh bring-local`.
#[derive(Debug, Args)]
pub struct BringLocalArgs {
    /// Registered project UUID or name.
    pub project: String,
    /// Optional destination path override.
    #[arg(long)]
    pub dest: Option<PathBuf>,
}

/// Arguments for `pgh offload`.
#[derive(Debug, Args)]
pub struct OffloadArgs {
    /// Registered project UUID or name.
    pub project: String,
    /// Skip interactive confirmation AFTER all deletion-gate checks pass.
    #[arg(long)]
    pub yes: bool,
}

/// Arguments for `pgh update`.
#[derive(Debug, Args)]
pub struct UpdateArgs {
    /// Only check for updates without downloading or installing anything.
    #[arg(long)]
    pub check: bool,
}

/// Arguments for `pgh guide`.
#[derive(Debug, Args)]
pub struct GuideArgs {
    /// Optional topic: all, quickstart, projects, git, github, vault, backup, restore.
    #[arg(default_value = "all")]
    pub topic: String,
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
    /// Launch the official interactive `gh auth login` workflow.
    Login,
    /// Launch the official interactive `gh auth logout` workflow.
    Logout,
}

/// Arguments for `pgh sync`.
#[derive(Debug, Args)]
pub struct SyncArgs {
    /// Registered project UUID, name, or path (defaults to current working directory).
    pub project: Option<String>,
    /// Remote name to sync against.
    #[arg(long, default_value = "origin")]
    pub remote: String,
    /// Push local commits to the remote (never force-pushes).
    #[arg(long)]
    pub push: bool,
    /// Pull remote commits using `--ff-only`.
    #[arg(long)]
    pub pull: bool,
    /// Only fetch remote state and compare HEAD without pushing or pulling.
    #[arg(long)]
    pub fetch_only: bool,
}

/// Subcommands under `pgh project`.
#[derive(Debug, Subcommand)]
pub enum ProjectCommand {
    /// Register an existing local Git project folder in ProGit's registry.
    Add(ProjectAddArgs),
    /// List registered projects.
    List,
    /// Show detailed metadata and live Git status for a registered project.
    Info(ProjectTargetArgs),
    /// Unregister a project from ProGit's SQLite registry (never deletes local files).
    Remove(ProjectRemoveArgs),
}

/// Arguments for `pgh project add`.
#[derive(Debug, Args)]
pub struct ProjectAddArgs {
    /// Path to the local Git project folder (defaults to current working directory).
    pub path: Option<PathBuf>,
    /// Custom unique name for the project (defaults to directory name).
    #[arg(long)]
    pub name: Option<String>,
}

/// Arguments selecting a registered project by ID, name, or path.
#[derive(Debug, Args)]
pub struct ProjectTargetArgs {
    /// Registered project UUID, name, or local path.
    pub project: String,
}

/// Arguments for `pgh project remove`.
#[derive(Debug, Args)]
pub struct ProjectRemoveArgs {
    /// Registered project UUID, name, or local path.
    pub project: String,
    /// Confirm unregistering without an interactive prompt.
    #[arg(long)]
    pub yes: bool,
}

/// Subcommands under `pgh ignored`.
#[derive(Debug, Subcommand)]
pub enum IgnoredCommand {
    /// Scan and classify Git-ignored paths without modifying any files.
    Scan(OptionalProjectArgs),
}

/// Subcommands under `pgh vault`.
#[derive(Debug, Subcommand)]
pub enum VaultCommand {
    /// Initialize a new encrypted `.progit/` vault with passphrase + 24-word recovery phrase.
    Init(OptionalProjectArgs),
    /// Show non-sensitive `.progit/` vault status.
    Status(OptionalProjectArgs),
    /// Verify manifest authenticity, AEAD tags, and SHA-256 digests.
    Verify(VaultVerifyArgs),
    /// Rotate the vault passphrase slot while preserving the recovery slot and Vault Root Key.
    RotatePassphrase(OptionalProjectArgs),
}

/// Optional project selector (defaults to current working directory).
#[derive(Debug, Args)]
pub struct OptionalProjectArgs {
    /// Registered project UUID, name, or path.
    pub project: Option<String>,
}

/// Arguments for `pgh vault verify`.
#[derive(Debug, Args)]
pub struct VaultVerifyArgs {
    /// Registered project UUID, name, or path.
    pub project: Option<String>,
    /// Specific backup snapshot UUID (defaults to latest manifest).
    #[arg(long)]
    pub backup_id: Option<String>,
    /// Unlock using the 24-word recovery phrase instead of passphrase.
    #[arg(long)]
    pub recovery: bool,
}

/// Arguments for `pgh backup`.
#[derive(Debug, Args)]
pub struct BackupArgs {
    /// Registered project UUID, name, or path.
    pub project: Option<String>,
}

/// Arguments for `pgh restore`.
#[derive(Debug, Args)]
pub struct RestoreArgs {
    /// Registered project UUID, name, or path containing `.progit/`.
    pub project: String,
    /// Specific backup snapshot UUID (defaults to latest manifest).
    #[arg(long)]
    pub backup_id: Option<String>,
    /// Optional destination directory (defaults to the project root).
    #[arg(long)]
    pub dest: Option<PathBuf>,
    /// Unlock using the 24-word recovery phrase instead of passphrase.
    #[arg(long)]
    pub recovery: bool,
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
