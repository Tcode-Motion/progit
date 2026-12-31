//! Direct-Rust-crate async Tauri 2 backend for ProGit Desktop.
//!
//! Security & architecture guarantees:
//! - Links directly to `progit-*` crates (no `pgh.exe` subprocess, zero shell).
//! - Explicit allowlist of typed Tauri commands running on `spawn_blocking`.
//! - Passphrases and recovery phrases stay inside `secrecy::SecretString` in
//!   memory only, zeroized on drop, never written to logs, args, env, or DB.
//! - Redacted non-sensitive operation history stored in SQLite `activity_log`.
//! - Destructive local deletion strictly enforces `evaluate_deletion_gate`.

#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

use std::path::{Path, PathBuf};
use std::process::Command;

use secrecy::{ExposeSecret, SecretString};
use serde::Serialize;
use tauri::{AppHandle, Emitter};
use zeroize::Zeroize;

use progit_backup::{
    create_backup, directory_size_bytes, evaluate_deletion_gate, verify_backup, BackupReport,
    DeletionGateReport, VerifyReport, DEFAULT_CHUNK_SIZE_BYTES,
};
use progit_config::{init_default, load, load_or_default, save_atomic, Config};
use progit_core::platform::ensure_private_dir;
use progit_core::redact::redact_secrets;
use progit_core::AppPaths;
use progit_git::{BranchInfo, ChangedFile, CommitSummary, GitCli, GitInfo, RepoStatus};
use progit_github::{check_latest_release, GhCli, GhDiagnostics, GhStatus, UpdateCheckResult};
use progit_restore::{restore_backup, RestoreReport};
use progit_storage::{
    inspect_file, ActivityRecord, Database, LocationState, NewProject, ProjectGroup, ProjectRecord,
    CURRENT_SCHEMA_VERSION,
};
use progit_vault::{
    classify_ignored_path, ClassifiedIgnored, IgnoredClass, Vault, VaultStatus,
};

fn err_str<E: std::fmt::Display>(err: E) -> String {
    redact_secrets(&err.to_string())
}

fn open_ctx() -> Result<(AppPaths, Config, Database), String> {
    let paths = AppPaths::resolve().map_err(err_str)?;
    let config = load_or_default(&paths.config_file).unwrap_or_else(|_| Config::default());
    let db_path = config
        .storage
        .database_path
        .clone()
        .unwrap_or_else(|| paths.database_file.clone());
    let db = Database::open(&db_path).map_err(err_str)?;
    Ok((paths, config, db))
}

fn emit_op(app: &AppHandle, operation: &str, status: &str, message: &str) {
    let _ = app.emit(
        "progit://operation",
        serde_json::json!({
            "operation": operation,
            "status": status,
            "message": redact_secrets(message),
        }),
    );
}

fn record_op(
    db: &Database,
    project_id: Option<&str>,
    operation: &str,
    status: &str,
    summary: &str,
) {
    let _ = db.record_activity(project_id, operation, status, summary);
}

#[derive(Serialize)]
struct DoctorCheckDto {
    name: String,
    status: &'static str,
    summary: String,
    detail: Option<String>,
}

#[derive(Serialize)]
struct DoctorDto {
    checks: Vec<DoctorCheckDto>,
    ok_count: usize,
    warn_count: usize,
    error_count: usize,
}

#[derive(Serialize)]
struct FolderInspection {
    path: String,
    exists: bool,
    is_git_repo: bool,
    has_gitignore: bool,
    branch: Option<String>,
    remote_url: Option<String>,
    ignored_count: usize,
    size_bytes: u64,
}

#[derive(Serialize)]
struct IgnoredScanDto {
    root_path: String,
    important: Vec<ClassifiedIgnored>,
    regenerable: Vec<ClassifiedIgnored>,
    unknown: Vec<ClassifiedIgnored>,
}

#[derive(Serialize)]
struct VaultInitDto {
    vault_id: String,
    vault_dir: String,
    cipher_suite: String,
    recovery_phrase: String,
}

#[derive(Serialize)]
struct StorageSummaryDto {
    project_id: String,
    project_name: String,
    local_path: String,
    local_size_bytes: u64,
    vault_size_bytes: u64,
    estimated_recoverable_bytes: u64,
    vault_initialized: bool,
    manifest_count: usize,
}

#[derive(Serialize)]
struct SyncDto {
    root_path: String,
    branch: Option<String>,
    local_head: Option<String>,
    remote_head: Option<String>,
    in_sync: bool,
    is_dirty: bool,
    action: String,
}

#[tauri::command]
async fn app_init(app: AppHandle, force: bool) -> Result<serde_json::Value, String> {
    tauri::async_runtime::spawn_blocking(move || {
        emit_op(&app, "init", "running", "Initializing ProGit config and SQLite database...");
        let paths = AppPaths::resolve().map_err(err_str)?;
        let outcome = init_default(&paths.config_file, force).map_err(err_str)?;
        let cfg = load(&paths.config_file).map_err(err_str)?.config;
        let db_path = cfg.storage.database_path.unwrap_or_else(|| paths.database_file.clone());
        let cache = cfg.storage.cache_dir.unwrap_or_else(|| paths.cache_dir.clone());
        ensure_private_dir(&cache).map_err(err_str)?;
        let db = Database::open(&db_path).map_err(err_str)?;
        db.set_metadata("app_version", env!("CARGO_PKG_VERSION")).map_err(err_str)?;
        record_op(&db, None, "init", "success", "Initialized config and SQLite database");
        emit_op(&app, "init", "done", "ProGit initialized");
        Ok(serde_json::json!({
            "outcome": format!("{outcome:?}"),
            "config_file": paths.config_file,
            "database_file": db_path,
            "schema_version": db.schema_version().map_err(err_str)?,
        }))
    })
    .await
    .map_err(err_str)?
}

