//! Simple workspace launcher, registry importer, and one-action compound flows:
//! - `pgh` (no args) / `pgh launcher` — interactive numbered menu
//! - `pgh import-registry <file>` — read-only import of `projects_registry.json`
//! - `pgh workspace scan` / `pgh workspace add-root <path>`
//! - `pgh bring-local <project>` — clone + auto-restore encrypted `.progit/` secrets
//! - `pgh offload <project>` — backup + verify + deletion gate + safe local removal

use std::io::{self, IsTerminal, Write};
use std::path::{Path, PathBuf};

use anyhow::{bail, Context, Result};
use secrecy::SecretString;
use serde::{Deserialize, Serialize};

use progit_backup::{
    create_backup, evaluate_deletion_gate, verify_backup, DEFAULT_CHUNK_SIZE_BYTES,
};
use progit_config::{load_or_default, save_atomic, Config};
use progit_core::time::utc_now_rfc3339;
use progit_core::{AppPaths, ExitCode};
use progit_git::GitCli;
use progit_restore::restore_backup;
use progit_storage::{Database, LocationState, NewProject, ProjectGroup, ProjectRecord};
use progit_vault::{classify_ignored_path, IgnoredClass, Vault};

#[derive(Debug, Deserialize)]
struct BatRegistryEntry {
    #[serde(alias = "Folder", alias = "folder")]
    folder: String,
    #[serde(alias = "App", alias = "app", default)]
    app: Option<String>,
    #[serde(alias = "Desc", alias = "desc", default)]
    desc: Option<String>,
    #[serde(alias = "Vis", alias = "vis", default)]
    vis: Option<String>,
    #[serde(alias = "Url", alias = "url", default)]
    url: Option<String>,
}

#[derive(Debug, Deserialize)]
struct BatRegistryFile {
    #[serde(alias = "Main", alias = "main", default)]
    main: Vec<BatRegistryEntry>,
    #[serde(alias = "Extra", alias = "extra", default)]
    extra: Vec<BatRegistryEntry>,
}

#[derive(Debug, Serialize)]
struct ImportReport {
    source_file: String,
    workspace_root: String,
    inserted: usize,
    updated: usize,
    local_count: usize,
    cloud_count: usize,
}

fn open_cfg_and_db(paths: &AppPaths) -> Result<(Config, Database)> {
    let config = load_or_default(&paths.config_file).unwrap_or_else(|_| Config::default());
    let db_path = config
        .storage
        .database_path
        .clone()
        .unwrap_or_else(|| paths.database_file.clone());
    let db = Database::open(&db_path)?;
    Ok((config, db))
}

fn primary_workspace_root(config: &Config) -> Option<PathBuf> {
    config
        .workspace
        .workspace_roots
        .first()
        .cloned()
        .or_else(|| config.workspace.default_project_dir.clone())
}

fn read_secret_prompt(env_var: &str, prompt: &str) -> Result<SecretString> {
    if let Ok(val) = std::env::var(env_var) {
        if !val.trim().is_empty() {
            return Ok(SecretString::from(val));
        }
    }
    print!("{prompt}: ");
    io::stdout().flush()?;
    let mut input = String::new();
    io::stdin().read_line(&mut input)?;
    let trimmed = input.trim_end_matches(&['\r', '\n'][..]).to_string();
    if trimmed.is_empty() {
        bail!("secret input must not be empty");
    }
    Ok(SecretString::from(trimmed))
}

fn dir_size_bytes(path: &Path) -> u64 {
    let mut total = 0u64;
    let Ok(entries) = std::fs::read_dir(path) else {
        return 0;
    };
    for entry in entries.flatten() {
        let Ok(meta) = entry.metadata() else {
            continue;
        };
        if meta.is_file() {
            total = total.saturating_add(meta.len());
        } else if meta.is_dir() && !meta.file_type().is_symlink() {
            total = total.saturating_add(dir_size_bytes(&entry.path()));
        }
    }
    total
}

fn format_size(bytes: u64) -> String {
    const MIB: f64 = 1_048_576.0;
    const GIB: f64 = 1_073_741_824.0;
    let b = bytes as f64;
    if b >= GIB {
        format!("{:.2} GB", b / GIB)
    } else if b >= MIB {
        format!("{:.1} MB", b / MIB)
    } else {
        format!("{:.1} KB", b / 1024.0)
    }
}

