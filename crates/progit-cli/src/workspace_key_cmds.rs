//! Zero-account 64-character Workspace Key commands:
//! - `pgh key generate [--sync]`
//! - `pgh key sync`
//! - `pgh key login`
//!
//! Stores ONLY an encrypted `workspace.pgw` snapshot inside the user's own
//! PRIVATE `<github-user>/progit-workspace` repository. Never stores plaintext
//! keys, passphrases, recovery phrases, or GitHub tokens anywhere on disk or GitHub.

use std::io::{self, Write};
use std::path::PathBuf;

use anyhow::{bail, Context, Result};
use secrecy::{ExposeSecret, SecretString};
use serde::{Deserialize, Serialize};

use progit_config::{load_or_default, save_atomic, Config};
use progit_core::platform::run_command;
use progit_core::time::utc_now_rfc3339;
use progit_core::{AppPaths, ExitCode};
use progit_git::GitCli;
use progit_github::{GhCli, GhHealthState};
use progit_security::{
    decrypt_workspace_snapshot, encrypt_workspace_snapshot, generate_workspace_key,
    validate_workspace_key,
};
use progit_storage::{Database, LocationState, NewProject, ProjectGroup};

/// Private GitHub repository name used for encrypted workspace snapshots.
pub const WORKSPACE_SYNC_REPO_NAME: &str = "progit-workspace";
/// Encrypted snapshot filename inside the private sync repo.
pub const WORKSPACE_SNAPSHOT_FILE: &str = "workspace.pgw";

#[derive(Debug, Serialize, Deserialize)]
struct WorkspaceProjectItem {
    name: String,
    local_path: String,
    remote_url: Option<String>,
    default_branch: Option<String>,
    app_name: Option<String>,
    description: Option<String>,
    visibility: Option<String>,
    project_group: String,
    last_backup_at: Option<String>,
}

#[derive(Debug, Serialize, Deserialize)]
struct WorkspaceSnapshotPayload {
    exported_at: String,
    workspace_roots: Vec<PathBuf>,
    projects: Vec<WorkspaceProjectItem>,
}

fn read_workspace_key_prompt(prompt: &str) -> Result<SecretString> {
    if let Ok(val) = std::env::var("PROGIT_WORKSPACE_KEY") {
        if !val.trim().is_empty() {
            return validate_workspace_key(&val).map_err(Into::into);
        }
    }
    print!("{prompt}: ");
    io::stdout().flush()?;
    let mut input = String::new();
    io::stdin().read_line(&mut input)?;
    validate_workspace_key(&input).map_err(Into::into)
}

fn authenticated_github_login(config: &Config) -> Result<(PathBuf, String)> {
    let gh = GhCli::new(config.github.gh_binary_path.clone());
    let diag = gh.diagnostics(&config.github.host);
    if diag.health_state != GhHealthState::InstalledWorking {
        bail!(
            "GitHub CLI (gh) is not authenticated ({:?}). Run `pgh github login` first.",
            diag.health_state
        );
    }
    let gh_exe = gh
        .discover()
        .ok_or_else(|| anyhow::anyhow!("gh executable not found"))?;
    let login = diag
        .profile
        .map(|p| p.login)
        .or_else(|| diag.accounts.first().cloned())
        .ok_or_else(|| anyhow::anyhow!("could not determine authenticated GitHub username"))?;
    Ok((gh_exe, login))
}