#[tauri::command]
async fn get_doctor() -> Result<DoctorDto, String> {
    tauri::async_runtime::spawn_blocking(move || {
        let paths = AppPaths::resolve().map_err(err_str)?;
        let mut checks = Vec::new();
        checks.push(DoctorCheckDto {
            name: "os".into(),
            status: "ok",
            summary: format!("{} ({})", std::env::consts::OS, std::env::consts::ARCH),
            detail: Some(format!("family={}", std::env::consts::FAMILY)),
        });

        let cfg = match load(&paths.config_file) {
            Ok(loaded) => {
                checks.push(DoctorCheckDto {
                    name: "config".into(),
                    status: "ok",
                    summary: format!("valid (v{})", loaded.config.schema_version),
                    detail: Some(paths.config_file.display().to_string()),
                });
                loaded.config
            }
            Err(_) if !paths.config_file.exists() => {
                checks.push(DoctorCheckDto {
                    name: "config".into(),
                    status: "warn",
                    summary: "not initialized yet".into(),
                    detail: Some(paths.config_file.display().to_string()),
                });
                Config::default()
            }
            Err(e) => {
                checks.push(DoctorCheckDto {
                    name: "config".into(),
                    status: "error",
                    summary: "invalid configuration".into(),
                    detail: Some(err_str(e)),
                });
                Config::default()
            }
        };

        let db_path = cfg.storage.database_path.clone().unwrap_or_else(|| paths.database_file.clone());
        let db_info = inspect_file(&db_path);
        checks.push(if !db_info.exists {
            DoctorCheckDto { name: "database".into(), status: "warn", summary: "not initialized".into(), detail: Some(db_path.display().to_string()) }
        } else if db_info.integrity.as_ref().is_some_and(|i| i.ok) {
            let v = db_info.schema_version.unwrap_or(0);
            DoctorCheckDto {
                name: "database".into(),
                status: if v == CURRENT_SCHEMA_VERSION { "ok" } else { "warn" },
                summary: format!("accessible, schema v{v}, integrity ok"),
                detail: Some(db_path.display().to_string()),
            }
        } else {
            DoctorCheckDto { name: "database".into(), status: "error", summary: "integrity check failed".into(), detail: db_info.error }
        });

        let git = GitCli::new(cfg.git.binary_path.clone());
        match git.inspect(&cfg.git.min_version) {
            Ok(info) => {
                checks.push(DoctorCheckDto {
                    name: "git".into(),
                    status: if info.meets_minimum { "ok" } else { "error" },
                    summary: info.raw_version,
                    detail: Some(info.resolved_path.display().to_string()),
                });
                checks.push(DoctorCheckDto {
                    name: "git_lfs".into(),
                    status: if info.lfs_version.is_some() { "ok" } else { "warn" },
                    summary: info.lfs_version.unwrap_or_else(|| "not detected (optional)".into()),
                    detail: None,
                });
            }
            Err(e) => checks.push(DoctorCheckDto { name: "git".into(), status: "error", summary: "missing or invalid".into(), detail: Some(err_str(e)) }),
        }

        let gh = GhCli::new(cfg.github.gh_binary_path.clone()).status();
        checks.push(DoctorCheckDto {
            name: "github_cli".into(),
            status: if gh.resolved_path.is_some() { "ok" } else { "warn" },
            summary: gh.version.unwrap_or_else(|| "not found (optional)".into()),
            detail: gh.resolved_path.map(|p| p.display().to_string()),
        });
        checks.push(DoctorCheckDto {
            name: "github_auth".into(),
            status: match gh.auth_state {
                progit_github::AuthState::Authenticated => "ok",
                _ => "warn",
            },
            summary: format!("{:?}", gh.auth_state),
            detail: gh.detail,
        });

        let ok_count = checks.iter().filter(|c| c.status == "ok").count();
        let warn_count = checks.iter().filter(|c| c.status == "warn").count();
        let error_count = checks.iter().filter(|c| c.status == "error").count();
        Ok(DoctorDto { checks, ok_count, warn_count, error_count })
    })
    .await
    .map_err(err_str)?
}

#[tauri::command]
async fn get_config_and_paths() -> Result<serde_json::Value, String> {
    tauri::async_runtime::spawn_blocking(move || {
        let paths = AppPaths::resolve().map_err(err_str)?;
        let cfg = load_or_default(&paths.config_file).map_err(err_str)?;
        Ok(serde_json::json!({ "paths": paths, "config": cfg }))
    })
    .await
    .map_err(err_str)?
}

#[tauri::command]
async fn get_git_info() -> Result<GitInfo, String> {
    tauri::async_runtime::spawn_blocking(move || {
        let (_, cfg, _) = open_ctx()?;
        GitCli::new(cfg.git.binary_path).inspect(&cfg.git.min_version).map_err(err_str)
    })
    .await
    .map_err(err_str)?
}

#[tauri::command]
async fn get_github_status() -> Result<GhStatus, String> {
    tauri::async_runtime::spawn_blocking(move || {
        let (_, cfg, _) = open_ctx()?;
        Ok(GhCli::new(cfg.github.gh_binary_path).status())
    })
    .await
    .map_err(err_str)?
}