/// Add a watched workspace root folder to `config.toml`.
pub fn cmd_workspace_add_root(paths: &AppPaths, root: &Path, json: bool) -> Result<ExitCode> {
    if !root.is_dir() {
        bail!(
            "workspace root '{}' is not an existing directory",
            root.display()
        );
    }
    let canon = std::fs::canonicalize(root)?;
    let mut config = load_or_default(&paths.config_file).unwrap_or_else(|_| Config::default());
    if !config.workspace.workspace_roots.iter().any(|p| p == &canon) {
        config.workspace.workspace_roots.push(canon.clone());
        if config.workspace.default_project_dir.is_none() {
            config.workspace.default_project_dir = Some(canon.clone());
        }
        save_atomic(&paths.config_file, &config)?;
    }

    if json {
        println!(
            "{}",
            serde_json::to_string_pretty(&serde_json::json!({
                "workspace_roots": config.workspace.workspace_roots,
            }))?
        );
    } else {
        println!("Watching workspace root: {}", canon.display());
    }
    Ok(ExitCode::Success)
}

/// Scan watched workspace roots for unregistered folders.
pub fn cmd_workspace_scan(
    paths: &AppPaths,
    root_override: Option<&Path>,
    json: bool,
) -> Result<ExitCode> {
    let (config, db) = open_cfg_and_db(paths)?;
    let roots: Vec<PathBuf> = if let Some(r) = root_override {
        vec![r.to_path_buf()]
    } else if !config.workspace.workspace_roots.is_empty() {
        config.workspace.workspace_roots.clone()
    } else if let Some(ref d) = config.workspace.default_project_dir {
        vec![d.clone()]
    } else {
        vec![std::env::current_dir()?]
    };

    #[derive(Serialize)]
    struct RootScan {
        root: String,
        unregistered: Vec<String>,
    }

    let mut reports = Vec::new();
    for root in &roots {
        let unregistered = db.scan_unregistered_folders(root)?;
        reports.push(RootScan {
            root: root.display().to_string(),
            unregistered,
        });
    }

    if json {
        println!("{}", serde_json::to_string_pretty(&reports)?);
    } else {
        for r in &reports {
            println!("Workspace: {}", r.root);
            if r.unregistered.is_empty() {
                println!("  No unregistered folders found.");
            } else {
                for name in &r.unregistered {
                    println!("  + {name}");
                }
            }
        }
    }
    Ok(ExitCode::Success)
}

/// Import projects from a `projects_registry.json` file (read-only; never modifies source files).
pub fn cmd_import_registry(
    paths: &AppPaths,
    registry_file: &Path,
    root_override: Option<&Path>,
    json: bool,
) -> Result<ExitCode> {
    let raw = std::fs::read_to_string(registry_file)
        .with_context(|| format!("failed reading registry file '{}'", registry_file.display()))?;
    // PowerShell 5.1 `Set-Content -Encoding UTF8` prepends a UTF-8 BOM (\u{feff}).
    let clean = raw.strip_prefix('\u{feff}').unwrap_or(&raw);
    let parsed: BatRegistryFile = serde_json::from_str(clean)
        .with_context(|| format!("invalid JSON in '{}'", registry_file.display()))?;

    let ws_root = match root_override {
        Some(r) => r.to_path_buf(),
        None => registry_file
            .parent()
            .filter(|p| !p.as_os_str().is_empty())
            .map(Path::to_path_buf)
            .unwrap_or_else(|| PathBuf::from(".")),
    };
    let ws_root = std::fs::canonicalize(&ws_root).unwrap_or(ws_root);

    let (mut config, db) = open_cfg_and_db(paths)?;
    if !config
        .workspace
        .workspace_roots
        .iter()
        .any(|p| p == &ws_root)
    {
        config.workspace.workspace_roots.push(ws_root.clone());
        if config.workspace.default_project_dir.is_none() {
            config.workspace.default_project_dir = Some(ws_root.clone());
        }
        save_atomic(&paths.config_file, &config)?;
    }

    let mut inserted = 0usize;
    let mut updated = 0usize;
    let mut local_count = 0usize;
    let mut cloud_count = 0usize;

    let mut import_list = |entries: Vec<BatRegistryEntry>, group: ProjectGroup| -> Result<()> {
        for entry in entries {
            let folder = entry.folder.trim();
            if folder.is_empty() {
                continue;
            }
            let target = ws_root.join(folder);
            let exists = target.is_dir();
            let loc = if exists {
                local_count += 1;
                LocationState::Local
            } else {
                cloud_count += 1;
                LocationState::Cloud
            };
            let local_path = if exists {
                std::fs::canonicalize(&target).unwrap_or(target)
            } else {
                target
            };
            let (_, was_inserted) = db.upsert_imported_project(&NewProject {
                name: folder.to_string(),
                local_path: local_path.display().to_string(),
                remote_url: entry.url.filter(|u| !u.trim().is_empty()),
                default_branch: None,
                app_name: entry.app.filter(|s| !s.trim().is_empty()),
                description: entry.desc.filter(|s| !s.trim().is_empty()),
                visibility: entry.vis.filter(|s| !s.trim().is_empty()),
                project_group: group,
                location_state: loc,
            })?;
            if was_inserted {
                inserted += 1;
            } else {
                updated += 1;
            }
        }
        Ok(())
    };

    import_list(parsed.main, ProjectGroup::Main)?;
    import_list(parsed.extra, ProjectGroup::Archived)?;

    let report = ImportReport {
        source_file: registry_file.display().to_string(),
        workspace_root: ws_root.display().to_string(),
        inserted,
        updated,
        local_count,
        cloud_count,
    };

    if json {
        println!("{}", serde_json::to_string_pretty(&report)?);
    } else {
        println!(
            "Imported {} project(s) from {} ({} new, {} updated).",
            inserted + updated,
            report.source_file,
            inserted,
            updated
        );
        println!(
            "  Workspace root: {} ({} local, {} cloud)",
            report.workspace_root, local_count, cloud_count
        );
    }
    Ok(ExitCode::Success)
}