/// Export local projects + workspace roots, encrypt with `key`, and push `workspace.pgw`
/// to the user's PRIVATE `<github-user>/progit-workspace` repository.
pub fn sync_workspace_to_github(paths: &AppPaths, key: &SecretString) -> Result<(String, usize)> {
    let config = load_or_default(&paths.config_file).unwrap_or_else(|_| Config::default());
    let db_path = config
        .storage
        .database_path
        .clone()
        .unwrap_or_else(|| paths.database_file.clone());
    let db = Database::open(&db_path)?;
    let (gh_exe, login) = authenticated_github_login(&config)?;

    let projects = db.list_projects()?;
    let count = projects.len();
    let payload = WorkspaceSnapshotPayload {
        exported_at: utc_now_rfc3339(),
        workspace_roots: config.workspace.workspace_roots.clone(),
        projects: projects
            .into_iter()
            .map(|p| WorkspaceProjectItem {
                name: p.name,
                local_path: p.local_path,
                remote_url: p.remote_url,
                default_branch: p.default_branch,
                app_name: p.app_name,
                description: p.description,
                visibility: p.visibility,
                project_group: p.project_group.as_str().to_string(),
                last_backup_at: p.last_backup_at,
            })
            .collect(),
    };
    let json_bytes = serde_json::to_vec(&payload)?;
    let encrypted = encrypt_workspace_snapshot(key, &json_bytes, &login, None)?;

    let slug = format!("{login}/{WORKSPACE_SYNC_REPO_NAME}");
    let gh_s = gh_exe.to_string_lossy();
    let exists = run_command(&gh_s, &["repo", "view", &slug, "--json", "isPrivate"])
        .map(|o| o.success())
        .unwrap_or(false);

    if !exists {
        let create_out = run_command(
            &gh_s,
            &[
                "repo",
                "create",
                &slug,
                "--private",
                "--description",
                "Private encrypted ProGit workspace sync snapshot (zero plaintext)",
            ],
        )?;
        if !create_out.success() {
            bail!(
                "failed creating private repo '{slug}': {}",
                create_out.combined_trimmed()
            );
        }
    }

    let tmp = tempfile::tempdir()?;
    let repo_dir = tmp.path().join("ws");
    let repo_s = repo_dir.to_string_lossy().into_owned();
    let git = GitCli::new(config.git.binary_path);
    let url = format!("https://github.com/{slug}.git");

    let clone_out = git.run(&["clone", "--depth", "1", &url, &repo_s])?;
    if !clone_out.success() {
        std::fs::create_dir_all(&repo_dir)?;
        let _ = git.run(&["init", "-b", "main", &repo_s]);
        let _ = git.run(&["-C", &repo_s, "remote", "add", "origin", &url]);
    }

    let snap_path = repo_dir.join(WORKSPACE_SNAPSHOT_FILE);
    std::fs::write(&snap_path, &encrypted)?;
    let _ = std::fs::write(
        repo_dir.join("README.md"),
        "# ProGit Encrypted Workspace Sync\n\nThis **private** repository stores your client-side encrypted `workspace.pgw` snapshot (`XChaCha20-Poly1305` + `Argon2id`).\n\nDo not edit `workspace.pgw` manually.\n",
    );

    let add_out = git.run(&["-C", &repo_s, "add", WORKSPACE_SNAPSHOT_FILE, "README.md"])?;
    if !add_out.success() {
        bail!("git add failed: {}", add_out.combined_trimmed());
    }
    let _ = git.run(&[
        "-C",
        &repo_s,
        "commit",
        "-m",
        "chore(progit): update encrypted workspace snapshot",
    ]);
    let push_out = git.run(&["-C", &repo_s, "push", "-u", "origin", "HEAD"])?;
    if !push_out.success() {
        bail!("git push failed: {}", push_out.combined_trimmed());
    }

    Ok((slug, count))
}

