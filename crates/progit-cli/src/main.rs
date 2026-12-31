//! `pgh` — Official command-line interface for ProGit.
//!
//! Tool distinction:
//! - `git` = Official Git CLI
//! - `gh`  = Official GitHub CLI
//! - `pgh` = ProGit CLI

mod cli;
mod doctor;
mod launcher;
mod logging;
mod projects;
mod vault_cmds;
mod workspace_key_cmds;

use std::io::{self, IsTerminal, Write};
use std::process::ExitCode as ProcessExitCode;

use anyhow::Result;
use clap::Parser;
use serde::Serialize;

use progit_config::{
    init_default, load, load_or_default, render_json_redacted, render_toml_redacted, Config,
    InitOutcome,
};
use progit_core::installer::{
    build_install_plan, detect_package_manager, execute_install_plan, manual_install_url,
    InstallPlan, ManagedTool,
};
use progit_core::platform::ensure_private_dir;
use progit_core::redact::redact_secrets;
use progit_core::{AppPaths, ExitCode};
use progit_git::GitCli;
use progit_github::{
    check_latest_release, download_asset_bytes, load_cached_update_check, platform_pgh_asset_name,
    save_cached_update_check, AuthState, GhCli,
};
use progit_security::sha256_hex;
use progit_storage::Database;

use crate::cli::{
    Cli, Commands, ConfigCommand, GitCommand, GithubCommand, IgnoredCommand, KeyCommand,
    ProjectCommand, SetupCommand, VaultCommand, WorkspaceCommand,
};
use crate::doctor::{render_doctor_text, run_doctor};
use crate::launcher::{
    cmd_bring_local, cmd_import_registry, cmd_offload, cmd_workspace_add_root, cmd_workspace_scan,
    run_interactive_launcher,
};
use crate::projects::{cmd_project_add, cmd_project_info, cmd_project_list, cmd_project_remove};
use crate::vault_cmds::{
    cmd_backup, cmd_ignored_scan, cmd_restore, cmd_vault_init, cmd_vault_rotate_passphrase,
    cmd_vault_status, cmd_vault_verify,
};

fn main() -> ProcessExitCode {
    let cli = Cli::parse();

    let paths = match resolve_paths(&cli) {
        Ok(paths) => paths,
        Err(err) => {
            eprintln!("error: {}", redact_secrets(&err.to_string()));
            return ProcessExitCode::from(ExitCode::GeneralError.as_i32() as u8);
        }
    };

    let default_log_level = load_or_default(&paths.config_file)
        .map(|cfg| cfg.general.log_level)
        .unwrap_or_else(|_| "info".to_string());
    logging::init_logging(cli.verbose, cli.quiet, &default_log_level);

    // Show a subtle one-line notice to stderr if a newer release is known (never on --json/--quiet/update).
    if !cli.json && !cli.quiet && !matches!(cli.command, Some(Commands::Update(_))) {
        maybe_print_update_notice(&paths);
    }

    match dispatch(&cli, &paths) {
        Ok(code) => ProcessExitCode::from(code.as_i32() as u8),
        Err(err) => {
            eprintln!("error: {}", redact_secrets(&err.to_string()));
            ProcessExitCode::from(ExitCode::GeneralError.as_i32() as u8)
        }
    }
}

fn resolve_paths(cli: &Cli) -> Result<AppPaths> {
    let mut paths = AppPaths::resolve()?;
    if let Some(ref cfg_path) = cli.config {
        paths = paths.with_config_file(cfg_path.clone());
    }
    Ok(paths)
}