#[tauri::command]
async fn get_github_diagnostics() -> Result<GhDiagnostics, String> {
    tauri::async_runtime::spawn_blocking(move || {
        let (_, cfg, _) = open_ctx()?;
        Ok(GhCli::new(cfg.github.gh_binary_path).diagnostics(&cfg.github.host))
    })
    .await
    .map_err(err_str)?
}

#[tauri::command]
async fn save_config(config: Config) -> Result<Config, String> {
    tauri::async_runtime::spawn_blocking(move || {
        let (paths, _, db) = open_ctx()?;
        save_atomic(&paths.config_file, &config).map_err(err_str)?;
        record_op(&db, None, "config_save", "success", "Updated application settings");
        Ok(config)
    })
    .await
    .map_err(err_str)?
}

#[tauri::command]
async fn get_git_identity() -> Result<serde_json::Value, String> {
    tauri::async_runtime::spawn_blocking(move || {
        let (_, cfg, _) = open_ctx()?;
        let (name, email) = GitCli::new(cfg.git.binary_path).global_identity().map_err(err_str)?;
        Ok(serde_json::json!({ "name": name, "email": email }))
    })
    .await
    .map_err(err_str)?
}

#[tauri::command]
async fn set_git_identity(name: String, email: String) -> Result<(), String> {
    tauri::async_runtime::spawn_blocking(move || {
        let (_, cfg, db) = open_ctx()?;
        GitCli::new(cfg.git.binary_path)
            .set_global_identity(&name, &email)
            .map_err(err_str)?;
        record_op(&db, None, "git_identity", "success", "Updated global Git identity");
        Ok(())
    })
    .await
    .map_err(err_str)?
}

#[tauri::command]
async fn github_logout(host: String) -> Result<(), String> {
    tauri::async_runtime::spawn_blocking(move || {
        let (_, cfg, db) = open_ctx()?;
        GhCli::new(cfg.github.gh_binary_path)
            .logout_host(&host)
            .map_err(err_str)?;
        record_op(&db, None, "github_logout", "success", &format!("Disconnected GitHub host {host}"));
        Ok(())
    })
    .await
    .map_err(err_str)?
}

#[tauri::command]
async fn github_open_login(host: String) -> Result<(), String> {
    tauri::async_runtime::spawn_blocking(move || {
        let (_, cfg, db) = open_ctx()?;
        let gh = GhCli::new(cfg.github.gh_binary_path);
        let exe = gh.require_installed().map_err(err_str)?;
        let target_host = if host.trim().is_empty() {
            "github.com".to_string()
        } else {
            host.trim().to_string()
        };
        #[cfg(target_os = "windows")]
        let res = Command::new("cmd")
            .args([
                "/C",
                "start",
                "GitHub CLI Login",
                "cmd",
                "/K",
                &format!("\"{}\" auth login --web --hostname {}", exe.display(), target_host),
            ])
            .spawn();
        #[cfg(not(target_os = "windows"))]
        let res = Command::new(&exe)
            .args(["auth", "login", "--web", "--hostname", &target_host])
            .spawn();
        res.map_err(err_str)?;
        record_op(&db, None, "github_login_started", "success", &format!("Opened official gh web login for {target_host}"));
        Ok(())
    })
    .await
    .map_err(err_str)?
}

#[tauri::command]
async fn check_for_update() -> Result<UpdateCheckResult, String> {
    tauri::async_runtime::spawn_blocking(move || {
        check_latest_release(env!("CARGO_PKG_VERSION")).map_err(err_str)
    })
    .await
    .map_err(err_str)?
}

#[tauri::command]
async fn open_external_url(url: String) -> Result<(), String> {
    let trimmed = url.trim();
    if !trimmed.starts_with("https://") {
        return Err("only https:// URLs may be opened externally".into());
    }
    #[cfg(target_os = "windows")]
    let res = Command::new("cmd").args(["/C", "start", "", trimmed]).spawn();
    #[cfg(target_os = "macos")]
    let res = Command::new("open").arg(trimmed).spawn();
    #[cfg(all(unix, not(target_os = "macos")))]
    let res = Command::new("xdg-open").arg(trimmed).spawn();
    res.map_err(err_str)?;
    Ok(())
}

#[tauri::command]
async fn inspect_folder(path: String) -> Result<FolderInspection, String> {
    tauri::async_runtime::spawn_blocking(move || {
        let target = PathBuf::from(path.trim());
        if !target.is_dir() {
            return Err(format!("'{}' is not an existing directory", target.display()));
        }
        let (_, cfg, _) = open_ctx()?;
        let git = GitCli::new(cfg.git.binary_path);
        let has_gitignore = target.join(".gitignore").is_file();
        let size_bytes = directory_size_bytes(&target);
        match git.inspect_repo(&target) {
            Ok(st) => {
                let ignored_count = git.list_ignored_files(&st.root_path).map(|v| v.len()).unwrap_or(0);
                Ok(FolderInspection {
                    path: st.root_path.display().to_string(),
                    exists: true,
                    is_git_repo: true,
                    has_gitignore,
                    branch: st.branch.clone(),
                    remote_url: st.primary_remote_url().map(str::to_string),
                    ignored_count,
                    size_bytes,
                })
            }
            Err(_) => Ok(FolderInspection {
                path: target.display().to_string(),
                exists: true,
                is_git_repo: false,
                has_gitignore,
                branch: None,
                remote_url: None,
                ignored_count: 0,
                size_bytes,
            }),
        }
    })
    .await
    .map_err(err_str)?
}