/// Download `workspace.pgw` from the user's private `<github-user>/progit-workspace` repo,
/// decrypt it with `key`, and restore projects + workspace roots into local SQLite & config.
pub fn login_workspace_from_github(
    paths: &AppPaths,
    key: &SecretString,
) -> Result<(String, usize, usize)> {
    let mut config = load_or_default(&paths.config_file).unwrap_or_else(|_| Config::default());
    let db_path = config
        .storage
        .database_path
        .clone()
        .unwrap_or_else(|| paths.database_file.clone());
    let db = Database::open(&db_path)?;
    let (_gh_exe, login) = authenticated_github_login(&config)?;

    let slug = format!("{login}/{WORKSPACE_SYNC_REPO_NAME}");
    let url = format!("https://github.com/{slug}.git");
    let git = GitCli::new(config.git.binary_path.clone());

    let tmp = tempfile::tempdir()?;
    let repo_dir = tmp.path().join("ws");
    let repo_s = repo_dir.to_string_lossy().into_owned();
    let clone_out = git.run(&["clone", "--depth", "1", &url, &repo_s])?;
    if !clone_out.success() {
        bail!(
            "could not fetch private repo '{slug}' (make sure you ran `pgh key sync` on your main PC first): {}",
            clone_out.combined_trimmed()
        );
    }

    let snap_bytes = std::fs::read(repo_dir.join(WORKSPACE_SNAPSHOT_FILE))
        .context("workspace.pgw not found in progit-workspace repository")?;
    let plain = decrypt_workspace_snapshot(key, &snap_bytes, &login)?;
    let payload: WorkspaceSnapshotPayload =
        serde_json::from_slice(&plain).context("decrypted workspace payload is invalid JSON")?;

    for root in payload.workspace_roots {
        if !config.workspace.workspace_roots.iter().any(|r| r == &root) {
            config.workspace.workspace_roots.push(root);
        }
    }
    let _ = save_atomic(&paths.config_file, &config);

    let mut inserted = 0usize;
    let mut updated = 0usize;
    for item in payload.projects {
        let local_exists = std::path::Path::new(&item.local_path).is_dir();
        let loc = if local_exists {
            LocationState::Local
        } else {
            LocationState::Cloud
        };
        let group = if item.project_group.eq_ignore_ascii_case("archived") {
            ProjectGroup::Archived
        } else {
            ProjectGroup::Main
        };
        let (rec, was_inserted) = db.upsert_imported_project(&NewProject {
            name: item.name,
            local_path: item.local_path,
            remote_url: item.remote_url,
            default_branch: item.default_branch,
            app_name: item.app_name,
            description: item.description,
            visibility: item.visibility,
            project_group: group,
            location_state: loc,
        })?;
        if let Some(ref ts) = item.last_backup_at {
            let _ = db.record_project_backup(&rec.id, ts);
        }
        if was_inserted {
            inserted += 1;
        } else {
            updated += 1;
        }
    }

    Ok((slug, inserted, updated))
}

pub fn cmd_key_generate(paths: &AppPaths, sync_now: bool, json: bool) -> Result<ExitCode> {
    let key = generate_workspace_key();
    let sync_result = if sync_now {
        Some(sync_workspace_to_github(paths, &key)?)
    } else {
        None
    };

    if json {
        println!(
            "{}",
            serde_json::to_string_pretty(&serde_json::json!({
                "workspace_key": key.expose_secret(),
                "length": key.expose_secret().len(),
                "synced": sync_result.as_ref().map(|(s, c)| serde_json::json!({ "repo": s, "projects": c })),
            }))?
        );
    } else {
        println!("\n========================================================================");
        println!("  PROGIT 64-CHARACTER WORKSPACE KEY (384-bit CSPRNG)");
        println!("========================================================================");
        println!("\n  {}\n", key.expose_secret());
        println!("  Save this key offline! Paste it into the Desktop GUI or on any new PC");
        println!("  (with the same `gh` account logged in) using `pgh key login`.");
        println!("  (This key is NEVER written to disk, config.toml, or GitHub.)");
        if let Some((slug, count)) = sync_result {
            println!("\n  [SYNCED] Encrypted {count} project(s) to private repo '{slug}'.");
        } else {
            println!("\n  Next: run `pgh key sync` and paste this key to upload your workspace.");
        }
    }
    Ok(ExitCode::Success)
}

pub fn cmd_key_sync(paths: &AppPaths, json: bool) -> Result<ExitCode> {
    let key = read_workspace_key_prompt("Paste your 64-character Workspace Key")?;
    let (slug, count) = sync_workspace_to_github(paths, &key)?;
    if json {
        println!(
            "{}",
            serde_json::to_string_pretty(&serde_json::json!({
                "repo": slug,
                "projects_synced": count,
            }))?
        );
    } else {
        println!("[SYNCED] Encrypted {count} project(s) -> private repo '{slug}' ({WORKSPACE_SNAPSHOT_FILE}).");
    }
    Ok(ExitCode::Success)
}

pub fn cmd_key_login(paths: &AppPaths, json: bool) -> Result<ExitCode> {
    let key = read_workspace_key_prompt("Paste your 64-character Workspace Key")?;
    let (slug, inserted, updated) = login_workspace_from_github(paths, &key)?;
    if json {
        println!(
            "{}",
            serde_json::to_string_pretty(&serde_json::json!({
                "repo": slug,
                "inserted": inserted,
                "updated": updated,
            }))?
        );
    } else {
        println!(
            "[LOGGED IN] Synced workspace from private repo '{slug}' ({inserted} new, {updated} updated)."
        );
    }
    Ok(ExitCode::Success)
}