fn dispatch(cli: &Cli, paths: &AppPaths) -> Result<ExitCode> {
    let Some(ref command) = cli.command else {
        if io::stdin().is_terminal() && !cli.json {
            return run_interactive_launcher(paths);
        }
        use clap::CommandFactory;
        Cli::command().print_help()?;
        println!();
        return Ok(ExitCode::Success);
    };

    match command {
        Commands::Init(args) => cmd_init(paths, args.force, cli.json, cli.quiet),
        Commands::Doctor => cmd_doctor(paths, cli.json),
        Commands::Config { command } => match command {
            ConfigCommand::Show => cmd_config_show(paths, cli.json),
            ConfigCommand::Path => cmd_config_path(paths, cli.json),
        },
        Commands::Git { command } => match command {
            GitCommand::Version => cmd_git_version(paths, cli.json),
        },
        Commands::Github { command } => match command {
            GithubCommand::Status => cmd_github_status(paths, cli.json),
            GithubCommand::Login => cmd_github_login(paths),
            GithubCommand::Logout => cmd_github_logout(paths),
        },
        Commands::Sync(args) => cmd_sync(paths, args, cli.json),
        Commands::Ignored { command } => match command {
            IgnoredCommand::Scan(args) => {
                cmd_ignored_scan(paths, args.project.as_deref(), cli.json)
            }
        },
        Commands::Vault { command } => match command {
            VaultCommand::Init(args) => cmd_vault_init(paths, args.project.as_deref(), cli.json),
            VaultCommand::Status(args) => {
                cmd_vault_status(paths, args.project.as_deref(), cli.json)
            }
            VaultCommand::Verify(args) => cmd_vault_verify(
                paths,
                args.project.as_deref(),
                args.backup_id.as_deref(),
                args.recovery,
                cli.json,
            ),
            VaultCommand::RotatePassphrase(args) => {
                cmd_vault_rotate_passphrase(paths, args.project.as_deref(), cli.json)
            }
        },
        Commands::Backup(args) => cmd_backup(paths, args.project.as_deref(), cli.json),
        Commands::Restore(args) => cmd_restore(
            paths,
            &args.project,
            args.backup_id.as_deref(),
            args.dest.clone(),
            args.recovery,
            cli.json,
        ),
        Commands::Project { command } => match command {
            ProjectCommand::Add(args) => {
                cmd_project_add(paths, args.path.clone(), args.name.clone(), cli.json)
            }
            ProjectCommand::List => cmd_project_list(paths, cli.json),
            ProjectCommand::Info(args) => cmd_project_info(paths, &args.project, cli.json),
            ProjectCommand::Remove(args) => {
                cmd_project_remove(paths, &args.project, args.yes, cli.json)
            }
        },
        Commands::Setup { command } => match command {
            SetupCommand::Tools(args) => cmd_setup_tools(paths, args.check, args.yes, cli.json),
        },
        Commands::Guide(args) => cmd_guide(&args.topic),
        Commands::Update(args) => cmd_update(paths, args.check, cli.json),
        Commands::Launcher => run_interactive_launcher(paths),
        Commands::Gui => cmd_gui(),
        Commands::Workspace { command } => match command {
            WorkspaceCommand::AddRoot(args) => cmd_workspace_add_root(paths, &args.path, cli.json),
            WorkspaceCommand::Scan(args) => {
                cmd_workspace_scan(paths, args.root.as_deref(), cli.json)
            }
        },
        Commands::ImportRegistry(args) => {
            cmd_import_registry(paths, &args.file, args.root.as_deref(), cli.json)
        }
        Commands::BringLocal(args) => {
            cmd_bring_local(paths, &args.project, args.dest.as_deref(), cli.json)
        }
        Commands::Offload(args) => cmd_offload(paths, &args.project, args.yes, cli.json),
        Commands::Key { command } => match command {
            KeyCommand::Generate(args) => {
                workspace_key_cmds::cmd_key_generate(paths, args.sync, cli.json)
            }
            KeyCommand::Sync => workspace_key_cmds::cmd_key_sync(paths, cli.json),
            KeyCommand::Login => workspace_key_cmds::cmd_key_login(paths, cli.json),
        },
    }
}

fn maybe_print_update_notice(paths: &AppPaths) {
    let current = env!("CARGO_PKG_VERSION");
    let result = load_cached_update_check(&paths.cache_dir, current).or_else(|| {
        let fetched = check_latest_release(current).ok()?;
        save_cached_update_check(&paths.cache_dir, &fetched);
        Some(fetched)
    });
    if let Some(info) = result {
        if info.update_available {
            eprintln!(
                "Update available: pgh v{} -> v{}. Run `pgh update` to upgrade.",
                info.current_version, info.latest_version
            );
        }
    }
}