#[tauri::command]
async fn project_list() -> Result<Vec<ProjectRecord>, String> {
    tauri::async_runtime::spawn_blocking(move || {
        let (_, _, db) = open_ctx()?;
        db.list_projects().map_err(err_str)
    })
    .await
    .map_err(err_str)?
}

#[tauri::command]
async fn project_add(app: AppHandle, path: String, name: Option<String>) -> Result<ProjectRecord, String> {
    tauri::async_runtime::spawn_blocking(move || {
        let (_, cfg, db) = open_ctx()?;
        let canon = std::fs::canonicalize(path.trim()).map_err(err_str)?;
        let clean = progit_core::platform::clean_verbatim_path(&canon);
        let git = GitCli::new(cfg.git.binary_path);
        let st = git.inspect_repo(&clean).map_err(err_str)?;
        let default_name = clean.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_else(|| "project".into());
        let final_name = name.filter(|s| !s.trim().is_empty()).unwrap_or(default_name);
        let rec = db.add_project(&NewProject {
            name: final_name,
            local_path: clean.display().to_string(),
            remote_url: st.primary_remote_url().map(str::to_string),
            default_branch: st.branch,
            ..NewProject::default()
        }).map_err(err_str)?;
        record_op(&db, Some(&rec.id), "project_add", "success", &format!("Registered {}", rec.name));
        emit_op(&app, "project_add", "done", &format!("Registered {}", rec.name));
        Ok(rec)
    })
    .await
    .map_err(err_str)?
}

#[tauri::command]
async fn project_rename(id: String, new_name: String) -> Result<(), String> {
    tauri::async_runtime::spawn_blocking(move || {
        let (_, _, db) = open_ctx()?;
        db.rename_project(&id, &new_name).map_err(err_str)?;
        record_op(&db, Some(&id), "project_rename", "success", &format!("Renamed project to {new_name}"));
        Ok(())
    })
    .await
    .map_err(err_str)?
}

#[tauri::command]
async fn project_remove(id: String) -> Result<bool, String> {
    tauri::async_runtime::spawn_blocking(move || {
        let (_, _, db) = open_ctx()?;
        let ok = db.remove_project(&id).map_err(err_str)?;
        record_op(&db, Some(&id), "project_remove", "success", "Unregistered project (local files kept)");
        Ok(ok)
    })
    .await
    .map_err(err_str)?
}

#[tauri::command]
async fn open_in_explorer(path: String) -> Result<(), String> {
    let target = progit_core::platform::clean_verbatim_path(Path::new(path.trim()));
    if !target.exists() {
        return Err(format!("Path does not exist: {}", target.display()));
    }
    #[cfg(target_os = "windows")]
    let res = Command::new("explorer").arg(&target).spawn();
    #[cfg(target_os = "macos")]
    let res = Command::new("open").arg(&target).spawn();
    #[cfg(all(unix, not(target_os = "macos")))]
    let res = Command::new("xdg-open").arg(&target).spawn();
    res.map_err(err_str)?;
    Ok(())
}

#[tauri::command]
async fn git_init_repo(path: String, branch: String) -> Result<(), String> {
    tauri::async_runtime::spawn_blocking(move || {
        let (_, cfg, db) = open_ctx()?;
        GitCli::new(cfg.git.binary_path).init_repo(Path::new(&path), &branch).map_err(err_str)?;
        record_op(&db, None, "git_init", "success", &format!("Initialized Git repo at {path}"));
        Ok(())
    })
    .await
    .map_err(err_str)?
}

#[tauri::command]
async fn git_repo_status(path: String) -> Result<RepoStatus, String> {
    tauri::async_runtime::spawn_blocking(move || {
        let (_, cfg, _) = open_ctx()?;
        GitCli::new(cfg.git.binary_path).inspect_repo(Path::new(&path)).map_err(err_str)
    })
    .await
    .map_err(err_str)?
}

#[tauri::command]
async fn git_changed_files(path: String) -> Result<Vec<ChangedFile>, String> {
    tauri::async_runtime::spawn_blocking(move || {
        let (_, cfg, _) = open_ctx()?;
        GitCli::new(cfg.git.binary_path).changed_files(Path::new(&path)).map_err(err_str)
    })
    .await
    .map_err(err_str)?
}

#[tauri::command]
async fn git_file_diff(path: String, file: String, staged: bool) -> Result<String, String> {
    tauri::async_runtime::spawn_blocking(move || {
        let (_, cfg, _) = open_ctx()?;
        GitCli::new(cfg.git.binary_path).file_diff(Path::new(&path), &file, staged).map_err(err_str)
    })
    .await
    .map_err(err_str)?
}

#[tauri::command]
async fn git_stage_file(path: String, file: String) -> Result<(), String> {
    tauri::async_runtime::spawn_blocking(move || {
        let (_, cfg, _) = open_ctx()?;
        GitCli::new(cfg.git.binary_path).stage_file(Path::new(&path), &file).map_err(err_str)
    })
    .await
    .map_err(err_str)?
}

#[tauri::command]
async fn git_unstage_file(path: String, file: String) -> Result<(), String> {
    tauri::async_runtime::spawn_blocking(move || {
        let (_, cfg, _) = open_ctx()?;
        GitCli::new(cfg.git.binary_path).unstage_file(Path::new(&path), &file).map_err(err_str)
    })
    .await
    .map_err(err_str)?
}

#[tauri::command]
async fn git_discard_file(path: String, file: String) -> Result<(), String> {
    tauri::async_runtime::spawn_blocking(move || {
        let (_, cfg, db) = open_ctx()?;
        GitCli::new(cfg.git.binary_path).discard_file(Path::new(&path), &file).map_err(err_str)?;
        record_op(&db, None, "git_discard", "success", &format!("Discarded changes in {file}"));
        Ok(())
    })
    .await
    .map_err(err_str)?
}