/// Clone a cloud project (or inspect an existing local one) and auto-restore `.progit/` secrets.
pub fn cmd_bring_local(
    paths: &AppPaths,
    identifier: &str,
    dest_override: Option<&Path>,
    json: bool,
) -> Result<ExitCode> {
    let (config, db) = open_cfg_and_db(paths)?;
    let project = db
        .find_project(identifier)?
        .ok_or_else(|| anyhow::anyhow!("project '{identifier}' is not registered"))?;

    let target = if let Some(d) = dest_override {
        d.to_path_buf()
    } else if !project.local_path.is_empty() {
        PathBuf::from(&project.local_path)
    } else if let Some(root) = primary_workspace_root(&config) {
        root.join(&project.name)
    } else {
        std::env::current_dir()?.join(&project.name)
    };

    let git = GitCli::new(config.git.binary_path);
    let cloned = if target.is_dir() {
        false
    } else {
        let remote = project.remote_url.as_deref().ok_or_else(|| {
            anyhow::anyhow!("project '{}' has no remote URL to clone", project.name)
        })?;
        if let Some(parent) = target.parent().filter(|p| !p.as_os_str().is_empty()) {
            std::fs::create_dir_all(parent)?;
        }
        let target_str = target.to_string_lossy().into_owned();
        if !json {
            println!("Cloning '{}' from {} ...", project.name, remote);
        }
        let out = git.run(&["clone", remote, &target_str])?;
        if !out.success() {
            bail!("git clone failed: {}", out.combined_trimmed());
        }
        true
    };

    let canon = std::fs::canonicalize(&target).unwrap_or(target);
    db.set_project_location_state(
        &project.id,
        LocationState::Local,
        Some(&canon.to_string_lossy()),
    )?;

    let vault = Vault::at_project(&canon);
    let mut restored_files = 0usize;
    let mut vault_found = false;
    if vault.header_path().exists() {
        vault_found = true;
        let ids = vault.list_manifests();
        if let Some(latest_id) = ids.last() {
            let pass = read_secret_prompt(
                "PROGIT_VAULT_PASSPHRASE",
                "Enter vault passphrase to restore ignored files",
            )?;
            let (_, vk) = vault.unlock_with_passphrase(&pass)?;
            let report = restore_backup(&vault, &vk, latest_id, &canon)?;
            restored_files = report.files_restored;
        }
    }

    if json {
        println!(
            "{}",
            serde_json::to_string_pretty(&serde_json::json!({
                "project": project.name,
                "path": canon,
                "cloned": cloned,
                "vault_found": vault_found,
                "restored_files": restored_files,
            }))?
        );
    } else {
        println!(
            "[OK] '{}' is now LOCAL at {}",
            project.name,
            canon.display()
        );
        if vault_found {
            println!("     Restored {restored_files} encrypted file(s) from .progit/.");
        } else {
            println!("     No .progit/ vault found in this repo (source only).");
        }
    }
    Ok(ExitCode::Success)
}