fn cmd_gui() -> Result<ExitCode> {
    let exe_name = if cfg!(windows) {
        "progit-desktop.exe"
    } else {
        "progit-desktop"
    };

    let mut candidates: Vec<std::path::PathBuf> = Vec::new();
    // 1. Same directory as current `pgh` executable.
    if let Ok(cur) = std::env::current_exe() {
        if let Some(dir) = cur.parent() {
            candidates.push(dir.join(exe_name));
        }
    }
    // 2. PATH lookup.
    if let Some(found) = progit_core::platform::resolve_executable(exe_name) {
        candidates.push(found);
    }
    // 3. Standard OS install locations.
    #[cfg(target_os = "windows")]
    {
        if let Some(local) = std::env::var_os("LOCALAPPDATA") {
            let p = std::path::PathBuf::from(local);
            candidates.push(p.join("ProGit").join("progit-desktop.exe"));
            candidates.push(p.join("Programs").join("ProGit").join("progit-desktop.exe"));
        }
        if let Some(pf) = std::env::var_os("ProgramFiles") {
            candidates.push(
                std::path::PathBuf::from(pf)
                    .join("ProGit")
                    .join("progit-desktop.exe"),
            );
        }
    }
    #[cfg(target_os = "macos")]
    {
        candidates.push(std::path::PathBuf::from(
            "/Applications/ProGit.app/Contents/MacOS/progit-desktop",
        ));
    }
    // 4. Local source-tree builds (release then debug).
    if let Ok(cwd) = std::env::current_dir() {
        candidates.push(
            cwd.join("apps")
                .join("desktop")
                .join("src-tauri")
                .join("target")
                .join("release")
                .join(exe_name),
        );
        candidates.push(
            cwd.join("apps")
                .join("desktop")
                .join("src-tauri")
                .join("target")
                .join("debug")
                .join(exe_name),
        );
    }

    if let Some(app_bin) = candidates.into_iter().find(|p| p.is_file()) {
        std::process::Command::new(&app_bin).spawn()?;
        println!("Launched ProGit Desktop ({}).", app_bin.display());
        return Ok(ExitCode::Success);
    }

    // Fallback when running from the source checkout without a prebuilt binary.
    if std::path::Path::new("dev-preview.ps1").is_file() && cfg!(windows) {
        println!("No prebuilt progit-desktop binary found yet — starting dev preview...");
        std::process::Command::new("powershell")
            .args([
                "-NoProfile",
                "-ExecutionPolicy",
                "Bypass",
                "-File",
                "dev-preview.ps1",
                "-Mode",
                "tauri",
            ])
            .spawn()?;
        return Ok(ExitCode::Success);
    }

    anyhow::bail!(
        "ProGit Desktop GUI binary ('{exe_name}') was not found. Install it from https://github.com/Tcode-Motion/progit/releases or run `.\\dev-preview.ps1 -Mode tauri` inside the repo."
    );
}