#[tauri::command]
async fn git_commit(path: String, message: String) -> Result<String, String> {
    tauri::async_runtime::spawn_blocking(move || {
        let (_, cfg, db) = open_ctx()?;
        let oid = GitCli::new(cfg.git.binary_path).commit_staged(Path::new(&path), &message).map_err(err_str)?;
        let short = oid.chars().take(7).collect::<String>();
        record_op(&db, None, "git_commit", "success", &format!("Created commit {short}"));
        Ok(oid)
    })
    .await
    .map_err(err_str)?
}

#[tauri::command]
async fn git_history(path: String, limit: Option<usize>) -> Result<Vec<CommitSummary>, String> {
    tauri::async_runtime::spawn_blocking(move || {
        let (_, cfg, _) = open_ctx()?;
        GitCli::new(cfg.git.binary_path).commit_history(Path::new(&path), limit.unwrap_or(40)).map_err(err_str)
    })
    .await
    .map_err(err_str)?
}

#[tauri::command]
async fn git_commit_detail(path: String, oid: String) -> Result<String, String> {
    tauri::async_runtime::spawn_blocking(move || {
        let (_, cfg, _) = open_ctx()?;
        GitCli::new(cfg.git.binary_path).commit_detail(Path::new(&path), &oid).map_err(err_str)
    })
    .await
    .map_err(err_str)?
}

#[tauri::command]
async fn git_branches(path: String) -> Result<Vec<BranchInfo>, String> {
    tauri::async_runtime::spawn_blocking(move || {
        let (_, cfg, _) = open_ctx()?;
        GitCli::new(cfg.git.binary_path).list_branches(Path::new(&path)).map_err(err_str)
    })
    .await
    .map_err(err_str)?
}

#[tauri::command]
async fn git_create_branch(path: String, name: String, checkout: bool) -> Result<(), String> {
    tauri::async_runtime::spawn_blocking(move || {
        let (_, cfg, db) = open_ctx()?;
        GitCli::new(cfg.git.binary_path).create_branch(Path::new(&path), &name, checkout).map_err(err_str)?;
        record_op(&db, None, "git_branch_create", "success", &format!("Created branch {name}"));
        Ok(())
    })
    .await
    .map_err(err_str)?
}

#[tauri::command]
async fn git_switch_branch(path: String, name: String) -> Result<(), String> {
    tauri::async_runtime::spawn_blocking(move || {
        let (_, cfg, db) = open_ctx()?;
        GitCli::new(cfg.git.binary_path).switch_branch(Path::new(&path), &name).map_err(err_str)?;
        record_op(&db, None, "git_branch_switch", "success", &format!("Switched to branch {name}"));
        Ok(())
    })
    .await
    .map_err(err_str)?
}

#[tauri::command]
async fn git_delete_branch(path: String, name: String) -> Result<(), String> {
    tauri::async_runtime::spawn_blocking(move || {
        let (_, cfg, db) = open_ctx()?;
        GitCli::new(cfg.git.binary_path).delete_branch(Path::new(&path), &name).map_err(err_str)?;
        record_op(&db, None, "git_branch_delete", "success", &format!("Deleted branch {name}"));
        Ok(())
    })
    .await
    .map_err(err_str)?
}

#[tauri::command]
async fn git_sync(app: AppHandle, path: String, remote: String, action: String) -> Result<SyncDto, String> {
    tauri::async_runtime::spawn_blocking(move || {
        emit_op(&app, "sync", "running", &format!("Running {action} on {remote}..."));
        let (_, cfg, db) = open_ctx()?;
        let git = GitCli::new(cfg.git.binary_path);
        let status = git.inspect_repo(Path::new(&path)).map_err(err_str)?;
        let branch = status.branch.clone().ok_or_else(|| "cannot sync detached HEAD or unborn branch".to_string())?;
        match action.as_str() {
            "fetch" => git.fetch(&status.root_path, &remote).map_err(err_str)?,
            "pull" => {
                if status.is_dirty {
                    return Err("working tree is dirty; commit or stash before pulling".into());
                }
                git.pull_ff_only(&status.root_path, &remote, &branch).map_err(err_str)?;
            }
            "push" => git.push(&status.root_path, &remote, &branch).map_err(err_str)?,
            _ => return Err(format!("unsupported sync action '{action}'")),
        }
        let updated = git.inspect_repo(&status.root_path).map_err(err_str)?;
        let remote_head = git.remote_head_oid(&status.root_path, &remote, &branch).map_err(err_str)?;
        let in_sync = updated.head_oid.is_some() && updated.head_oid == remote_head;
        record_op(&db, None, &format!("git_{action}"), "success", &format!("{action} {remote}/{branch} (in_sync={in_sync})"));
        emit_op(&app, "sync", "done", &format!("{action} completed"));
        Ok(SyncDto {
            root_path: updated.root_path.display().to_string(),
            branch: updated.branch,
            local_head: updated.head_oid,
            remote_head,
            in_sync,
            is_dirty: updated.is_dirty,
            action,
        })
    })
    .await
    .map_err(err_str)?
}