/// Safely backup, verify, gate-check, and remove a local project folder, keeping its `CLOUD` entry.
pub fn cmd_offload(
    paths: &AppPaths,
    identifier: &str,
    auto_yes: bool,
    json: bool,
) -> Result<ExitCode> {
    let (config, db) = open_cfg_and_db(paths)?;
    let project = db
        .find_project(identifier)?
        .ok_or_else(|| anyhow::anyhow!("project '{identifier}' is not registered"))?;
    let target = PathBuf::from(&project.local_path);
    if !target.is_dir() {
        bail!(
            "'{}' is not currently on local disk ({})",
            project.name,
            target.display()
        );
    }

    let git = GitCli::new(config.git.binary_path);
    let repo_status = git.inspect_repo(&target)?;
    let remote_head_oid = if let Some(ref b) = repo_status.branch {
        let target_s = target.to_string_lossy();
        let ref_spec = format!("refs/heads/{b}");
        git.run(&["-C", &target_s, "ls-remote", "--heads", "origin", &ref_spec])
            .ok()
            .filter(|o| o.success())
            .and_then(|o| o.stdout.split_whitespace().next().map(str::to_string))
    } else {
        None
    };

    let ignored = git.list_ignored_files(&target).unwrap_or_default();
    let important: Vec<String> = ignored
        .into_iter()
        .filter(|p| classify_ignored_path(p).class == IgnoredClass::Important)
        .collect();

    let vault = Vault::at_project(&target);
    if !vault.header_path().exists() {
        if json {
            println!(
                "{}",
                serde_json::to_string_pretty(&serde_json::json!({
                    "allowed": false,
                    "blockers": ["no encrypted .progit/ vault initialized for this project"],
                    "important_ignored_count": important.len(),
                }))?
            );
        } else {
            println!("[BLOCKED] Cannot safely offload '{}':", project.name);
            println!("  - No encrypted .progit/ vault initialized for this project.");
            println!(
                "  Tip: run `pgh vault init {}` first (found {} important ignored file(s)).",
                project.name,
                important.len()
            );
        }
        return Ok(ExitCode::GeneralError);
    }

    let pass = read_secret_prompt(
        "PROGIT_VAULT_PASSPHRASE",
        "Enter vault passphrase to backup & verify before offload",
    )?;
    let (_, vk) = vault.unlock_with_passphrase(&pass)?;

    let mut backup_id_done: Option<String> = None;
    if !important.is_empty() {
        let b = create_backup(
            &vault,
            &vk,
            repo_status.head_oid.clone(),
            &important,
            DEFAULT_CHUNK_SIZE_BYTES,
        )?;
        let vr = verify_backup(&vault, &vk, &b.backup_id);
        if !vr.ok {
            bail!(
                "encrypted backup verification failed: {}",
                vr.errors.join("; ")
            );
        }
        backup_id_done = Some(b.backup_id);
        db.record_project_backup(&project.id, &utc_now_rfc3339())?;
    }

    let gate = evaluate_deletion_gate(
        &repo_status,
        remote_head_oid.as_deref(),
        &vault,
        &vk,
        backup_id_done.as_deref(),
    );

    if !gate.allowed {
        if json {
            println!("{}", serde_json::to_string_pretty(&gate)?);
        } else {
            println!("[BLOCKED] Cannot safely offload '{}':", project.name);
            for reason in &gate.blockers {
                println!("  - {reason}");
            }
        }
        return Ok(ExitCode::GeneralError);
    }

    let reclaim_bytes = dir_size_bytes(&target);
    if !auto_yes {
        println!(
            "Safety gate PASSED for '{}' (reclaims {}).",
            project.name,
            format_size(reclaim_bytes)
        );
        print!(
            "Delete local folder '{}' and keep as CLOUD? [y/N]: ",
            target.display()
        );
        io::stdout().flush()?;
        let mut line = String::new();
        io::stdin().read_line(&mut line)?;
        if !matches!(line.trim().to_ascii_lowercase().as_str(), "y" | "yes") {
            println!("Cancelled — local files untouched.");
            return Ok(ExitCode::Cancelled);
        }
    }

    std::fs::remove_dir_all(&target)?;
    db.set_project_location_state(&project.id, LocationState::Cloud, None)?;

    if json {
        println!(
            "{}",
            serde_json::to_string_pretty(&serde_json::json!({
                "offloaded": true,
                "project": project.name,
                "reclaimed_bytes": reclaim_bytes,
                "backup_id": backup_id_done,
            }))?
        );
    } else {
        println!(
            "[OFFLOADED] '{}' removed locally (reclaimed {}). Run `pgh bring-local {}` anytime to restore.",
            project.name,
            format_size(reclaim_bytes),
            project.name
        );
    }
    Ok(ExitCode::Success)
}