fn cmd_update(paths: &AppPaths, check_only: bool, json: bool) -> Result<ExitCode> {
    let current = env!("CARGO_PKG_VERSION");
    let info = check_latest_release(current)?;
    save_cached_update_check(&paths.cache_dir, &info);

    if json {
        println!("{}", serde_json::to_string_pretty(&info)?);
        return Ok(ExitCode::Success);
    }

    if !info.update_available {
        println!(
            "pgh v{} is already up to date (latest: v{}).",
            info.current_version, info.latest_version
        );
        return Ok(ExitCode::Success);
    }

    println!(
        "New update available: pgh v{} -> v{}\nRelease: {}",
        info.current_version, info.latest_version, info.release_url
    );

    if check_only {
        println!("Run `pgh update` to install the update.");
        return Ok(ExitCode::Success);
    }

    let asset_name = platform_pgh_asset_name();
    let bin_asset = asset_name.and_then(|name| info.assets.iter().find(|a| a.name == name));

    let Some(bin_asset) = bin_asset else {
        println!("No prebuilt asset for this platform; updating from source via Cargo...");
        let status = std::process::Command::new("cargo")
            .args([
                "install",
                "--git",
                "https://github.com/Tcode-Motion/progit.git",
                "progit-cli",
                "--force",
            ])
            .status()?;
        if !status.success() {
            anyhow::bail!("cargo install update failed");
        }
        println!("Updated pgh successfully via Cargo.");
        return Ok(ExitCode::Success);
    };

    println!("Downloading {}...", bin_asset.name);
    let bytes = download_asset_bytes(&bin_asset.browser_download_url, current)?;

    let sum_name = format!("{}.sha256", bin_asset.name);
    if let Some(sum_asset) = info.assets.iter().find(|a| a.name == sum_name) {
        let sum_bytes = download_asset_bytes(&sum_asset.browser_download_url, current)?;
        let expected = String::from_utf8_lossy(&sum_bytes)
            .split_whitespace()
            .next()
            .unwrap_or_default()
            .to_ascii_lowercase();
        let actual = sha256_hex(&bytes);
        if actual != expected {
            anyhow::bail!("SHA-256 verification FAILED (expected {expected}, got {actual})");
        }
        println!("[OK] SHA-256 verified ({actual})");
    }

    let exe_path = std::env::current_exe()?;
    let old_path = exe_path.with_extension("old");
    if old_path.exists() {
        let _ = std::fs::remove_file(&old_path);
    }
    let new_tmp = exe_path.with_extension("new");
    std::fs::write(&new_tmp, &bytes)?;

    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        let mut perms = std::fs::metadata(&new_tmp)?.permissions();
        perms.set_mode(0o755);
        std::fs::set_permissions(&new_tmp, perms)?;
        std::fs::rename(&new_tmp, &exe_path)?;
    }

    #[cfg(not(unix))]
    {
        // Windows cannot overwrite a running executable directly; rename it first.
        std::fs::rename(&exe_path, &old_path)?;
        if let Err(err) = std::fs::rename(&new_tmp, &exe_path) {
            let _ = std::fs::rename(&old_path, &exe_path);
            return Err(err.into());
        }
    }

    println!(
        "Updated pgh to v{} at {}",
        info.latest_version,
        exe_path.display()
    );
    Ok(ExitCode::Success)
}

fn cmd_guide(topic: &str) -> Result<ExitCode> {
    let t = topic.trim().to_ascii_lowercase();
    let show_all = t == "all";
    if show_all || t == "quickstart" {
        println!(
            "=== ProGit (pgh) — Quick Start ===\n\
             Tool names: git = Git CLI | gh = GitHub CLI | pgh = ProGit CLI\n\n\
               pgh init                         # Create config.toml & SQLite DB\n\
               pgh doctor                       # Verify OS, Git, Git LFS, gh auth, DB\n\
               pgh setup tools --check          # Preview safe tool install plan\n"
        );
    }
    if show_all || t == "projects" {
        println!(
            "=== Projects ===\n\
               pgh project add . --name my-app  # Register current Git repo\n\
               pgh project list                 # List registered projects\n\
               pgh project info my-app          # Show branch, dirty state & ignored count\n\
               pgh project remove my-app --yes  # Unregister (keeps local files)\n"
        );
    }
    if show_all || t == "git" || t == "github" {
        println!(
            "=== Git & GitHub ===\n\
               pgh git version                  # Verify git version & Git LFS\n\
               pgh github status                # Check gh login state (never prints tokens)\n\
               pgh github login                 # Run official interactive gh login\n\
               pgh sync my-app --fetch-only     # Fetch & compare local vs remote HEAD\n\
               pgh sync my-app --pull           # Safe fast-forward-only pull\n\
               pgh sync my-app --push           # Push (no force) & verify remote HEAD\n"
        );
    }
    if show_all || t == "vault" || t == "backup" {
        println!(
            "=== Encrypted Vault & Backups (.progit/) ===\n\
               pgh ignored scan my-app          # Preview Important vs Regenerable ignored files\n\
               pgh vault init my-app            # Create vault + 24-word BIP-39 recovery phrase\n\
               pgh backup my-app                # Encrypt important ignored files (16 MiB chunks)\n\
               pgh vault status my-app          # Show vault metadata & object counts\n\
               pgh vault verify my-app          # Verify AEAD tags & SHA-256 integrity\n\
               pgh vault rotate-passphrase      # Re-wrap Vault Root Key with new passphrase\n"
        );
    }
    if show_all || t == "restore" {
        println!(
            "=== Restoration & Recovery ===\n\
               pgh restore my-app                           # Restore using passphrase\n\
               pgh restore my-app --recovery                # Restore using 24-word phrase\n\
               pgh restore my-app --dest ./recovered        # Restore into alternate folder\n\n\
             Safety: Push != Backed Up. Never delete a project before verifying .progit/.\n"
        );
    }
    Ok(ExitCode::Success)
}

