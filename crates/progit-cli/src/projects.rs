//! Handlers for `pgh project add/list/info/remove` (Phase 2).

use std::io::{self, Write};
use std::path::{Path, PathBuf};

use anyhow::{bail, Result};
use serde::Serialize;

use progit_config::{load_or_default, Config};
use progit_core::{AppPaths, ExitCode};
use progit_git::{GitCli, RepoStatus};
use progit_storage::{Database, NewProject, ProjectRecord};

fn open_db(paths: &AppPaths) -> Result<(Config, Database)> {
    let config = load_or_default(&paths.config_file).unwrap_or_else(|_| Config::default());
    let db_path = config
        .storage
        .database_path
        .clone()
        .unwrap_or_else(|| paths.database_file.clone());
    let db = Database::open(&db_path)?;
    Ok((config, db))
}

fn canonicalize_dir(path: &Path) -> Result<PathBuf> {
    if !path.exists() {
        bail!("path '{}' does not exist", path.display());
    }
    if !path.is_dir() {
        bail!("path '{}' is not a directory", path.display());
    }
    let canon = std::fs::canonicalize(path)?;
    Ok(canon)
}

#[derive(Serialize)]
struct ProjectInfoOutput {
    project: ProjectRecord,
    git: Option<RepoStatus>,
    git_error: Option<String>,
    ignored_count: Option<usize>,
}

pub fn cmd_project_add(
    paths: &AppPaths,
    path_arg: Option<PathBuf>,
    name_arg: Option<String>,
    json: bool,
) -> Result<ExitCode> {
    let (config, db) = open_db(paths)?;
    let raw_path = match path_arg {
        Some(p) => p,
        None => std::env::current_dir()?,
    };
    let target = canonicalize_dir(&raw_path)?;

    let git = GitCli::new(config.git.binary_path);
    let repo_status = git.inspect_repo(&target)?;
    let repo_root =
        canonicalize_dir(&repo_status.root_path).unwrap_or(repo_status.root_path.clone());

    let default_name = repo_root
        .file_name()
        .map(|n| n.to_string_lossy().into_owned())
        .filter(|n| !n.is_empty())
        .unwrap_or_else(|| "project".to_string());
    let name = name_arg.unwrap_or(default_name);

    let record = db.add_project(&NewProject {
        name,
        local_path: repo_root.display().to_string(),
        remote_url: repo_status.primary_remote_url().map(str::to_string),
        default_branch: repo_status.branch.clone(),
        ..NewProject::default()
    })?;

    if json {
        println!("{}", serde_json::to_string_pretty(&record)?);
    } else {
        println!("Registered project '{}' ({})", record.name, record.id);
        println!("  Path:   {}", record.local_path);
        println!(
            "  Branch: {}",
            record
                .default_branch
                .as_deref()
                .unwrap_or("(detached/unborn)")
        );
        println!(
            "  Remote: {}",
            record.remote_url.as_deref().unwrap_or("(none)")
        );
    }

    Ok(ExitCode::Success)
}

pub fn cmd_project_list(paths: &AppPaths, json: bool) -> Result<ExitCode> {
    let (_config, db) = open_db(paths)?;
    let projects = db.list_projects()?;

    if json {
        println!("{}", serde_json::to_string_pretty(&projects)?);
    } else if projects.is_empty() {
        println!("No projects registered yet. Run `pgh project add [path]` to register one.");
    } else {
        for p in &projects {
            println!(
                "{:<20} {:<9} {:<12} {}",
                p.name,
                p.status.as_str(),
                p.default_branch.as_deref().unwrap_or("-"),
                p.local_path
            );
        }
        println!("\nTotal: {} project(s)", projects.len());
    }

    Ok(ExitCode::Success)
}

pub fn cmd_project_info(paths: &AppPaths, identifier: &str, json: bool) -> Result<ExitCode> {
    let (config, db) = open_db(paths)?;
    let project = resolve_project(&db, identifier)?;

    let git = GitCli::new(config.git.binary_path);
    let path = PathBuf::from(&project.local_path);

    let (git_status, git_error, ignored_count) = if path.is_dir() {
        match git.inspect_repo(&path) {
            Ok(status) => {
                let _ = db.update_project_git_info(
                    &project.id,
                    status.primary_remote_url(),
                    status.branch.as_deref(),
                );
                let ignored = git.list_ignored_files(&path).ok().map(|v| v.len());
                (Some(status), None, ignored)
            }
            Err(err) => (None, Some(err.to_string()), None),
        }
    } else {
        (
            None,
            Some("local directory does not exist on disk".to_string()),
            None,
        )
    };

    if json {
        let out = ProjectInfoOutput {
            project,
            git: git_status,
            git_error,
            ignored_count,
        };
        println!("{}", serde_json::to_string_pretty(&out)?);
    } else {
        println!("Project: {} ({})", project.name, project.id);
        println!("  Status: {}", project.status.as_str());
        println!("  Path:   {}", project.local_path);
        println!(
            "  Remote: {}",
            project.remote_url.as_deref().unwrap_or("(none)")
        );
        if let Some(ref st) = git_status {
            println!(
                "  Branch: {} (ahead {}, behind {})",
                st.branch.as_deref().unwrap_or(if st.detached_head {
                    "(detached)"
                } else {
                    "(unborn)"
                }),
                st.ahead,
                st.behind
            );
            println!(
                "  Tree:   {} (staged {}, unstaged {}, untracked {}, conflicts {})",
                if st.is_dirty { "dirty" } else { "clean" },
                st.staged_count,
                st.unstaged_count,
                st.untracked_count,
                st.conflict_count
            );
            println!("  LFS:    {}", if st.uses_lfs { "yes" } else { "no" });
            if let Some(count) = ignored_count {
                println!("  Ignored entries: {count}");
            }
        } else if let Some(ref err) = git_error {
            println!("  Git:    {err}");
        }
    }

    Ok(ExitCode::Success)
}

pub fn cmd_project_remove(
    paths: &AppPaths,
    identifier: &str,
    auto_yes: bool,
    json: bool,
) -> Result<ExitCode> {
    let (_config, db) = open_db(paths)?;
    let project = resolve_project(&db, identifier)?;

    if !auto_yes {
        println!(
            "Unregister project '{}' ({})? Local files will NOT be deleted.",
            project.name, project.local_path
        );
        print!("Proceed? [y/N]: ");
        io::stdout().flush()?;
        let mut line = String::new();
        io::stdin().read_line(&mut line)?;
        if !matches!(line.trim().to_ascii_lowercase().as_str(), "y" | "yes") {
            println!("Cancelled.");
            return Ok(ExitCode::Cancelled);
        }
    }

    let removed = db.remove_project(&project.id)?;
    if json {
        println!(
            "{}",
            serde_json::to_string_pretty(&serde_json::json!({
                "removed": removed,
                "id": project.id,
                "name": project.name,
                "local_files_deleted": false,
            }))?
        );
    } else {
        println!(
            "Unregistered project '{}' (local files untouched).",
            project.name
        );
    }

    Ok(ExitCode::Success)
}

fn resolve_project(db: &Database, identifier: &str) -> Result<ProjectRecord> {
    if let Some(found) = db.find_project(identifier)? {
        return Ok(found);
    }
    let as_path = Path::new(identifier);
    if as_path.exists() {
        if let Ok(canon) = std::fs::canonicalize(as_path) {
            if let Some(found) = db.find_project(&canon.display().to_string())? {
                return Ok(found);
            }
        }
    }
    bail!("project '{identifier}' is not registered in ProGit")
}