fn display_path(path: &Path) -> String {
    let s = path.display().to_string();
    s.strip_prefix(r"\\?\").unwrap_or(&s).to_string()
}

fn sanitize_ascii_desc(raw: &str, max_len: usize) -> String {
    let normalized = raw
        .replace(['\u{2014}', '\u{2013}'], "-")
        .replace('\u{2026}', "...");
    let trimmed = normalized.trim();
    if trimmed.chars().count() <= max_len {
        return trimmed.to_string();
    }
    let mut out: String = trimmed.chars().take(max_len.saturating_sub(3)).collect();
    out.push_str("...");
    out
}

/// Interactive single-screen launcher modeled after `Documents_Project_Cloner.bat`.
pub fn run_interactive_launcher(paths: &AppPaths) -> Result<ExitCode> {
    if !io::stdin().is_terminal() {
        bail!("interactive launcher requires a terminal; run `pgh --help` for commands");
    }

    const RESET: &str = "\x1b[0m";
    const BOLD: &str = "\x1b[1m";
    const DIM: &str = "\x1b[90m";
    const CYAN: &str = "\x1b[96m";
    const GREEN: &str = "\x1b[92m";
    const YELLOW: &str = "\x1b[93m";
    const MAGENTA: &str = "\x1b[95m";
    const WHITE: &str = "\x1b[97m";

    let mut active_group = ProjectGroup::Main;

    loop {
        let (config, db) = open_cfg_and_db(paths)?;
        let all_projects = db.list_projects()?;
        let visible: Vec<&ProjectRecord> = all_projects
            .iter()
            .filter(|p| p.project_group == active_group)
            .collect();

        let local_count = visible
            .iter()
            .filter(|p| Path::new(&p.local_path).is_dir())
            .count();
        let cloud_count = visible.len().saturating_sub(local_count);

        let ws_root = primary_workspace_root(&config);
        let new_folders = match ws_root.as_deref() {
            Some(r) => db.scan_unregistered_folders(r).unwrap_or_default(),
            None => Vec::new(),
        };

        let group_label = if active_group == ProjectGroup::Main {
            "MAIN"
        } else {
            "ARCHIVED"
        };

        print!("\x1b[2J\x1b[H");
        println!(
            "{CYAN}{BOLD}=========================================================================================={RESET}"
        );
        println!(
            "  {WHITE}{BOLD}PROGIT WORKSPACE{RESET} {DIM}|{RESET} {CYAN}{BOLD}{group_label}{RESET} {DIM}({} projects:{RESET} {GREEN}{local_count} LOCAL{RESET}{DIM},{RESET} {YELLOW}{cloud_count} CLOUD{RESET}{DIM}){RESET}",
            visible.len()
        );
        if let Some(ref r) = ws_root {
            println!("  {DIM}Folder: {}{RESET}", display_path(r));
        } else {
            println!(
                "  {DIM}Folder: (not set - press [N] or run `pgh import-registry <file>`){RESET}"
            );
        }
        println!(
            "{CYAN}{BOLD}=========================================================================================={RESET}"
        );
        if !new_folders.is_empty() {
            println!(
                "  {YELLOW}{BOLD}[!] NEW FOLDER(S) DETECTED:{RESET} {}  {DIM}-> Press [N] to register{RESET}\n",
                new_folders.join(", ")
            );
        }

        if visible.is_empty() {
            println!(
                "  {DIM}(No projects yet. Press [N] to add a folder or [I] to import registry.){RESET}"
            );
        } else {
            for (idx, p) in visible.iter().enumerate() {
                let is_local = Path::new(&p.local_path).is_dir();
                let (loc_color, loc_tag) = if is_local {
                    (GREEN, "[LOCAL]")
                } else {
                    (YELLOW, "[CLOUD]")
                };
                let vis_upper = p
                    .visibility
                    .as_deref()
                    .unwrap_or("private")
                    .to_ascii_uppercase();
                let vis_color = match vis_upper.as_str() {
                    "PUBLIC" => CYAN,
                    "UPSTREAM" => YELLOW,
                    _ => MAGENTA,
                };
                let app_part = match p.app_name.as_deref() {
                    Some(a) if !a.eq_ignore_ascii_case(&p.name) => format!("{a} - "),
                    _ => String::new(),
                };
                let desc_part = p
                    .description
                    .as_deref()
                    .map(|d| sanitize_ascii_desc(&format!("{app_part}{d}"), 48))
                    .unwrap_or_else(|| sanitize_ascii_desc(&app_part, 48));

                println!(
                    " {WHITE}{:>2}.{RESET} {loc_color}{BOLD}{:<7}{RESET} {vis_color}[{:<8}]{RESET} {WHITE}{BOLD}{:<20}{RESET} {DIM}{desc_part}{RESET}",
                    idx + 1,
                    loc_tag,
                    vis_upper,
                    p.name
                );
            }
        }

        println!(
            "\n{CYAN}------------------------------------------------------------------------------------------{RESET}"
        );
        println!(
            "  {GREEN}[#]{RESET} Bring Local   {YELLOW}[D]{RESET} Offload   {CYAN}[I]{RESET} Import JSON   {CYAN}[N]{RESET} Add Folder   {MAGENTA}[P]{RESET} Main/Archived   {DIM}[Q] Quit{RESET}"
        );
        print!("\n{WHITE}{BOLD}Enter choice:{RESET} ");
        io::stdout().flush()?;

        let mut choice = String::new();
        io::stdin().read_line(&mut choice)?;
        let c = choice.trim();

        if c.eq_ignore_ascii_case("q") {
            break;
        } else if c.eq_ignore_ascii_case("p") {
            active_group = if active_group == ProjectGroup::Main {
                ProjectGroup::Archived
            } else {
                ProjectGroup::Main
            };
        } else if c.eq_ignore_ascii_case("i") {
            print!("Path to projects_registry.json: ");
            io::stdout().flush()?;
            let mut p = String::new();
            io::stdin().read_line(&mut p)?;
            let trimmed = p.trim().trim_matches('"');
            if !trimmed.is_empty() {
                if let Err(e) = cmd_import_registry(paths, Path::new(trimmed), None, false) {
                    eprintln!("Import failed: {e}");
                }
            }
            print!("\n{DIM}Press Enter to continue...{RESET}");
            io::stdout().flush()?;
            let _ = io::stdin().read_line(&mut String::new());
        } else if c.eq_ignore_ascii_case("d") {
            print!("Enter project # or name to Offload safely: ");
            io::stdout().flush()?;
            let mut target = String::new();
            io::stdin().read_line(&mut target)?;
            let t = target.trim();
            let chosen = t
                .parse::<usize>()
                .ok()
                .and_then(|n| visible.get(n.saturating_sub(1)))
                .map(|p| p.name.as_str())
                .unwrap_or(t);
            if !chosen.is_empty() {
                if let Err(e) = cmd_offload(paths, chosen, false, false) {
                    eprintln!("Offload failed: {e}");
                }
            }
            print!("\n{DIM}Press Enter to continue...{RESET}");
            io::stdout().flush()?;
            let _ = io::stdin().read_line(&mut String::new());
        } else if c.eq_ignore_ascii_case("n") {
            let root = ws_root.unwrap_or_else(|| std::env::current_dir().unwrap_or_default());
            print!(
                "Folder path inside {} (or full path): ",
                display_path(&root)
            );
            io::stdout().flush()?;
            let mut fp = String::new();
            io::stdin().read_line(&mut fp)?;
            let raw = fp.trim().trim_matches('"');
            if !raw.is_empty() {
                let candidate = PathBuf::from(raw);
                let full = if candidate.is_absolute() {
                    candidate
                } else {
                    root.join(candidate)
                };
                if let Err(e) = crate::projects::cmd_project_add(paths, Some(full), None, false) {
                    eprintln!("Add failed: {e}");
                }
            }
            print!("\n{DIM}Press Enter to continue...{RESET}");
            io::stdout().flush()?;
            let _ = io::stdin().read_line(&mut String::new());
        } else if let Ok(num) = c.parse::<usize>() {
            if let Some(p) = num.checked_sub(1).and_then(|i| visible.get(i)) {
                if let Err(e) = cmd_bring_local(paths, &p.name, None, false) {
                    eprintln!("Bring-local failed: {e}");
                }
            } else {
                println!("Invalid project number.");
            }
            print!("\n{DIM}Press Enter to continue...{RESET}");
            io::stdout().flush()?;
            let _ = io::stdin().read_line(&mut String::new());
        }
    }

    Ok(ExitCode::Success)
}