#[derive(Serialize)]
struct InitReport<'a> {
    config_status: &'static str,
    config_file: &'a std::path::Path,
    database_file: &'a std::path::Path,
    cache_dir: &'a std::path::Path,
    schema_version: u32,
}

fn cmd_init(paths: &AppPaths, force: bool, json: bool, quiet: bool) -> Result<ExitCode> {
    let outcome = init_default(&paths.config_file, force)?;
    let config = load(&paths.config_file)?.config;

    let db_path = config
        .storage
        .database_path
        .clone()
        .unwrap_or_else(|| paths.database_file.clone());
    let cache_dir = config
        .storage
        .cache_dir
        .clone()
        .unwrap_or_else(|| paths.cache_dir.clone());

    ensure_private_dir(&cache_dir)?;

    let db = Database::open(&db_path)?;
    db.set_metadata("app_version", env!("CARGO_PKG_VERSION"))?;
    let schema_version = db.schema_version()?;

    let config_status = match outcome {
        InitOutcome::Created => "created",
        InitOutcome::AlreadyExists => "already_exists",
        InitOutcome::Overwritten => "overwritten",
    };

    if json {
        let report = InitReport {
            config_status,
            config_file: &paths.config_file,
            database_file: &db_path,
            cache_dir: &cache_dir,
            schema_version,
        };
        println!("{}", serde_json::to_string_pretty(&report)?);
    } else if !quiet {
        let verb = match outcome {
            InitOutcome::Created => "Created",
            InitOutcome::AlreadyExists => "Kept existing",
            InitOutcome::Overwritten => "Reset",
        };
        println!("{verb} configuration: {}", paths.config_file.display());
        println!(
            "Initialized database (schema v{}): {}",
            schema_version,
            db_path.display()
        );
        println!("Ready cache directory: {}", cache_dir.display());
    }

    Ok(ExitCode::Success)
}

fn cmd_doctor(paths: &AppPaths, json: bool) -> Result<ExitCode> {
    let report = run_doctor(paths);
    if json {
        println!("{}", serde_json::to_string_pretty(&report)?);
    } else {
        print!("{}", render_doctor_text(&report));
    }

    if report.has_errors() {
        Ok(ExitCode::GeneralError)
    } else {
        Ok(ExitCode::Success)
    }
}

fn cmd_config_show(paths: &AppPaths, json: bool) -> Result<ExitCode> {
    let loaded = load(&paths.config_file)?;
    if json {
        println!("{}", render_json_redacted(&loaded.config)?);
    } else {
        print!("{}", render_toml_redacted(&loaded.config)?);
    }
    Ok(ExitCode::Success)
}

fn cmd_config_path(paths: &AppPaths, json: bool) -> Result<ExitCode> {
    if json {
        println!("{}", serde_json::to_string_pretty(paths)?);
    } else {
        println!("{}", paths.config_file.display());
    }
    Ok(ExitCode::Success)
}

fn cmd_git_version(paths: &AppPaths, json: bool) -> Result<ExitCode> {
    let config = load_or_default(&paths.config_file).unwrap_or_else(|_| Config::default());
    let git = GitCli::new(config.git.binary_path);
    match git.inspect(&config.git.min_version) {
        Ok(info) => {
            if json {
                println!("{}", serde_json::to_string_pretty(&info)?);
            } else {
                println!("{}", info.raw_version);
                println!("Path: {}", info.resolved_path.display());
                println!(
                    "Minimum required: {} ({})",
                    info.min_version,
                    if info.meets_minimum { "ok" } else { "OUTDATED" }
                );
                if let Some(lfs) = info.lfs_version {
                    println!("Git LFS: {lfs}");
                } else {
                    println!("Git LFS: not detected");
                }
            }
            if info.meets_minimum {
                Ok(ExitCode::Success)
            } else {
                Ok(ExitCode::GeneralError)
            }
        }
        Err(err) => Err(err.into()),
    }
}

