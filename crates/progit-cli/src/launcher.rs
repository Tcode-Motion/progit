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
use progit_core::platform::run_command;
use progit_core::time::utc_now_rfc3339;
use progit_core::{AppPaths, ExitCode};
use progit_git::{GitCli, VAULT_GIT_REF};
use progit_github::{api::parse_github_repo_slug, GhCli, GhHealthState};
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
        let target_str = target
            .to_string_lossy()
            .strip_prefix(r"\\?\")
            .unwrap_or(&target.to_string_lossy())
            .to_string();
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
    // Try fetching hidden vault ref `refs/progit/vault` if no local `.progit/` exists yet.
    if !vault.header_path().exists() {
        let _ = git.fetch_vault_ref(&canon, "origin", VAULT_GIT_REF);
    }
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

fn project_parent_folder(proj: &ProjectRecord) -> String {
    let p = Path::new(&proj.local_path);
    match p.parent() {
        Some(parent) if !parent.as_os_str().is_empty() => display_path(parent),
        _ => "Other".to_string(),
    }
}

fn local_backup_badge(proj: &ProjectRecord) -> (&'static str, &'static str) {
    let local_dir = Path::new(&proj.local_path);
    if !local_dir.is_dir() {
        if proj.last_backup_at.is_some() {
            return ("\x1b[92m", "[BK:OK]  ");
        }
        return ("\x1b[91m", "[NO BK]  ");
    }
    let vault = Vault::at_project(local_dir);
    if vault.header_path().exists() && !vault.list_manifests().is_empty() {
        ("\x1b[92m", "[BK:OK]  ")
    } else if vault.header_path().exists() {
        ("\x1b[93m", "[BK:EMPT]")
    } else {
        ("\x1b[91m", "[NO BK]  ")
    }
}

fn short_name(name: &str, max_len: usize) -> String {
    if name.chars().count() <= max_len {
        return name.to_string();
    }
    let mut out: String = name.chars().take(max_len.saturating_sub(3)).collect();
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
    const RED: &str = "\x1b[91m";
    const MAGENTA: &str = "\x1b[95m";
    const WHITE: &str = "\x1b[97m";

    let mut active_group = ProjectGroup::Main;

    loop {
        let (config, db) = open_cfg_and_db(paths)?;
        let all_projects = db.list_projects()?;
        let filtered: Vec<ProjectRecord> = all_projects
            .into_iter()
            .filter(|p| p.project_group == active_group)
            .collect();

        // Group projects automatically by parent folder so multi-workspace setups stay separated.
        let mut groups_map: std::collections::BTreeMap<String, Vec<ProjectRecord>> =
            std::collections::BTreeMap::new();
        for p in filtered {
            let folder_key = project_parent_folder(&p);
            groups_map.entry(folder_key).or_default().push(p);
        }

        // Flatten in displayed order so sequential numbers [#] match the screen exactly.
        let mut ordered: Vec<ProjectRecord> = Vec::new();
        let mut grouped_ranges: Vec<(String, usize, usize)> = Vec::new();
        for (folder, mut items) in groups_map {
            items.sort_by_key(|p| p.name.to_ascii_lowercase());
            let start = ordered.len();
            ordered.extend(items);
            grouped_ranges.push((folder, start, ordered.len()));
        }

        let local_count = ordered
            .iter()
            .filter(|p| Path::new(&p.local_path).is_dir())
            .count();
        let cloud_count = ordered.len().saturating_sub(local_count);
        let backup_missing_count = ordered
            .iter()
            .filter(|p| {
                let d = Path::new(&p.local_path);
                if !d.is_dir() {
                    return false;
                }
                let v = Vault::at_project(d);
                !v.header_path().exists() || v.list_manifests().is_empty()
            })
            .count();

        let ws_roots = if !config.workspace.workspace_roots.is_empty() {
            config.workspace.workspace_roots.clone()
        } else if let Some(ref d) = config.workspace.default_project_dir {
            vec![d.clone()]
        } else {
            Vec::new()
        };

        let mut new_folders: Vec<String> = Vec::new();
        for r in &ws_roots {
            if let Ok(found) = db.scan_unregistered_folders(r) {
                for f in found {
                    new_folders.push(f);
                }
            }
        }

        let group_label = if active_group == ProjectGroup::Main {
            "MAIN"
        } else {
            "ARCHIVED"
        };

        print!("\x1b[2J\x1b[H");
        println!(
            "{CYAN}{BOLD}=================================================================================================={RESET}"
        );
        let bk_summary = if backup_missing_count == 0 && local_count > 0 {
            format!("{GREEN}ALL LOCAL BACKED UP{RESET}")
        } else if backup_missing_count > 0 {
            format!("{RED}{backup_missing_count} NO BACKUP{RESET}")
        } else {
            format!("{DIM}0 LOCAL{RESET}")
        };
        println!(
            "  {WHITE}{BOLD}PROGIT WORKSPACE{RESET} {DIM}|{RESET} {CYAN}{BOLD}{group_label}{RESET} {DIM}({} projects:{RESET} {GREEN}{local_count} LOCAL{RESET}{DIM},{RESET} {YELLOW}{cloud_count} CLOUD{RESET}{DIM},{RESET} {bk_summary}{DIM}){RESET}",
            ordered.len()
        );
        if ws_roots.is_empty() {
            println!(
                "  {DIM}Folders: (none set - press [N] or run `pgh import-registry <file>`){RESET}"
            );
        } else {
            let joined: Vec<String> = ws_roots.iter().map(|r| display_path(r)).collect();
            println!(
                "  {DIM}Folders ({}): {}{RESET}",
                joined.len(),
                joined.join("  |  ")
            );
        }
        println!(
            "{CYAN}{BOLD}=================================================================================================={RESET}"
        );

        if !new_folders.is_empty() {
            println!(
                "  {YELLOW}{BOLD}[!] NEW FOLDER(S):{RESET} {}  {DIM}-> Press [N] to register{RESET}",
                sanitize_ascii_desc(&new_folders.join(", "), 64)
            );
        }

        if ordered.is_empty() {
            println!(
                "  {DIM}(No projects yet. Press [N] to add a folder or [I] to import registry.){RESET}"
            );
        } else {
            for (folder, start, end) in &grouped_ranges {
                let slice = &ordered[*start..*end];
                let f_local = slice
                    .iter()
                    .filter(|p| Path::new(&p.local_path).is_dir())
                    .count();
                let f_cloud = slice.len().saturating_sub(f_local);
                println!(
                    "\n  {CYAN}{BOLD}[FOLDER] {folder}{RESET}  {DIM}({} total: {f_local} local, {f_cloud} cloud){RESET}",
                    slice.len()
                );

                for (offset, p) in slice.iter().enumerate() {
                    let idx = start + offset;
                    let is_local = Path::new(&p.local_path).is_dir();
                    let (loc_color, loc_tag) = if is_local {
                        (GREEN, "[LOCAL]")
                    } else {
                        (YELLOW, "[CLOUD]")
                    };
                    let (bk_color, bk_tag) = local_backup_badge(p);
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
                        .map(|d| sanitize_ascii_desc(&format!("{app_part}{d}"), 36))
                        .unwrap_or_else(|| sanitize_ascii_desc(&app_part, 36));
                    let name_col = short_name(&p.name, 22);

                    println!(
                        " {WHITE}{:>2}.{RESET} {loc_color}{BOLD}{:<7}{RESET} {bk_color}{bk_tag}{RESET} {vis_color}[{:<8}]{RESET} {WHITE}{BOLD}{:<22}{RESET} {DIM}{desc_part}{RESET}",
                        idx + 1,
                        loc_tag,
                        vis_upper,
                        name_col
                    );
                }
            }
        }

        println!(
            "\n{CYAN}--------------------------------------------------------------------------------------------------{RESET}"
        );
        println!(
            "  {GREEN}[#]{RESET} Bring Local  {GREEN}[B]{RESET} Backup/Push  {CYAN}[S]{RESET} Git Sync  {YELLOW}[D]{RESET} Offload  {CYAN}[E]{RESET} Edit  {YELLOW}[K]{RESET} Keys  {CYAN}[W]{RESET} 64-Key  {MAGENTA}[G]{RESET} GitHub  {CYAN}[I]{RESET} Import  {CYAN}[N]{RESET} Add  {MAGENTA}[P]{RESET} Main/Arch  {GREEN}[H]{RESET} Help  {DIM}[Q] Quit{RESET}"
        );
        print!("\n{WHITE}{BOLD}Enter choice:{RESET} ");
        io::stdout().flush()?;

        let mut choice = String::new();
        io::stdin().read_line(&mut choice)?;
        let c = choice.trim();

        let visible: Vec<&ProjectRecord> = ordered.iter().collect();
        let ws_root = ws_roots.first().cloned();

        if c.eq_ignore_ascii_case("q") {
            break;
        } else if c.eq_ignore_ascii_case("w") {
            show_workspace_key_menu(paths);
        } else if c.eq_ignore_ascii_case("k") {
            show_security_keys_menu(paths, &ordered);
        } else if c.eq_ignore_ascii_case("b") {
            run_backup_check_interactive(paths, &ordered);
            pause_enter();
        } else if c.eq_ignore_ascii_case("s") {
            run_git_sync_interactive(paths, &ordered);
            pause_enter();
        } else if c.eq_ignore_ascii_case("h") {
            show_colorful_help();
            pause_enter();
        } else if c.eq_ignore_ascii_case("g") {
            show_github_account_menu(paths);
        } else if c.eq_ignore_ascii_case("e") {
            print!("Enter project # or name to edit: ");
            io::stdout().flush()?;
            let mut target = String::new();
            io::stdin().read_line(&mut target)?;
            let t = target.trim();
            let chosen = t
                .parse::<usize>()
                .ok()
                .and_then(|n| visible.get(n.saturating_sub(1)))
                .copied();
            let found = match chosen {
                Some(p) => Some(p.clone()),
                None if !t.is_empty() => db.find_project(t)?,
                None => None,
            };
            match found {
                Some(proj) => {
                    if let Err(e) = edit_project_interactive(paths, &proj) {
                        eprintln!("{YELLOW}Edit failed:{RESET} {e}");
                    }
                }
                None => println!("{YELLOW}Project not found.{RESET}"),
            }
            pause_enter();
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

fn pause_enter() {
    print!("\n\x1b[90mPress Enter to continue...\x1b[0m");
    let _ = io::stdout().flush();
    let _ = io::stdin().read_line(&mut String::new());
}

fn prompt_or_autogenerate_batch_passphrase() -> Result<SecretString> {
    if let Ok(val) = std::env::var("PROGIT_VAULT_PASSPHRASE") {
        if val.trim().chars().count() >= 8 {
            return Ok(SecretString::from(val));
        }
    }
    print!(
        "Vault passphrase for batch (min 8 chars, or \x1b[92mEnter\x1b[0m to auto-generate strong random key): "
    );
    io::stdout().flush()?;
    let mut input = String::new();
    io::stdin().read_line(&mut input)?;
    let trimmed = input.trim_end_matches(&['\r', '\n'][..]).to_string();
    if trimmed.is_empty() {
        let generated = progit_security::generate_recovery_phrase();
        use secrecy::ExposeSecret;
        println!(
            "\n  \x1b[93m\x1b[1m[AUTO-GENERATED MASTER PASSPHRASE — SAVE THIS OFFLINE NOW]\x1b[0m\n  \x1b[96m{}\x1b[0m\n  \x1b[90m(Used in memory for this batch only — never saved to disk.)\x1b[0m\n",
            generated.expose_secret()
        );
        return Ok(generated);
    }
    if trimmed.chars().count() < 8 {
        bail!("passphrase must be at least 8 characters (or press Enter to auto-generate)");
    }
    Ok(SecretString::from(trimmed))
}

fn prompt_with_default(label: &str, current: &str) -> Result<String> {
    if current.is_empty() {
        print!("  \x1b[97m{label}\x1b[0m: ");
    } else {
        print!("  \x1b[97m{label}\x1b[0m \x1b[90m[{current}]\x1b[0m: ");
    }
    io::stdout().flush()?;
    let mut line = String::new();
    io::stdin().read_line(&mut line)?;
    let trimmed = line.trim();
    if trimmed.is_empty() {
        Ok(current.to_string())
    } else {
        Ok(trimmed.to_string())
    }
}

fn edit_project_interactive(paths: &AppPaths, proj: &ProjectRecord) -> Result<()> {
    const RESET: &str = "\x1b[0m";
    const BOLD: &str = "\x1b[1m";
    const CYAN: &str = "\x1b[96m";
    const GREEN: &str = "\x1b[92m";
    const YELLOW: &str = "\x1b[93m";
    const DIM: &str = "\x1b[90m";

    let (config, db) = open_cfg_and_db(paths)?;
    println!("\n{CYAN}{BOLD}=== Edit Project: {} ==={RESET}", proj.name);
    println!("{DIM}(Press Enter to keep the current value){RESET}\n");

    let new_name = prompt_with_default("Project name", &proj.name)?;
    if new_name != proj.name {
        if let Some(existing) = db.find_project(&new_name)? {
            if existing.id != proj.id {
                println!(
                    "  {YELLOW}[DUPLICATE]{RESET} '{}' is already registered ({} - {}).",
                    existing.name,
                    existing.location_state.as_str().to_ascii_uppercase(),
                    display_path(Path::new(&existing.local_path))
                );
                print!(
                    "  Remove this duplicate entry '{}' from ProGit (local files untouched)? [y/N]: ",
                    proj.name
                );
                io::stdout().flush()?;
                let mut ans = String::new();
                io::stdin().read_line(&mut ans)?;
                if matches!(ans.trim().to_ascii_lowercase().as_str(), "y" | "yes") {
                    db.remove_project(&proj.id)?;
                    println!(
                        "{GREEN}{BOLD}[REMOVED]{RESET} Duplicate entry '{}' unregistered.",
                        proj.name
                    );
                } else {
                    println!("Cancelled - nothing changed.");
                }
                return Ok(());
            }
        }
    }
    if new_name != proj.name {
        if let Some(existing) = db.find_project(&new_name)? {
            if existing.id != proj.id {
                println!(
                    "  {YELLOW}[DUPLICATE]{RESET} '{}' is already registered ({} - {}).",
                    existing.name,
                    existing.location_state.as_str().to_ascii_uppercase(),
                    display_path(Path::new(&existing.local_path))
                );
                print!(
                    "  Remove this duplicate entry '{}' from ProGit (local files untouched)? [y/N]: ",
                    proj.name
                );
                io::stdout().flush()?;
                let mut ans = String::new();
                io::stdin().read_line(&mut ans)?;
                if matches!(ans.trim().to_ascii_lowercase().as_str(), "y" | "yes") {
                    db.remove_project(&proj.id)?;
                    println!(
                        "{GREEN}{BOLD}[REMOVED]{RESET} Duplicate entry '{}' unregistered.",
                        proj.name
                    );
                } else {
                    println!("Cancelled - nothing changed.");
                }
                return Ok(());
            }
        }
    }
    let new_app = prompt_with_default("App display name", proj.app_name.as_deref().unwrap_or(""))?;
    let new_desc = prompt_with_default("Description", proj.description.as_deref().unwrap_or(""))?;
    let new_url_raw = prompt_with_default(
        "GitHub remote URL",
        proj.remote_url.as_deref().unwrap_or(""),
    )?;

    let mut verified_vis = proj
        .visibility
        .clone()
        .unwrap_or_else(|| "private".to_string());
    let mut verified_desc = new_desc.clone();

    // Validate GitHub URL properly and optionally verify via `gh repo view`.
    let final_url = if new_url_raw.is_empty() {
        None
    } else {
        let parsed = parse_github_repo_slug(&new_url_raw);
        match parsed {
            Some((owner, repo)) => {
                let slug = format!("{owner}/{repo}");
                println!("  {GREEN}[OK]{RESET} Valid GitHub repo: {slug}");
                let gh = GhCli::new(config.github.gh_binary_path.clone());
                if let Some(gh_exe) = gh.discover() {
                    let exe = gh_exe.to_string_lossy();
                    if let Ok(out) = run_command(
                        &exe,
                        &["repo", "view", &slug, "--json", "visibility,description"],
                    ) {
                        if out.success() {
                            if let Ok(val) = serde_json::from_str::<serde_json::Value>(&out.stdout)
                            {
                                if let Some(v) = val["visibility"].as_str() {
                                    verified_vis = v.to_ascii_lowercase();
                                    println!("  {GREEN}[VERIFIED]{RESET} GitHub visibility: {v}");
                                }
                                if verified_desc.is_empty() {
                                    if let Some(d) = val["description"].as_str() {
                                        verified_desc = d.to_string();
                                    }
                                }
                            }
                        } else {
                            print!(
                                "  {YELLOW}[WARN]{RESET} Could not verify '{slug}' on GitHub (not found or no access). Save anyway? [y/N]: "
                            );
                            io::stdout().flush()?;
                            let mut confirm = String::new();
                            io::stdin().read_line(&mut confirm)?;
                            if !matches!(confirm.trim().to_ascii_lowercase().as_str(), "y" | "yes")
                            {
                                println!("Cancelled - nothing saved.");
                                return Ok(());
                            }
                        }
                    }
                }
                Some(new_url_raw.clone())
            }
            None => {
                println!(
                    "  {YELLOW}[WARN]{RESET} URL does not look like a GitHub URL (expected https://github.com/owner/repo.git or git@github.com:owner/repo.git)."
                );
                print!("  Save anyway? [y/N]: ");
                io::stdout().flush()?;
                let mut confirm = String::new();
                io::stdin().read_line(&mut confirm)?;
                if !matches!(confirm.trim().to_ascii_lowercase().as_str(), "y" | "yes") {
                    println!("Cancelled — nothing saved.");
                    return Ok(());
                }
                Some(new_url_raw.clone())
            }
        }
    };

    let new_vis = prompt_with_default("Visibility (private/public/upstream)", &verified_vis)?;
    let vis_opt = match new_vis.trim().to_ascii_lowercase().as_str() {
        "public" => Some("public"),
        "upstream" => Some("upstream"),
        _ => Some("private"),
    };

    let cur_grp = proj.project_group.as_str();
    let new_grp_raw = prompt_with_default("Group (main/archived)", cur_grp)?;
    let new_grp = if new_grp_raw.eq_ignore_ascii_case("archived") {
        ProjectGroup::Archived
    } else {
        ProjectGroup::Main
    };

    let app_opt = if new_app.is_empty() {
        None
    } else {
        Some(new_app.as_str())
    };
    let desc_opt = if verified_desc.is_empty() {
        None
    } else {
        Some(verified_desc.as_str())
    };

    db.update_project_details(
        &proj.id,
        &new_name,
        app_opt,
        desc_opt,
        vis_opt,
        final_url.as_deref(),
        new_grp,
    )?;

    // If project is local and remote URL changed, update local git `origin` too.
    let local_dir = Path::new(&proj.local_path);
    if local_dir.join(".git").is_dir() && final_url != proj.remote_url {
        if let Some(ref url) = final_url {
            let git = GitCli::new(config.git.binary_path);
            let dir_s = local_dir.to_string_lossy();
            let has_origin = git
                .run(&["-C", &dir_s, "remote", "get-url", "origin"])
                .map(|o| o.success())
                .unwrap_or(false);
            let res = if has_origin {
                git.run(&["-C", &dir_s, "remote", "set-url", "origin", url])
            } else {
                git.run(&["-C", &dir_s, "remote", "add", "origin", url])
            };
            match res {
                Ok(o) if o.success() => {
                    println!("  {GREEN}[OK]{RESET} Updated local git 'origin' remote.");
                }
                _ => {
                    println!(
                        "  {YELLOW}[WARN]{RESET} Saved in ProGit, but could not update local git 'origin'."
                    );
                }
            }
        }
    }

    println!("\n{GREEN}{BOLD}[SAVED]{RESET} Updated '{new_name}'.");
    Ok(())
}

fn show_github_account_menu(paths: &AppPaths) {
    const RESET: &str = "\x1b[0m";
    const BOLD: &str = "\x1b[1m";
    const CYAN: &str = "\x1b[96m";
    const GREEN: &str = "\x1b[92m";
    const YELLOW: &str = "\x1b[93m";
    const MAGENTA: &str = "\x1b[95m";
    const DIM: &str = "\x1b[90m";

    loop {
        let config = load_or_default(&paths.config_file).unwrap_or_else(|_| Config::default());
        let gh = GhCli::new(config.github.gh_binary_path.clone());
        let status = gh.diagnostics(&config.github.host);

        print!("\x1b[2J\x1b[H");
        println!(
            "{MAGENTA}{BOLD}=========================================================================================={RESET}"
        );
        println!("  {BOLD}GITHUB ACCOUNT & TOOLS{RESET}");
        println!(
            "{MAGENTA}{BOLD}=========================================================================================={RESET}"
        );
        println!("  Host:    {CYAN}{}{RESET}", config.github.host);
        println!(
            "  gh CLI:  {}",
            status
                .version
                .as_deref()
                .map(|v| format!("{GREEN}{v}{RESET}"))
                .unwrap_or_else(|| format!("{YELLOW}not found{RESET}"))
        );
        let auth_label = match status.health_state {
            GhHealthState::InstalledWorking => {
                format!("{GREEN}{BOLD}AUTHENTICATED (API OK){RESET}")
            }
            GhHealthState::AuthRequired => format!("{YELLOW}NOT LOGGED IN{RESET}"),
            GhHealthState::NotInstalled => format!("{YELLOW}NOT INSTALLED{RESET}"),
            GhHealthState::CannotExecute => format!("{YELLOW}CANNOT EXECUTE{RESET}"),
            GhHealthState::CheckFailed => format!("{YELLOW}CHECK FAILED{RESET}"),
        };
        println!("  Status:  {auth_label}");
        if !status.accounts.is_empty() {
            println!("  Account: {GREEN}{}{RESET}", status.accounts.join(", "));
        }
        if let Some(ref proto) = status.protocol {
            println!("  Proto:   {CYAN}{proto}{RESET}");
        }
        if let Some(ref detail) = status.detail {
            println!("  {DIM}Detail:  {detail}{RESET}");
        }

        println!(
            "\n{MAGENTA}------------------------------------------------------------------------------------------{RESET}"
        );
        println!(
            "  {CYAN}[1]{RESET} Refresh Status   {GREEN}[2]{RESET} Login (`gh auth login`)   {YELLOW}[3]{RESET} Logout   {CYAN}[4]{RESET} Run Doctor   {DIM}[B] Back{RESET}"
        );
        print!("\nEnter choice: ");
        let _ = io::stdout().flush();

        let mut choice = String::new();
        if io::stdin().read_line(&mut choice).is_err() {
            break;
        }
        match choice.trim().to_ascii_lowercase().as_str() {
            "b" | "q" => break,
            "1" => {}
            "2" => {
                if let Some(gh_exe) = gh.discover() {
                    let _ = std::process::Command::new(gh_exe)
                        .args(["auth", "login", "--hostname", &config.github.host])
                        .status();
                } else {
                    println!(
                        "{YELLOW}GitHub CLI (gh) not found. Install from https://cli.github.com/{RESET}"
                    );
                }
                pause_enter();
            }
            "3" => {
                if let Some(gh_exe) = gh.discover() {
                    let _ = std::process::Command::new(gh_exe)
                        .args(["auth", "logout", "--hostname", &config.github.host])
                        .status();
                }
                pause_enter();
            }
            "4" => {
                let report = crate::doctor::run_doctor(paths);
                print!("{}", crate::doctor::render_doctor_text(&report));
                pause_enter();
            }
            _ => {}
        }
    }
}

fn show_colorful_help() {
    const RESET: &str = "\x1b[0m";
    const BOLD: &str = "\x1b[1m";
    const CYAN: &str = "\x1b[96m";
    const GREEN: &str = "\x1b[92m";
    const YELLOW: &str = "\x1b[93m";
    const MAGENTA: &str = "\x1b[95m";
    const DIM: &str = "\x1b[90m";

    print!("\x1b[2J\x1b[H");
    println!(
        "{CYAN}{BOLD}=========================================================================================={RESET}"
    );
    println!("  {BOLD}PROGIT (pgh) — COMPLETE QUICK HELP{RESET}");
    println!(
        "{CYAN}{BOLD}=========================================================================================={RESET}"
    );

    println!("\n{GREEN}{BOLD}LAUNCHER SHORTCUT KEYS{RESET}");
    println!("  {GREEN}[#]{RESET}    Bring Local       Clone from GitHub + auto-restore encrypted .progit/ files");
    println!("  {GREEN}[B]{RESET}    Backup/Push       Enter repo # or 0 (private only; pushes to hidden {VAULT_GIT_REF})");
    println!("  {YELLOW}[K]{RESET}    Security & Keys   Vault locations, verify keys, rotate passphrase & safe re-init");
    println!("  {CYAN}[W]{RESET}    64-Key Sync       Generate/sync/login with 64-char Workspace Key (no account!)");
    println!(
        "  {CYAN}[S]{RESET}    Git Sync Check    Enter repo # or 0 to inspect ALL local repos"
    );
    println!("  {YELLOW}[D]{RESET}    Offload           Backup + verify + deletion gate + remove local copy");
    println!("  {CYAN}[E]{RESET}    Edit Project      Edit name, app name, description, visibility & verified GitHub URL");
    println!("  {MAGENTA}[G]{RESET}    GitHub Account    View `gh` status, login, logout & run `pgh doctor`");
    println!("  {CYAN}[I]{RESET}    Import JSON       Import projects from projects_registry.json (read-only)");
    println!("  {CYAN}[N]{RESET}    Add Folder        Register a new local Git folder");
    println!("  {MAGENTA}[P]{RESET}    Main / Archived   Switch between Main and Archived/Upstream lists");
    println!("  {GREEN}[H]{RESET}    Help              Show this colorful command guide");
    println!("  {DIM}[Q]{RESET}    Quit              Exit launcher");

    println!("\n{CYAN}{BOLD}WORKSPACE & PROJECTS{RESET}");
    println!("  {CYAN}pgh{RESET}                            Open this interactive menu");
    println!("  {CYAN}pgh gui{RESET}                        Launch the ProGit Desktop GUI window");
    println!("  {CYAN}pgh import-registry <file>{RESET}     Import projects_registry.json (handles UTF-8 BOM)");
    println!("  {CYAN}pgh workspace scan{RESET}             Detect new unregistered folders");
    println!(
        "  {CYAN}pgh bring-local <project>{RESET}      Clone + restore encrypted ignored files"
    );
    println!("  {CYAN}pgh offload <project>{RESET}          Verify & safely remove local copy");
    println!("  {CYAN}pgh project add/list/info/remove{RESET}  Manage individual projects");

    println!("\n{MAGENTA}{BOLD}GIT & GITHUB{RESET}");
    println!("  {MAGENTA}pgh sync <project> --push{RESET}      Push safely (no force) & verify remote HEAD");
    println!(
        "  {MAGENTA}pgh github status/login/logout{RESET} Manage official `gh` CLI authentication"
    );
    println!("  {MAGENTA}pgh git version{RESET}                Inspect installed Git & Git LFS");

    println!("\n{YELLOW}{BOLD}ENCRYPTED VAULT & BACKUP (.progit/){RESET}");
    println!("  {YELLOW}pgh ignored scan <project>{RESET}     Preview Important vs Regenerable ignored files");
    println!("  {YELLOW}pgh vault init <project>{RESET}       Create XChaCha20-Poly1305 vault + 24-word phrase");
    println!("  {YELLOW}pgh backup <project>{RESET}           Encrypt important ignored files into .progit/");
    println!("  {YELLOW}pgh vault verify <project>{RESET}     Verify AEAD tags & SHA-256 digests");
    println!("  {YELLOW}pgh restore <project> --recovery{RESET} Restore using your 24-word BIP-39 phrase");
    println!(
        "  {YELLOW}pgh vault rotate-passphrase{RESET}    Change passphrase without losing recovery"
    );

    println!("\n{GREEN}{BOLD}SETUP & MAINTENANCE{RESET}");
    println!(
        "  {GREEN}pgh init{RESET}                       Create config.toml & SQLite DB (schema v4)"
    );
    println!(
        "  {GREEN}pgh doctor{RESET}                     Check Git, gh, config, DB & permissions"
    );
    println!("  {GREEN}pgh update{RESET}                     Check, verify SHA-256 & update pgh");
    println!("  {GREEN}pgh guide [topic]{RESET}              Full terminal handbook");
}

fn render_progress_bar(done: usize, total: usize, width: usize) -> String {
    if total == 0 {
        return "░".repeat(width);
    }
    let filled = (done.saturating_mul(width)) / total;
    let empty = width.saturating_sub(filled);
    format!("{}{}", "█".repeat(filled), "░".repeat(empty))
}

fn run_backup_check_interactive(paths: &AppPaths, ordered: &[ProjectRecord]) {
    const RESET: &str = "\x1b[0m";
    const BOLD: &str = "\x1b[1m";
    const CYAN: &str = "\x1b[96m";
    const GREEN: &str = "\x1b[92m";
    const YELLOW: &str = "\x1b[93m";
    const RED: &str = "\x1b[91m";
    const WHITE: &str = "\x1b[97m";
    const DIM: &str = "\x1b[90m";

    let Ok((config, db)) = open_cfg_and_db(paths) else {
        println!("{RED}Could not open ProGit database.{RESET}");
        return;
    };

    print!(
        "\n{CYAN}{BOLD}Backup & Push (.progit/ -> hidden {VAULT_GIT_REF}){RESET}\nEnter a repo number (1..{}) for one, or {GREEN}{BOLD}0{RESET} to AUTOMATICALLY init, encrypt & push ALL PRIVATE repos: ",
        ordered.len()
    );
    let _ = io::stdout().flush();
    let mut input = String::new();
    if io::stdin().read_line(&mut input).is_err() {
        return;
    }
    let raw = input.trim();
    if raw.is_empty() {
        return;
    }

    let targets: Vec<&ProjectRecord> = if raw == "0" {
        ordered.iter().collect()
    } else if let Ok(n) = raw.parse::<usize>() {
        match ordered.get(n.saturating_sub(1)) {
            Some(p) => vec![p],
            None => {
                println!("{YELLOW}Invalid project number.{RESET}");
                return;
            }
        }
    } else {
        println!("{YELLOW}Enter a project number or 0.{RESET}");
        return;
    };

    if targets.is_empty() {
        println!("{YELLOW}No projects found to check.{RESET}");
        return;
    }

    let git = GitCli::new(config.git.binary_path);
    let gh = GhCli::new(config.github.gh_binary_path.clone());
    let gh_exe_opt = gh.discover();
    let mut ok_count = 0usize;
    let mut missing_vault = 0usize;
    let mut warn_count = 0usize;
    let mut cached_pass: Option<SecretString> = None;

    let total_targets = targets.len();
    println!(
        "\n{CYAN}{BOLD}=== Auto-Syncing {total_targets} project(s) -> hidden {VAULT_GIT_REF} ==={RESET}"
    );
    println!(
        "{DIM}Tip: Only encrypted .progit/ data is pushed to GitHub. Keep your passphrase offline.{RESET}\n"
    );
    for (step, p) in targets.iter().enumerate() {
        let t_start = std::time::Instant::now();
        let pct = ((step + 1) * 100) / total_targets.max(1);
        let bar = render_progress_bar(step + 1, total_targets, 20);
        print!(
            "\r{CYAN}[{bar}]{RESET} {WHITE}{:>2}/{total_targets}{RESET} {DIM}({pct:>3}%){RESET} Checking {:<22}...",
            step + 1,
            short_name(&p.name, 22)
        );
        let _ = io::stdout().flush();
        let dir = Path::new(&p.local_path);
        if !dir.is_dir() {
            // Cloud-only repo: check hidden `refs/progit/vault` first, then legacy `.progit/` on default branch.
            let has_hidden = p
                .remote_url
                .as_deref()
                .map(|u| git.remote_has_vault_ref(u, VAULT_GIT_REF))
                .unwrap_or(false);
            if has_hidden {
                let _ = db.record_project_backup(&p.id, &utc_now_rfc3339());
                ok_count += 1;
                println!(
                    "  {DIM}[{:>2}/{total_targets}]{RESET} {GREEN}{BOLD}[REF:OK]{RESET}   {:<22} {DIM}hidden {VAULT_GIT_REF} found on GitHub{RESET}",
                    step + 1,
                    short_name(&p.name, 22)
                );
                continue;
            }
            let slug = p
                .remote_url
                .as_deref()
                .and_then(parse_github_repo_slug)
                .map(|(o, r)| format!("{o}/{r}"));
            match (gh_exe_opt.as_deref(), slug) {
                (Some(gh_exe), Some(slug)) => {
                    let api_path = format!("repos/{slug}/contents/.progit");
                    let exe = gh_exe.to_string_lossy();
                    if let Ok(out) = run_command(&exe, &["api", &api_path, "--silent"]) {
                        if out.success() {
                            let _ = db.record_project_backup(&p.id, &utc_now_rfc3339());
                            ok_count += 1;
                            println!(
                                "  {DIM}[{:>2}/{total_targets}]{RESET} {GREEN}{BOLD}[GH:OK]{RESET}    {:<22} {DIM}.progit/ found on GitHub ({slug}){RESET}",
                                step + 1,
                                short_name(&p.name, 22)
                            );
                            continue;
                        }
                    }

                    // Safety: skip PUBLIC repos unless user types exact full word `yes`.
                    let is_public = p
                        .visibility
                        .as_deref()
                        .is_some_and(|v| v.eq_ignore_ascii_case("public"));
                    if is_public {
                        print!(
                            "  {DIM}[{:>2}/{total_targets}]{RESET} {YELLOW}{BOLD}[PUBLIC]{RESET}   {:<22} Type {BOLD}yes{RESET} (not y) to auto-init & push hidden {VAULT_GIT_REF}: ",
                            step + 1,
                            short_name(&p.name, 22)
                        );
                        let _ = io::stdout().flush();
                        let mut ans = String::new();
                        let _ = io::stdin().read_line(&mut ans);
                        if !ans.trim().eq_ignore_ascii_case("yes") {
                            println!("    {DIM}Skipped public repo '{}'.{RESET}", p.name);
                            continue;
                        }
                    }

                    let Some(remote_url) = p.remote_url.as_deref() else {
                        warn_count += 1;
                        println!(
                            "  {DIM}[{:>2}/{total_targets}]{RESET} {YELLOW}[SKIP]{RESET}     {:<22} {DIM}no remote URL configured{RESET}",
                            step + 1,
                            short_name(&p.name, 22)
                        );
                        continue;
                    };

                    // Ensure we have a valid passphrase (asked ONCE; Enter auto-generates strong 24-word key).
                    let pass = match cached_pass {
                        Some(ref s) => s.clone(),
                        None => match prompt_or_autogenerate_batch_passphrase() {
                            Ok(s) => {
                                cached_pass = Some(s.clone());
                                s
                            }
                            Err(e) => {
                                println!("{RED}{e}. Stopping batch.{RESET}");
                                return;
                            }
                        },
                    };

                    // Fast metadata-only clone (skips downloading repo files — 10x faster!).
                    let Ok(tmp) = tempfile::tempdir() else {
                        warn_count += 1;
                        continue;
                    };
                    let tmp_repo = tmp.path().join("repo");
                    let tmp_repo_s = tmp_repo.to_string_lossy().into_owned();
                    let clone_out = git.run(&[
                        "clone",
                        "--depth",
                        "1",
                        "--no-checkout",
                        "--filter=blob:none",
                        remote_url,
                        &tmp_repo_s,
                    ]);
                    if !clone_out.map(|o| o.success()).unwrap_or(false) {
                        warn_count += 1;
                        println!(
                            "\r{CYAN}[{bar}]{RESET} {WHITE}{:>2}/{total_targets}{RESET} {RED}[CLONE ERR]{RESET} {:<22} {DIM}could not clone {slug}{RESET}",
                            step + 1,
                            short_name(&p.name, 22)
                        );
                        continue;
                    }

                    let cloud_vault = Vault::at_project(&tmp_repo);
                    match cloud_vault.init(&pass, None) {
                        Ok((_, rec)) => {
                            use secrecy::ExposeSecret;
                            match git.push_vault_ref(
                                &tmp_repo,
                                "origin",
                                VAULT_GIT_REF,
                                "chore(progit): initialize hidden encrypted vault",
                            ) {
                                Ok(_) => {
                                    let _ = db.record_project_backup(&p.id, &utc_now_rfc3339());
                                    ok_count += 1;
                                    let secs = t_start.elapsed().as_secs_f32();
                                    println!(
                                        "\r{CYAN}[{bar}]{RESET} {WHITE}{:>2}/{total_targets}{RESET} {GREEN}{BOLD}[PUSHED]{RESET}   {:<22} {DIM}({secs:.1}s){RESET}",
                                        step + 1,
                                        short_name(&p.name, 22)
                                    );
                                    println!(
                                        "    {DIM}Emergency recovery key:{RESET} {CYAN}{}{RESET}",
                                        rec.expose_secret()
                                    );
                                }
                                Err(e) => {
                                    warn_count += 1;
                                    println!(
                                        "\r{CYAN}[{bar}]{RESET} {WHITE}{:>2}/{total_targets}{RESET} {RED}[PUSH ERR]{RESET} {:<22} {DIM}{e}{RESET}",
                                        step + 1,
                                        short_name(&p.name, 22)
                                    );
                                }
                            }
                        }
                        Err(e) => {
                            warn_count += 1;
                            println!(
                                "\r{CYAN}[{bar}]{RESET} {WHITE}{:>2}/{total_targets}{RESET} {RED}[INIT ERR]{RESET} {:<22} {DIM}{e}{RESET}",
                                step + 1,
                                short_name(&p.name, 22)
                            );
                        }
                    }
                    // `tmp` drops here and removes the temporary clone automatically!
                }
                _ => {
                    warn_count += 1;
                    println!(
                        "  {DIM}[{:>2}/{total_targets}]{RESET} {YELLOW}[CLOUD]{RESET}    {:<22} {DIM}gh unavailable or no GitHub URL{RESET}",
                        step + 1,
                        short_name(&p.name, 22)
                    );
                }
            }
            continue;
        }

        let is_public = p
            .visibility
            .as_deref()
            .is_some_and(|v| v.eq_ignore_ascii_case("public"));

        // Safety: never auto-backup/push `.progit/` on PUBLIC repos without explicit full word `yes`.
        if is_public {
            print!(
                "  {YELLOW}{BOLD}[PUBLIC]{RESET}   {:<22} Public repo! Type {BOLD}yes{RESET} (not y) to backup & push .progit/: ",
                short_name(&p.name, 22)
            );
            let _ = io::stdout().flush();
            let mut ans = String::new();
            let _ = io::stdin().read_line(&mut ans);
            if !ans.trim().eq_ignore_ascii_case("yes") {
                println!(
                    "    {DIM}Skipped public repo '{}' (private repos are backed up by default).{RESET}",
                    p.name
                );
                continue;
            }
        }

        let vault = Vault::at_project(dir);
        let ignored = git.list_ignored_files(dir).unwrap_or_default();
        let important: Vec<String> = ignored
            .into_iter()
            .filter(|f| classify_ignored_path(f).class == IgnoredClass::Important)
            .collect();

        if important.is_empty() && !vault.header_path().exists() {
            println!(
                "  {GREEN}[CLEAN]{RESET}    {:<22} {DIM}0 important ignored files found — no .progit/ needed{RESET}",
                short_name(&p.name, 22)
            );
            ok_count += 1;
            continue;
        }

        if !vault.header_path().exists() {
            print!(
                "  {RED}{BOLD}[NO VAULT]{RESET} {:<22} ({} important ignored file(s)). Init .progit/ vault now? [y/N]: ",
                short_name(&p.name, 22),
                important.len()
            );
            let _ = io::stdout().flush();
            let mut ans = String::new();
            let _ = io::stdin().read_line(&mut ans);
            if !matches!(ans.trim().to_ascii_lowercase().as_str(), "y" | "yes") {
                missing_vault += 1;
                continue;
            }
            let pass = match cached_pass {
                Some(ref s) => s.clone(),
                None => match read_secret_prompt(
                    "PROGIT_VAULT_PASSPHRASE",
                    &format!("New strong vault passphrase for '{}' (min 8 chars)", p.name),
                ) {
                    Ok(s) => {
                        use secrecy::ExposeSecret;
                        if s.expose_secret().chars().count() < 8 {
                            warn_count += 1;
                            println!(
                                "    {RED}Passphrase too short (min 8 chars). Skipping '{}'.{RESET}",
                                p.name
                            );
                            continue;
                        }
                        cached_pass = Some(s.clone());
                        s
                    }
                    Err(_) => {
                        warn_count += 1;
                        println!(
                            "    {YELLOW}Empty passphrase — skipped '{}'.{RESET}",
                            p.name
                        );
                        continue;
                    }
                },
            };
            match vault.init(&pass, None) {
                Ok((_, recovery_phrase)) => {
                    use secrecy::ExposeSecret;
                    println!(
                        "    {YELLOW}{BOLD}SAVE THIS 24-WORD RECOVERY PHRASE OFFLINE (shown once):{RESET}\n    {CYAN}{}{RESET}",
                        recovery_phrase.expose_secret()
                    );
                }
                Err(e) => {
                    warn_count += 1;
                    println!("    {RED}Init failed: {e}{RESET}");
                    continue;
                }
            }
        }

        // Try unlocking with cached passphrase (asked once for the batch).
        let pass = match cached_pass {
            Some(ref s) => s.clone(),
            None => match read_secret_prompt(
                "PROGIT_VAULT_PASSPHRASE",
                &format!("Vault passphrase for '{}' (reused for batch)", p.name),
            ) {
                Ok(s) => {
                    cached_pass = Some(s.clone());
                    s
                }
                Err(_) => {
                    warn_count += 1;
                    println!(
                        "  {YELLOW}[SKIPPED]{RESET}  {:<22} {DIM}no passphrase provided{RESET}",
                        short_name(&p.name, 22)
                    );
                    continue;
                }
            },
        };

        let (_, vk) = match vault.unlock_with_passphrase(&pass) {
            Ok(pair) => pair,
            Err(_) => {
                // Allow a different passphrase for this specific repo.
                match read_secret_prompt(
                    "PROGIT_VAULT_PASSPHRASE_RETRY",
                    &format!(
                        "Passphrase didn't match '{}'; enter repo passphrase",
                        p.name
                    ),
                ) {
                    Ok(retry) => match vault.unlock_with_passphrase(&retry) {
                        Ok(pair) => pair,
                        Err(e) => {
                            warn_count += 1;
                            println!(
                                "  {RED}[BAD PASS]{RESET} {:<22} {DIM}{e}{RESET}",
                                short_name(&p.name, 22)
                            );
                            continue;
                        }
                    },
                    Err(_) => {
                        warn_count += 1;
                        continue;
                    }
                }
            }
        };

        if !important.is_empty() {
            let head = git.inspect_repo(dir).ok().and_then(|s| s.head_oid);
            match create_backup(&vault, &vk, head, &important, DEFAULT_CHUNK_SIZE_BYTES) {
                Ok(b) => {
                    let vr = verify_backup(&vault, &vk, &b.backup_id);
                    if vr.ok {
                        let _ = db.record_project_backup(&p.id, &utc_now_rfc3339());
                        // Push ONLY `.progit/` onto hidden ref `refs/progit/vault` (keeps `main` clean!).
                        let push_note = match git.push_vault_ref(
                            dir,
                            "origin",
                            VAULT_GIT_REF,
                            "chore(progit): update encrypted .progit/ vault",
                        ) {
                            Ok(_) => format!("encrypted, verified & pushed to {VAULT_GIT_REF}"),
                            Err(e) => format!("encrypted & verified (push pending: {e})"),
                        };
                        ok_count += 1;
                        println!(
                            "  {GREEN}{BOLD}[SYNCED]{RESET}   {:<22} {DIM}{} file(s) {push_note}{RESET}",
                            short_name(&p.name, 22),
                            b.file_count
                        );
                    } else {
                        warn_count += 1;
                        println!(
                            "  {RED}[TAMPER]{RESET}   {:<22} {DIM}{}{RESET}",
                            short_name(&p.name, 22),
                            vr.errors.join("; ")
                        );
                    }
                }
                Err(e) => {
                    warn_count += 1;
                    println!(
                        "  {RED}[ERROR]{RESET}    {:<22} {DIM}{e}{RESET}",
                        short_name(&p.name, 22)
                    );
                }
            }
        } else if let Some(last) = vault.list_manifests().last() {
            let vr = verify_backup(&vault, &vk, last);
            if vr.ok {
                ok_count += 1;
                println!(
                    "  {GREEN}{BOLD}[OK]{RESET}       {:<22} {DIM}vault verified ({} files){RESET}",
                    short_name(&p.name, 22),
                    vr.files_checked
                );
            } else {
                warn_count += 1;
                println!(
                    "  {RED}[FAIL]{RESET}     {:<22} {DIM}{}{RESET}",
                    short_name(&p.name, 22),
                    vr.errors.join("; ")
                );
            }
        } else {
            ok_count += 1;
            println!(
                "  {GREEN}[OK]{RESET}       {:<22} {DIM}vault initialized, no ignored secrets{RESET}",
                short_name(&p.name, 22)
            );
        }
    }

    println!(
        "\n{BOLD}Summary:{RESET} {GREEN}{ok_count} OK{RESET} | {RED}{missing_vault} Missing .progit/{RESET} | {YELLOW}{warn_count} Warnings{RESET}"
    );
}

fn run_git_sync_interactive(paths: &AppPaths, ordered: &[ProjectRecord]) {
    const RESET: &str = "\x1b[0m";
    const BOLD: &str = "\x1b[1m";
    const CYAN: &str = "\x1b[96m";
    const GREEN: &str = "\x1b[92m";
    const YELLOW: &str = "\x1b[93m";
    const RED: &str = "\x1b[91m";
    const DIM: &str = "\x1b[90m";

    let Ok((config, _db)) = open_cfg_and_db(paths) else {
        println!("{RED}Could not open ProGit config.{RESET}");
        return;
    };

    print!(
        "\n{CYAN}{BOLD}Git Sync Check{RESET}\nEnter project # for one, or {GREEN}{BOLD}0{RESET} to inspect ALL local repos: "
    );
    let _ = io::stdout().flush();
    let mut input = String::new();
    if io::stdin().read_line(&mut input).is_err() {
        return;
    }
    let raw = input.trim();
    if raw.is_empty() {
        return;
    }

    let targets: Vec<&ProjectRecord> = if raw == "0" {
        ordered
            .iter()
            .filter(|p| Path::new(&p.local_path).is_dir())
            .collect()
    } else if let Ok(n) = raw.parse::<usize>() {
        match ordered.get(n.saturating_sub(1)) {
            Some(p) if Path::new(&p.local_path).is_dir() => vec![p],
            _ => {
                println!("{YELLOW}Invalid or CLOUD-only project.{RESET}");
                return;
            }
        }
    } else {
        return;
    };

    let git = GitCli::new(config.git.binary_path);
    println!(
        "\n{CYAN}{BOLD}=== Git Status for {} local repo(s) ==={RESET}",
        targets.len()
    );
    for p in targets {
        let dir = Path::new(&p.local_path);
        match git.inspect_repo(dir) {
            Ok(st) => {
                let branch = st.branch.as_deref().unwrap_or("-");
                if !st.is_dirty && st.ahead == 0 && st.behind == 0 {
                    println!(
                        "  {GREEN}{BOLD}[SYNCED]{RESET}   {:<22} {DIM}{branch} (clean){RESET}",
                        short_name(&p.name, 22)
                    );
                } else {
                    println!(
                        "  {YELLOW}{BOLD}[CHANGES]{RESET}  {:<22} {DIM}{branch} dirty={} ahead={} behind={}{RESET}",
                        short_name(&p.name, 22),
                        st.is_dirty,
                        st.ahead,
                        st.behind
                    );
                }
            }
            Err(e) => {
                println!(
                    "  {RED}[NO GIT]{RESET}   {:<22} {DIM}{e}{RESET}",
                    short_name(&p.name, 22)
                );
            }
        }
    }
}

fn show_security_keys_menu(paths: &AppPaths, ordered: &[ProjectRecord]) {
    const RESET: &str = "\x1b[0m";
    const BOLD: &str = "\x1b[1m";
    const CYAN: &str = "\x1b[96m";
    const GREEN: &str = "\x1b[92m";
    const YELLOW: &str = "\x1b[93m";
    const RED: &str = "\x1b[91m";
    const DIM: &str = "\x1b[90m";

    loop {
        print!("\x1b[2J\x1b[H");
        println!(
            "{YELLOW}{BOLD}=================================================================================================={RESET}"
        );
        println!("  {BOLD}SECURITY, VAULTS & RECOVERY KEYS{RESET}");
        println!(
            "{YELLOW}{BOLD}=================================================================================================={RESET}"
        );
        println!(
            "  Cipher: {GREEN}XChaCha20-Poly1305 (192-bit nonce) + Argon2id + 24-word BIP-39 recovery{RESET}"
        );
        println!(
            "  Remote: {CYAN}{VAULT_GIT_REF}{RESET} {DIM}(hidden from main branch & GitHub Branches tab){RESET}"
        );
        println!("  Config: {DIM}{}{RESET}", display_path(&paths.config_file));
        println!(
            "  DB:     {DIM}{}{RESET}",
            display_path(&paths.database_file)
        );
        println!("\n  {BOLD}Local Repositories & Vault Status:{RESET}");
        for (i, p) in ordered.iter().enumerate() {
            let d = Path::new(&p.local_path);
            if !d.is_dir() {
                continue;
            }
            let (bk_col, bk_tag) = local_backup_badge(p);
            let last = p.last_backup_at.as_deref().unwrap_or("never");
            println!(
                "   {i_num:>2}. {bk_col}{bk_tag}{RESET} {:<20} {DIM}{} (last: {last}){RESET}",
                short_name(&p.name, 20),
                display_path(&d.join(".progit")),
                i_num = i + 1
            );
        }

        println!(
            "\n  {DIM}Note: Passphrases and 24-word recovery phrases are NEVER written to disk or DB.{RESET}"
        );
        println!(
            "{YELLOW}--------------------------------------------------------------------------------------------------{RESET}"
        );
        println!(
            "  {GREEN}[1]{RESET} Verify Passphrase & Backup   {CYAN}[2]{RESET} Verify Recovery Phrase   {YELLOW}[3]{RESET} Rotate Passphrase   {RED}[4]{RESET} Re-init Vault   {DIM}[B] Back{RESET}"
        );
        print!("\nEnter choice: ");
        let _ = io::stdout().flush();

        let mut choice = String::new();
        if io::stdin().read_line(&mut choice).is_err() {
            break;
        }
        match choice.trim().to_ascii_lowercase().as_str() {
            "b" | "q" => break,
            "1" | "2" | "3" | "4" => {
                let mode = choice.trim().to_string();
                print!("Enter local project # from the list above: ");
                let _ = io::stdout().flush();
                let mut num_s = String::new();
                if io::stdin().read_line(&mut num_s).is_err() {
                    continue;
                }
                let Some(proj) = num_s
                    .trim()
                    .parse::<usize>()
                    .ok()
                    .and_then(|n| ordered.get(n.saturating_sub(1)))
                else {
                    println!("{YELLOW}Invalid project number.{RESET}");
                    pause_enter();
                    continue;
                };
                let dir = Path::new(&proj.local_path);
                if !dir.is_dir() {
                    println!("{YELLOW}'{}' is not local on disk.{RESET}", proj.name);
                    pause_enter();
                    continue;
                }
                let vault = Vault::at_project(dir);
                match mode.as_str() {
                    "1" => {
                        if let Ok(pass) =
                            read_secret_prompt("PROGIT_VAULT_PASSPHRASE", "Enter vault passphrase")
                        {
                            match vault.unlock_with_passphrase(&pass) {
                                Ok((_, vk)) => {
                                    if let Some(last) = vault.list_manifests().last() {
                                        let vr = verify_backup(&vault, &vk, last);
                                        if vr.ok {
                                            println!("{GREEN}[OK]{RESET} Passphrase valid & backup verified ({} files, {} chunks).", vr.files_checked, vr.chunks_checked);
                                        } else {
                                            println!("{RED}[FAIL]{RESET} {}", vr.errors.join("; "));
                                        }
                                    } else {
                                        println!("{GREEN}[OK]{RESET} Passphrase valid (no backup manifests yet).");
                                    }
                                }
                                Err(e) => println!("{RED}[INVALID]{RESET} {e}"),
                            }
                        }
                    }
                    "2" => {
                        if let Ok(phrase) = read_secret_prompt(
                            "PROGIT_RECOVERY_PHRASE",
                            "Enter 24-word recovery phrase",
                        ) {
                            use secrecy::ExposeSecret;
                            match vault.unlock_with_recovery(phrase.expose_secret()) {
                                Ok(_) => println!("{GREEN}[OK]{RESET} Recovery phrase successfully unlocked '{}'.", proj.name),
                                Err(e) => println!("{RED}[INVALID]{RESET} {e}"),
                            }
                        }
                    }
                    "3" => {
                        let cur =
                            read_secret_prompt("PROGIT_VAULT_PASSPHRASE", "Current passphrase");
                        let next = read_secret_prompt(
                            "PROGIT_NEW_PASSPHRASE",
                            "New passphrase (min 8 chars)",
                        );
                        if let (Ok(c), Ok(n)) = (cur, next) {
                            use secrecy::ExposeSecret;
                            if n.expose_secret().chars().count() < 8 {
                                println!(
                                    "{RED}New passphrase must be at least 8 characters.{RESET}"
                                );
                            } else {
                                match vault.rotate_passphrase(&c, &n, None) {
                                    Ok(_) => println!("{GREEN}[OK]{RESET} Passphrase rotated (recovery phrase unchanged)."),
                                    Err(e) => println!("{RED}[FAIL]{RESET} {e}"),
                                }
                            }
                        }
                    }
                    "4" => {
                        let vdir = dir.join(".progit");
                        print!(
                            "{RED}{BOLD}Re-initialize vault at {}?{RESET} Existing local .progit/ will be replaced. Type {BOLD}yes{RESET}: ",
                            display_path(&vdir)
                        );
                        let _ = io::stdout().flush();
                        let mut confirm = String::new();
                        let _ = io::stdin().read_line(&mut confirm);
                        if !confirm.trim().eq_ignore_ascii_case("yes") {
                            println!("Cancelled.");
                        } else if let Ok(pass) = read_secret_prompt(
                            "PROGIT_VAULT_PASSPHRASE",
                            "New strong passphrase (min 8 chars)",
                        ) {
                            use secrecy::ExposeSecret;
                            if pass.expose_secret().chars().count() < 8 {
                                println!("{RED}Passphrase must be at least 8 characters.{RESET}");
                            } else {
                                let _ = std::fs::remove_dir_all(&vdir);
                                match vault.init(&pass, None) {
                                    Ok((_, rec)) => println!(
                                        "{GREEN}[OK]{RESET} Vault re-initialized.\n{YELLOW}{BOLD}SAVE THIS 24-WORD RECOVERY PHRASE OFFLINE (shown once):{RESET}\n{CYAN}{}{RESET}",
                                        rec.expose_secret()
                                    ),
                                    Err(e) => println!("{RED}[FAIL]{RESET} {e}"),
                                }
                            }
                        }
                    }
                    _ => {}
                }
                pause_enter();
            }
            _ => {}
        }
    }
}

fn show_workspace_key_menu(paths: &AppPaths) {
    const RESET: &str = "\x1b[0m";
    const BOLD: &str = "\x1b[1m";
    const CYAN: &str = "\x1b[96m";
    const GREEN: &str = "\x1b[92m";
    const YELLOW: &str = "\x1b[93m";
    const DIM: &str = "\x1b[90m";

    print!("\x1b[2J\x1b[H");
    println!(
        "{CYAN}{BOLD}=================================================================================================={RESET}"
    );
    println!("  {BOLD}ZERO-ACCOUNT 64-CHARACTER WORKSPACE KEY (CROSS-DEVICE SYNC){RESET}");
    println!(
        "{CYAN}{BOLD}=================================================================================================={RESET}"
    );
    println!("  {DIM}Syncs your encrypted project list (workspace.pgw) to your PRIVATE `progit-workspace` repo.{RESET}");
    println!("  {DIM}Zero email/password/account. Zero ProGit servers. Works in CLI, GUI & any new PC.{RESET}\n");
    println!(
        "  {GREEN}[1]{RESET} Generate new 64-char key & sync now\n  {CYAN}[2]{RESET} Sync workspace to GitHub (paste existing key)\n  {YELLOW}[3]{RESET} Login / pull workspace from GitHub (paste 64-char key)\n  {DIM}[B] Back{RESET}"
    );
    print!("\nEnter choice: ");
    let _ = io::stdout().flush();
    let mut choice = String::new();
    if io::stdin().read_line(&mut choice).is_err() {
        return;
    }
    match choice.trim().to_ascii_lowercase().as_str() {
        "1" => {
            let _ = crate::workspace_key_cmds::cmd_key_generate(paths, true, false);
            pause_enter();
        }
        "2" => {
            let _ = crate::workspace_key_cmds::cmd_key_sync(paths, false);
            pause_enter();
        }
        "3" => {
            let _ = crate::workspace_key_cmds::cmd_key_login(paths, false);
            pause_enter();
        }
        _ => {}
    }
}