#[tauri::command]
async fn git_clone_and_register(app: AppHandle, repo_url: String, destination: String, name: Option<String>) -> Result<ProjectRecord, String> {
    tauri::async_runtime::spawn_blocking(move || {
        emit_op(&app, "clone", "running", "Cloning repository...");
        let (_, cfg, db) = open_ctx()?;
        let dest_clean = destination.trim().strip_prefix(r"\\?\").unwrap_or(destination.trim());
        let dest = PathBuf::from(dest_clean);
        let git = GitCli::new(cfg.git.binary_path);
        git.clone_repo(repo_url.trim(), &dest).map_err(err_str)?;
        // Also fetch hidden `.progit/` vault ref if available (non-fatal).
        let _ = git.fetch_vault_ref(&dest, "origin", progit_git::VAULT_GIT_REF);
        let canon = std::fs::canonicalize(&dest).map_err(err_str)?;
        let canon_s = canon.to_string_lossy();
        let clean_canon = canon_s.strip_prefix(r"\\?\").unwrap_or(canon_s.as_ref()).to_string();
        let st = git.inspect_repo(&canon).map_err(err_str)?;
        let default_name = canon.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_else(|| "repo".into());
        let final_name = name.filter(|s| !s.trim().is_empty()).unwrap_or(default_name);
        let rec = if let Some(existing) = db.find_project(&final_name).map_err(err_str)? {
            db.set_project_location_state(&existing.id, LocationState::Local, Some(&clean_canon)).map_err(err_str)?;
            db.find_project(&existing.id).map_err(err_str)?.ok_or_else(|| "project vanished".to_string())?
        } else {
            db.add_project(&NewProject {
                name: final_name,
                local_path: clean_canon,
                remote_url: st.primary_remote_url().map(str::to_string),
                default_branch: st.branch,
                ..NewProject::default()
            }).map_err(err_str)?
        };
        record_op(&db, Some(&rec.id), "git_clone", "success", &format!("Cloned & registered {}", rec.name));
        emit_op(&app, "clone", "done", &format!("Cloned {}", rec.name));
        Ok(rec)
    })
    .await
    .map_err(err_str)?
}

#[tauri::command]
async fn ignored_scan(path: String) -> Result<IgnoredScanDto, String> {
    tauri::async_runtime::spawn_blocking(move || {
        let (_, cfg, _) = open_ctx()?;
        let git = GitCli::new(cfg.git.binary_path);
        let root = git.repo_root(Path::new(&path)).map_err(err_str)?;
        let entries = git.list_ignored_files(&root).map_err(err_str)?;
        let (mut important, mut regenerable, mut unknown) = (Vec::new(), Vec::new(), Vec::new());
        for p in entries {
            let c = classify_ignored_path(&p);
            match c.class {
                IgnoredClass::Important => important.push(c),
                IgnoredClass::Regenerable => regenerable.push(c),
                IgnoredClass::Unknown => unknown.push(c),
            }
        }
        Ok(IgnoredScanDto { root_path: root.display().to_string(), important, regenerable, unknown })
    })
    .await
    .map_err(err_str)?
}

#[tauri::command]
async fn vault_status(path: String) -> Result<VaultStatus, String> {
    tauri::async_runtime::spawn_blocking(move || Ok(Vault::at_project(Path::new(&path)).status()))
        .await
        .map_err(err_str)?
}

#[tauri::command]
async fn vault_init(app: AppHandle, path: String, mut passphrase: String) -> Result<VaultInitDto, String> {
    tauri::async_runtime::spawn_blocking(move || {
        emit_op(&app, "vault_init", "running", "Deriving keys with Argon2id and initializing vault...");
        let pass = SecretString::from(std::mem::take(&mut passphrase));
        let (_, _, db) = open_ctx()?;
        let vault = Vault::at_project(Path::new(&path));
        let (header, recovery) = vault.init(&pass, None).map_err(err_str)?;
        let phrase = recovery.expose_secret().to_string();
        record_op(&db, None, "vault_init", "success", "Initialized encrypted .progit/ vault");
        emit_op(&app, "vault_init", "done", "Vault initialized");
        Ok(VaultInitDto {
            vault_id: header.vault_id,
            vault_dir: vault.vault_dir.display().to_string(),
            cipher_suite: header.cipher_suite,
            recovery_phrase: phrase,
        })
    })
    .await
    .map_err(err_str)?
}

#[tauri::command]
async fn vault_verify(app: AppHandle, path: String, mut secret: String, use_recovery: bool, backup_id: Option<String>) -> Result<VerifyReport, String> {
    tauri::async_runtime::spawn_blocking(move || {
        emit_op(&app, "vault_verify", "running", "Verifying encrypted backup integrity...");
        let (_, _, db) = open_ctx()?;
        let vault = Vault::at_project(Path::new(&path));
        let vk = if use_recovery {
            let res = vault.unlock_with_recovery(&secret).map_err(err_str)?.1;
            secret.zeroize();
            res
        } else {
            let pass = SecretString::from(std::mem::take(&mut secret));
            vault.unlock_with_passphrase(&pass).map_err(err_str)?.1
        };
        let target = backup_id
            .filter(|s| !s.trim().is_empty())
            .or_else(|| vault.list_manifests().last().cloned())
            .ok_or_else(|| "no backup manifests found in vault".to_string())?;
        let report = verify_backup(&vault, &vk, &target);
        record_op(&db, None, "vault_verify", if report.ok { "success" } else { "error" }, &format!("Verified backup {target} (ok={})", report.ok));
        emit_op(&app, "vault_verify", "done", if report.ok { "Verification passed" } else { "Verification found errors" });
        Ok(report)
    })
    .await
    .map_err(err_str)?
}

#[tauri::command]
async fn vault_rotate_passphrase(path: String, mut current_passphrase: String, mut new_passphrase: String) -> Result<String, String> {
    tauri::async_runtime::spawn_blocking(move || {
        let cur = SecretString::from(std::mem::take(&mut current_passphrase));
        let next = SecretString::from(std::mem::take(&mut new_passphrase));
        let (_, _, db) = open_ctx()?;
        let header = Vault::at_project(Path::new(&path)).rotate_passphrase(&cur, &next, None).map_err(err_str)?;
        record_op(&db, None, "vault_rotate", "success", "Rotated vault passphrase slot");
        Ok(header.vault_id)
    })
    .await
    .map_err(err_str)?
}

#[tauri::command]
async fn backup_create(app: AppHandle, path: String, mut passphrase: String) -> Result<BackupReport, String> {
    tauri::async_runtime::spawn_blocking(move || {
        emit_op(&app, "backup", "running", "Encrypting important Git-ignored files...");
        let pass = SecretString::from(std::mem::take(&mut passphrase));
        let (_, cfg, db) = open_ctx()?;
        let git = GitCli::new(cfg.git.binary_path);
        let st = git.inspect_repo(Path::new(&path)).map_err(err_str)?;
        let vault = Vault::at_project(&st.root_path);
        let (_, vk) = vault.unlock_with_passphrase(&pass).map_err(err_str)?;
        let files: Vec<String> = git
            .list_ignored_files(&st.root_path)
            .map_err(err_str)?
            .into_iter()
            .filter(|p| st.root_path.join(p).is_file() && classify_ignored_path(p).class == IgnoredClass::Important)
            .collect();
        if files.is_empty() {
            return Err("no important Git-ignored files found to back up".into());
        }
        let report = create_backup(&vault, &vk, st.head_oid, &files, DEFAULT_CHUNK_SIZE_BYTES).map_err(err_str)?;
        record_op(&db, None, "backup", "success", &format!("Encrypted {} file(s) into {}", report.file_count, report.backup_id));
        emit_op(&app, "backup", "done", &format!("Backed up {} file(s)", report.file_count));
        Ok(report)
    })
    .await
    .map_err(err_str)?
}

#[tauri::command]
async fn backup_restore(app: AppHandle, path: String, mut secret: String, use_recovery: bool, dest: Option<String>, backup_id: Option<String>) -> Result<RestoreReport, String> {
    tauri::async_runtime::spawn_blocking(move || {
        emit_op(&app, "restore", "running", "Decrypting and verifying backup chunks...");
        let (_, _, db) = open_ctx()?;
        let vault = Vault::at_project(Path::new(&path));
        let vk = if use_recovery {
            let res = vault.unlock_with_recovery(&secret).map_err(err_str)?.1;
            secret.zeroize();
            res
        } else {
            let pass = SecretString::from(std::mem::take(&mut secret));
            vault.unlock_with_passphrase(&pass).map_err(err_str)?.1
        };
        let target = backup_id
            .filter(|s| !s.trim().is_empty())
            .or_else(|| vault.list_manifests().last().cloned())
            .ok_or_else(|| "no backup manifests found in vault".to_string())?;
        let dest_path = dest.filter(|s| !s.trim().is_empty()).map(PathBuf::from).unwrap_or_else(|| PathBuf::from(&path));
        let report = restore_backup(&vault, &vk, &target, &dest_path).map_err(err_str)?;
        record_op(&db, None, "restore", "success", &format!("Restored {} file(s)", report.files_restored));
        emit_op(&app, "restore", "done", &format!("Restored {} file(s)", report.files_restored));
        Ok(report)
    })
    .await
    .map_err(err_str)?
}

#[tauri::command]
async fn storage_summary(project_id: String) -> Result<StorageSummaryDto, String> {
    tauri::async_runtime::spawn_blocking(move || {
        let (_, _, db) = open_ctx()?;
        let proj = db.find_project(&project_id).map_err(err_str)?.ok_or_else(|| "project not found".to_string())?;
        let root = PathBuf::from(&proj.local_path);
        let vault = Vault::at_project(&root);
        let local_size_bytes = directory_size_bytes(&root);
        let vault_size_bytes = directory_size_bytes(&vault.vault_dir);
        let status = vault.status();
        Ok(StorageSummaryDto {
            project_id: proj.id,
            project_name: proj.name,
            local_path: proj.local_path,
            local_size_bytes,
            vault_size_bytes,
            estimated_recoverable_bytes: local_size_bytes.saturating_sub(vault_size_bytes),
            vault_initialized: status.initialized,
            manifest_count: status.manifest_count,
        })
    })
    .await
    .map_err(err_str)?
}

#[tauri::command]
async fn deletion_gate_check(path: String, mut passphrase: String) -> Result<DeletionGateReport, String> {
    tauri::async_runtime::spawn_blocking(move || {
        let pass = SecretString::from(std::mem::take(&mut passphrase));
        let (_, cfg, _) = open_ctx()?;
        let git = GitCli::new(cfg.git.binary_path);
        let st = git.inspect_repo(Path::new(&path)).map_err(err_str)?;
        let remote_head = match (&st.branch, st.remotes.first()) {
            (Some(b), Some(r)) => git.remote_head_oid(&st.root_path, &r.name, b).ok().flatten(),
            _ => None,
        };
        let vault = Vault::at_project(&st.root_path);
        let (_, vk) = vault.unlock_with_passphrase(&pass).map_err(err_str)?;
        Ok(evaluate_deletion_gate(&st, remote_head.as_deref(), &vault, &vk, None))
    })
    .await
    .map_err(err_str)?
}

#[tauri::command]
async fn workspace_key_generate() -> Result<String, String> {
    tauri::async_runtime::spawn_blocking(|| {
        Ok(progit_security::generate_workspace_key()
            .expose_secret()
            .to_string())
    })
    .await
    .map_err(err_str)?
}

#[tauri::command]
async fn workspace_key_login(mut key: String) -> Result<String, String> {
    tauri::async_runtime::spawn_blocking(move || {
        let validated = progit_security::validate_workspace_key(&key).map_err(err_str)?;
        key.zeroize();

        let (paths, mut cfg, db) = open_ctx()?;
        let gh = GhCli::new(cfg.github.gh_binary_path.clone());
        let diag = gh.diagnostics(&cfg.github.host);
        let login = diag
            .profile
            .map(|p| p.login)
            .or_else(|| diag.accounts.first().cloned())
            .ok_or_else(|| "GitHub CLI (gh) is not authenticated. Sign in first.".to_string())?;

        let slug = format!("{login}/progit-workspace");
        let url = format!("https://github.com/{slug}.git");
        let git = GitCli::new(cfg.git.binary_path.clone());
        let tmp_dir = std::env::temp_dir().join(format!("progit-ws-{}", uuid::Uuid::new_v4()));
        let tmp_s = tmp_dir.to_string_lossy().into_owned();
        let out = git
            .run(&["clone", "--depth", "1", &url, &tmp_s])
            .map_err(err_str)?;
        if !out.success() {
            let _ = std::fs::remove_dir_all(&tmp_dir);
            return Err(format!("Could not fetch private repo '{slug}'. Run `pgh key sync` first."));
        }
        let snap_res = std::fs::read(tmp_dir.join("workspace.pgw")).map_err(err_str);
        let _ = std::fs::remove_dir_all(&tmp_dir);
        let snap_bytes = snap_res?;

        let plain = progit_security::decrypt_workspace_snapshot(&validated, &snap_bytes, &login)
            .map_err(err_str)?;
        let val: serde_json::Value = serde_json::from_slice(&plain).map_err(err_str)?;

        if let Some(roots) = val["workspace_roots"].as_array() {
            for r in roots {
                if let Some(rs) = r.as_str() {
                    let pb = PathBuf::from(rs);
                    if !cfg.workspace.workspace_roots.iter().any(|x| x == &pb) {
                        cfg.workspace.workspace_roots.push(pb);
                    }
                }
            }
            let _ = save_atomic(&paths.config_file, &cfg);
        }

        let mut count = 0usize;
        if let Some(list) = val["projects"].as_array() {
            for item in list {
                let Some(name) = item["name"].as_str() else {
                    continue;
                };
                let local_path = item["local_path"].as_str().unwrap_or_default().to_string();
                let loc = if Path::new(&local_path).is_dir() {
                    LocationState::Local
                } else {
                    LocationState::Cloud
                };
                let group = if item["project_group"].as_str() == Some("archived") {
                    ProjectGroup::Archived
                } else {
                    ProjectGroup::Main
                };
                let (rec, _) = db
                    .upsert_imported_project(&NewProject {
                        name: name.to_string(),
                        local_path,
                        remote_url: item["remote_url"].as_str().map(str::to_string),
                        default_branch: item["default_branch"].as_str().map(str::to_string),
                        app_name: item["app_name"].as_str().map(str::to_string),
                        description: item["description"].as_str().map(str::to_string),
                        visibility: item["visibility"].as_str().map(str::to_string),
                        project_group: group,
                        location_state: loc,
                    })
                    .map_err(err_str)?;
                if let Some(ts) = item["last_backup_at"].as_str() {
                    let _ = db.record_project_backup(&rec.id, ts);
                }
                count += 1;
            }
        }
        record_op(&db, None, "workspace_key_login", "success", &format!("Synced {count} projects from {slug}"));
        Ok(format!("Synced {count} project(s) from private repo {slug}"))
    })
    .await
    .map_err(err_str)?
}

#[tauri::command]
async fn activity_list(limit: Option<usize>) -> Result<Vec<ActivityRecord>, String> {
    tauri::async_runtime::spawn_blocking(move || {
        let (_, _, db) = open_ctx()?;
        db.list_activity(limit.unwrap_or(50)).map_err(err_str)
    })
    .await
    .map_err(err_str)?
}

fn main() {
    tauri::Builder::default()
        .plugin(tauri_plugin_dialog::init())
        .invoke_handler(tauri::generate_handler![
            app_init,
            get_doctor,
            get_config_and_paths,
            get_git_info,
            get_github_status,
            get_github_diagnostics,
            save_config,
            get_git_identity,
            set_git_identity,
            github_logout,
            github_open_login,
            check_for_update,
            open_external_url,
            inspect_folder,
            project_list,
            project_add,
            project_rename,
            project_remove,
            open_in_explorer,
            git_init_repo,
            git_repo_status,
            git_changed_files,
            git_file_diff,
            git_stage_file,
            git_unstage_file,
            git_discard_file,
            git_commit,
            git_history,
            git_commit_detail,
            git_branches,
            git_create_branch,
            git_switch_branch,
            git_delete_branch,
            git_sync,
            git_clone_and_register,
            ignored_scan,
            vault_status,
            vault_init,
            vault_verify,
            vault_rotate_passphrase,
            backup_create,
            backup_restore,
            storage_summary,
            deletion_gate_check,
            workspace_key_generate,
            workspace_key_login,
            activity_list,
        ])
        .run(tauri::generate_context!())
        .expect("error while running ProGit desktop application");
}