fn cmd_github_status(paths: &AppPaths, json: bool) -> Result<ExitCode> {
    let config = load_or_default(&paths.config_file).unwrap_or_else(|_| Config::default());
    let gh = GhCli::new(config.github.gh_binary_path);
    let status = gh.status();

    if json {
        println!("{}", serde_json::to_string_pretty(&status)?);
    } else {
        println!(
            "GitHub CLI (gh): {}",
            status.version.as_deref().unwrap_or("not found")
        );
        if let Some(ref path) = status.resolved_path {
            println!("Path: {}", path.display());
        }
        println!("Auth state: {:?}", status.auth_state);
        if let Some(ref detail) = status.detail {
            println!("Detail: {}", redact_secrets(detail));
        }
        if status.auth_state == AuthState::Unauthenticated {
            println!("Login command: {}", gh.official_login_command());
        }
    }

    match status.auth_state {
        AuthState::Authenticated => Ok(ExitCode::Success),
        AuthState::Unauthenticated => Ok(ExitCode::AuthError),
        AuthState::Unavailable | AuthState::Error => Ok(ExitCode::GeneralError),
    }
}

fn cmd_github_login(paths: &AppPaths) -> Result<ExitCode> {
    let config = load_or_default(&paths.config_file).unwrap_or_else(|_| Config::default());
    let gh = GhCli::new(config.github.gh_binary_path);
    gh.interactive_login()?;
    Ok(ExitCode::Success)
}

fn cmd_github_logout(paths: &AppPaths) -> Result<ExitCode> {
    let config = load_or_default(&paths.config_file).unwrap_or_else(|_| Config::default());
    let gh = GhCli::new(config.github.gh_binary_path);
    gh.interactive_logout()?;
    Ok(ExitCode::Success)
}

#[derive(Serialize)]
struct SyncReport {
    path: String,
    remote: String,
    branch: Option<String>,
    local_head: Option<String>,
    remote_head: Option<String>,
    in_sync: bool,
    is_dirty: bool,
    action: String,
    note: &'static str,
}

fn cmd_sync(paths: &AppPaths, args: &crate::cli::SyncArgs, json: bool) -> Result<ExitCode> {
    let config = load_or_default(&paths.config_file).unwrap_or_else(|_| Config::default());
    let target_path = if let Some(ref ident) = args.project {
        let db_path = config
            .storage
            .database_path
            .clone()
            .unwrap_or_else(|| paths.database_file.clone());
        let db = Database::open(&db_path)?;
        if let Some(proj) = db.find_project(ident)? {
            std::path::PathBuf::from(proj.local_path)
        } else {
            std::path::PathBuf::from(ident)
        }
    } else {
        std::env::current_dir()?
    };

    let git = GitCli::new(config.git.binary_path);
    let status = git.inspect_repo(&target_path)?;
    let branch = status
        .branch
        .clone()
        .ok_or_else(|| anyhow::anyhow!("cannot sync detached HEAD or unborn branch"))?;

    let mut action = "checked".to_string();
    if args.fetch_only {
        git.fetch(&status.root_path, &args.remote)?;
        action = "fetched".to_string();
    } else {
        if args.pull {
            if status.is_dirty {
                anyhow::bail!("working tree is dirty; commit or stash changes before pulling");
            }
            git.pull_ff_only(&status.root_path, &args.remote, &branch)?;
            action = "pulled".to_string();
        }
        if args.push {
            git.push(&status.root_path, &args.remote, &branch)?;
            action = if action == "pulled" {
                "pulled_and_pushed".to_string()
            } else {
                "pushed".to_string()
            };
        }
        if !args.pull && !args.push {
            git.fetch(&status.root_path, &args.remote)?;
            action = "fetched".to_string();
        }
    }

    let updated = git.inspect_repo(&status.root_path)?;
    let remote_head = git.remote_head_oid(&status.root_path, &args.remote, &branch)?;
    let in_sync = updated.head_oid.is_some() && updated.head_oid == remote_head;

    let report = SyncReport {
        path: updated.root_path.display().to_string(),
        remote: args.remote.clone(),
        branch: updated.branch.clone(),
        local_head: updated.head_oid.clone(),
        remote_head,
        in_sync,
        is_dirty: updated.is_dirty,
        action,
        note: "Push != Backed Up: run encrypted vault backup for important Git-ignored files.",
    };

    if json {
        println!("{}", serde_json::to_string_pretty(&report)?);
    } else {
        println!("Sync ({}) for {}", report.action, report.path);
        println!(
            "  Branch:      {}",
            report.branch.as_deref().unwrap_or("(detached)")
        );
        println!(
            "  Local HEAD:  {}",
            report.local_head.as_deref().unwrap_or("(none)")
        );
        println!(
            "  Remote HEAD: {}",
            report.remote_head.as_deref().unwrap_or("(none)")
        );
        println!(
            "  State:       {} / {}",
            if report.in_sync {
                "in-sync"
            } else {
                "out-of-sync"
            },
            if report.is_dirty { "dirty" } else { "clean" }
        );
        println!("  Note:        {}", report.note);
    }

    Ok(ExitCode::Success)
}

#[derive(Serialize)]
struct SetupReport {
    git_installed: bool,
    gh_installed: bool,
    package_manager: Option<&'static str>,
    plans: Vec<InstallPlan>,
}

fn cmd_setup_tools(
    paths: &AppPaths,
    check_only: bool,
    auto_yes: bool,
    json: bool,
) -> Result<ExitCode> {
    let config = load_or_default(&paths.config_file).unwrap_or_else(|_| Config::default());
    let git_cli = GitCli::new(config.git.binary_path.clone());
    let gh_cli = GhCli::new(config.github.gh_binary_path.clone());

    let git_installed = git_cli.discover().is_ok();
    let gh_installed = gh_cli.discover().is_some();
    let pm = detect_package_manager();

    let mut missing = Vec::new();
    if !git_installed {
        missing.push(ManagedTool::Git);
    }
    if !gh_installed {
        missing.push(ManagedTool::GitHubCli);
    }

    let plans: Vec<InstallPlan> = match pm {
        Some(manager) => missing
            .iter()
            .map(|tool| build_install_plan(*tool, manager))
            .collect(),
        None => Vec::new(),
    };

    if json {
        let report = SetupReport {
            git_installed,
            gh_installed,
            package_manager: pm.map(|p| p.display_name()),
            plans: plans.clone(),
        };
        println!("{}", serde_json::to_string_pretty(&report)?);
        if check_only || missing.is_empty() {
            return Ok(ExitCode::Success);
        }
    } else {
        println!(
            "Git CLI: {}",
            if git_installed {
                "installed (will not reinstall)"
            } else {
                "missing"
            }
        );
        println!(
            "GitHub CLI (gh): {}",
            if gh_installed {
                "installed (will not reinstall)"
            } else {
                "missing"
            }
        );
        println!(
            "Package manager: {}",
            pm.map(|p| p.display_name()).unwrap_or("none detected")
        );
    }

    if missing.is_empty() {
        return Ok(ExitCode::Success);
    }

    if plans.is_empty() {
        if !json {
            for tool in missing {
                println!(
                    "Manual install required for {}: {}",
                    tool.display_name(),
                    manual_install_url(tool)
                );
            }
        }
        return Ok(ExitCode::GeneralError);
    }

    if check_only {
        if !json {
            println!("\nPlanned install commands (dry-run; --check specified):");
            for plan in &plans {
                println!("  {}", plan.display_command());
            }
        }
        return Ok(ExitCode::Success);
    }

    if !auto_yes {
        println!("\nThe following commands will be executed:");
        for plan in &plans {
            let elev = if plan.requires_elevation {
                " [requires elevated privileges]"
            } else {
                ""
            };
            println!("  {}{elev}", plan.display_command());
        }
        print!("Proceed with installation? [y/N]: ");
        io::stdout().flush()?;
        let mut line = String::new();
        io::stdin().read_line(&mut line)?;
        if !matches!(line.trim().to_ascii_lowercase().as_str(), "y" | "yes") {
            println!("Installation cancelled.");
            return Ok(ExitCode::Cancelled);
        }
    }

    for plan in &plans {
        println!("Installing {}...", plan.tool.display_name());
        execute_install_plan(plan)?;
    }

    // Verify after installation.
    let git_ok = git_cli.discover().is_ok();
    let gh_ok = gh_cli.discover().is_some();
    if !git_ok || !gh_ok {
        println!("Verification incomplete: you may need to open a new terminal so PATH refreshes.");
        return Ok(ExitCode::VerificationFailed);
    }

    println!("All tools installed and verified.");
    Ok(ExitCode::Success)
}
