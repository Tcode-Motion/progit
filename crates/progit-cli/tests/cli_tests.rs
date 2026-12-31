//! End-to-end integration tests for the `pgh` CLI binary.
#![allow(clippy::expect_used)]

use std::process::Command;

use tempfile::TempDir;

fn pgh_cmd(root: &TempDir) -> Command {
    let mut cmd = Command::new(env!("CARGO_BIN_EXE_pgh"));
    cmd.env("PROGIT_CONFIG_DIR", root.path().join("config"))
        .env("PROGIT_DATA_DIR", root.path().join("data"))
        .env("PROGIT_CACHE_DIR", root.path().join("cache"));
    cmd
}

#[test]
fn help_and_version_advertise_pgh() {
    let dir = TempDir::new().expect("tempdir");

    let help = pgh_cmd(&dir).arg("--help").output().expect("run --help");
    assert!(help.status.success());
    let help_out = String::from_utf8_lossy(&help.stdout);
    assert!(help_out.contains("pgh"));
    assert!(help_out.contains("init"));
    assert!(help_out.contains("doctor"));
    assert!(help_out.contains("config"));
    assert!(help_out.contains("git"));
    assert!(help_out.contains("github"));
    assert!(help_out.contains("setup"));

    let version = pgh_cmd(&dir)
        .arg("--version")
        .output()
        .expect("run --version");
    assert!(version.status.success());
    let version_out = String::from_utf8_lossy(&version.stdout);
    assert!(version_out.starts_with("pgh "));
}

#[test]
fn init_config_path_and_config_show_work() {
    let dir = TempDir::new().expect("tempdir");

    // config show fails cleanly before init.
    let before = pgh_cmd(&dir)
        .args(["config", "show"])
        .output()
        .expect("config show before init");
    assert!(!before.status.success());

    // init creates config, db, and cache dir.
    let init = pgh_cmd(&dir)
        .args(["init", "--json"])
        .output()
        .expect("init");
    assert!(init.status.success());
    let init_json: serde_json::Value =
        serde_json::from_slice(&init.stdout).expect("valid init json");
    assert_eq!(init_json["config_status"], "created");
    assert_eq!(init_json["schema_version"], 4);

    // second init is idempotent.
    let init2 = pgh_cmd(&dir)
        .args(["init", "--json"])
        .output()
        .expect("init2");
    assert!(init2.status.success());
    let init2_json: serde_json::Value =
        serde_json::from_slice(&init2.stdout).expect("valid init2 json");
    assert_eq!(init2_json["config_status"], "already_exists");

    // config path text and json.
    let cfg_path = pgh_cmd(&dir)
        .args(["config", "path"])
        .output()
        .expect("config path");
    assert!(cfg_path.status.success());
    let path_str = String::from_utf8_lossy(&cfg_path.stdout);
    assert!(path_str.trim().ends_with("config.toml"));

    let cfg_path_json = pgh_cmd(&dir)
        .args(["config", "path", "--json"])
        .output()
        .expect("config path json");
    assert!(cfg_path_json.status.success());
    let paths_val: serde_json::Value =
        serde_json::from_slice(&cfg_path_json.stdout).expect("valid paths json");
    assert!(paths_val["database_file"]
        .as_str()
        .unwrap_or_default()
        .ends_with("progit.db"));

    // config show text (TOML) and json.
    let show = pgh_cmd(&dir)
        .args(["config", "show"])
        .output()
        .expect("config show");
    assert!(show.status.success());
    let show_text = String::from_utf8_lossy(&show.stdout);
    assert!(show_text.contains("schema_version = 2"));
    assert!(show_text.contains("binary_path = \"git\""));

    let show_json = pgh_cmd(&dir)
        .args(["config", "show", "--json"])
        .output()
        .expect("config show json");
    assert!(show_json.status.success());
    let cfg_val: serde_json::Value =
        serde_json::from_slice(&show_json.stdout).expect("valid config json");
    assert_eq!(cfg_val["schema_version"], 2);
    assert_eq!(cfg_val["github"]["default_visibility"], "private");
}

#[test]
fn doctor_distinguishes_warnings_and_errors_and_redacts_secrets() {
    let dir = TempDir::new().expect("tempdir");

    // Before init: config/db warnings only (no config error).
    let uninit = pgh_cmd(&dir)
        .args(["doctor", "--json"])
        .output()
        .expect("doctor uninit");
    let uninit_val: serde_json::Value =
        serde_json::from_slice(&uninit.stdout).expect("valid doctor json");
    assert!(uninit_val["warn_count"].as_u64().unwrap_or(0) >= 2);
    let raw_uninit = String::from_utf8_lossy(&uninit.stdout);
    assert!(!raw_uninit.contains("gho_"));
    assert!(!raw_uninit.contains("ghp_"));
    assert!(!raw_uninit.contains("github_pat_"));

    // After init: config and database checks are ok.
    assert!(pgh_cmd(&dir).arg("init").status().expect("init").success());
    let after = pgh_cmd(&dir)
        .args(["doctor", "--json"])
        .output()
        .expect("doctor after init");
    let after_val: serde_json::Value =
        serde_json::from_slice(&after.stdout).expect("valid doctor json");
    let checks = after_val["checks"].as_array().expect("checks array");
    let cfg_check = checks
        .iter()
        .find(|c| c["name"] == "config")
        .expect("config check");
    let db_check = checks
        .iter()
        .find(|c| c["name"] == "database")
        .expect("database check");
    assert_eq!(cfg_check["status"], "ok");
    assert_eq!(db_check["status"], "ok");

    // Corrupt config triggers an error and non-zero exit code.
    let cfg_file = dir.path().join("config").join("config.toml");
    std::fs::write(&cfg_file, "schema_version = 999\n").expect("write bad config");
    let broken = pgh_cmd(&dir)
        .args(["doctor", "--json"])
        .output()
        .expect("doctor broken");
    assert!(!broken.status.success());
    let broken_val: serde_json::Value =
        serde_json::from_slice(&broken.stdout).expect("valid broken doctor json");
    assert!(broken_val["error_count"].as_u64().unwrap_or(0) >= 1);
}

#[test]
fn invalid_git_and_gh_paths_fail_cleanly() {
    let dir = TempDir::new().expect("tempdir");
    let cfg_dir = dir.path().join("config");
    std::fs::create_dir_all(&cfg_dir).expect("mkdir");
    std::fs::write(
        cfg_dir.join("config.toml"),
        "schema_version = 1\n[git]\nbinary_path = \"/missing/git-xyz\"\n[github]\ngh_binary_path = \"/missing/gh-xyz\"\n",
    )
    .expect("write config");

    let git_out = pgh_cmd(&dir)
        .args(["git", "version"])
        .output()
        .expect("git version");
    assert!(!git_out.status.success());
    let git_err = String::from_utf8_lossy(&git_out.stderr);
    assert!(git_err.contains("not found"));

    let gh_out = pgh_cmd(&dir)
        .args(["github", "status", "--json"])
        .output()
        .expect("github status");
    assert!(!gh_out.status.success());
    let gh_val: serde_json::Value = serde_json::from_slice(&gh_out.stdout).expect("valid gh json");
    assert_eq!(gh_val["auth_state"], "unavailable");
}

#[test]
fn real_git_version_and_github_status_commands_execute() {
    let dir = TempDir::new().expect("tempdir");

    let git_out = pgh_cmd(&dir)
        .args(["git", "version", "--json"])
        .output()
        .expect("git version");
    if git_out.status.success() {
        let info: serde_json::Value =
            serde_json::from_slice(&git_out.stdout).expect("valid git json");
        assert!(info["raw_version"]
            .as_str()
            .unwrap_or_default()
            .contains("git version"));
    }

    let gh_out = pgh_cmd(&dir)
        .args(["github", "status", "--json"])
        .output()
        .expect("github status");
    let text = String::from_utf8_lossy(&gh_out.stdout);
    let _parsed: serde_json::Value = serde_json::from_str(&text).expect("valid gh json");
    assert!(!text.contains("gho_"));
    assert!(!text.contains("ghp_"));
    assert!(!text.contains("github_pat_"));
}

#[test]
fn setup_tools_check_mode_never_modifies_system() {
    let dir = TempDir::new().expect("tempdir");
    let out = pgh_cmd(&dir)
        .args(["setup", "tools", "--check", "--json"])
        .output()
        .expect("setup tools --check");
    assert!(out.status.success());
    let val: serde_json::Value = serde_json::from_slice(&out.stdout).expect("valid setup json");
    assert!(val["git_installed"].is_boolean());
    assert!(val["gh_installed"].is_boolean());
}

#[test]
fn project_add_list_info_and_remove_against_real_git_repo() {
    let dir = TempDir::new().expect("tempdir");
    let repo_dir = dir.path().join("my sample project");
    std::fs::create_dir_all(&repo_dir).expect("create repo dir");

    // Non-git directory is rejected.
    let reject = pgh_cmd(&dir)
        .args(["project", "add"])
        .arg(&repo_dir)
        .output()
        .expect("add non-git dir");
    assert!(!reject.status.success());

    // Initialize a real git repo with commit, remote, .gitignore, and ignored .env file.
    let git = |args: &[&str]| {
        let out = Command::new("git")
            .current_dir(&repo_dir)
            .args(args)
            .output()
            .expect("run git");
        assert!(
            out.status.success(),
            "git {:?} failed: {}",
            args,
            String::from_utf8_lossy(&out.stderr)
        );
    };
    git(&["init", "-b", "main"]);
    git(&["config", "user.name", "Test User"]);
    git(&["config", "user.email", "test@example.com"]);
    git(&[
        "remote",
        "add",
        "origin",
        "https://github.com/example/sample.git",
    ]);
    std::fs::write(repo_dir.join(".gitignore"), ".env\n").expect("write gitignore");
    std::fs::write(repo_dir.join("README.md"), "# Sample\n").expect("write readme");
    std::fs::write(repo_dir.join(".env"), "SECRET=123\n").expect("write env");
    git(&["add", ".gitignore", "README.md"]);
    git(&["commit", "-m", "initial commit"]);

    assert!(pgh_cmd(&dir).arg("init").status().expect("init").success());

    // Register project.
    let add = pgh_cmd(&dir)
        .args(["project", "add"])
        .arg(&repo_dir)
        .args(["--name", "sample-app", "--json"])
        .output()
        .expect("project add");
    assert!(
        add.status.success(),
        "stderr: {}",
        String::from_utf8_lossy(&add.stderr)
    );
    let added: serde_json::Value = serde_json::from_slice(&add.stdout).expect("add json");
    assert_eq!(added["name"], "sample-app");
    assert_eq!(added["default_branch"], "main");
    assert_eq!(added["remote_url"], "https://github.com/example/sample.git");

    // Duplicate rejected.
    let dup = pgh_cmd(&dir)
        .args(["project", "add"])
        .arg(&repo_dir)
        .args(["--name", "sample-app"])
        .output()
        .expect("dup add");
    assert!(!dup.status.success());

    // List returns 1 project.
    let list = pgh_cmd(&dir)
        .args(["project", "list", "--json"])
        .output()
        .expect("project list");
    assert!(list.status.success());
    let list_val: serde_json::Value = serde_json::from_slice(&list.stdout).expect("list json");
    assert_eq!(list_val.as_array().map(|a| a.len()), Some(1));

    // Info reports clean tree and 1 ignored entry (.env).
    let info = pgh_cmd(&dir)
        .args(["project", "info", "sample-app", "--json"])
        .output()
        .expect("project info");
    assert!(info.status.success());
    let info_val: serde_json::Value = serde_json::from_slice(&info.stdout).expect("info json");
    assert_eq!(info_val["git"]["branch"], "main");
    assert_eq!(info_val["git"]["is_dirty"], false);
    assert_eq!(info_val["ignored_count"], 1);

    // Dirty tree detected.
    std::fs::write(repo_dir.join("notes.txt"), "untracked\n").expect("write notes");
    let dirty_info = pgh_cmd(&dir)
        .args(["project", "info", "sample-app", "--json"])
        .output()
        .expect("dirty info");
    assert!(dirty_info.status.success());
    let dirty_val: serde_json::Value =
        serde_json::from_slice(&dirty_info.stdout).expect("dirty json");
    assert_eq!(dirty_val["git"]["is_dirty"], true);
    assert_eq!(dirty_val["git"]["untracked_count"], 1);

    // Remove unregisters without deleting local files.
    let rem = pgh_cmd(&dir)
        .args(["project", "remove", "sample-app", "--yes", "--json"])
        .output()
        .expect("project remove");
    assert!(rem.status.success());
    let rem_val: serde_json::Value = serde_json::from_slice(&rem.stdout).expect("remove json");
    assert_eq!(rem_val["removed"], true);
    assert_eq!(rem_val["local_files_deleted"], false);
    assert!(repo_dir.join("README.md").exists());
    assert!(repo_dir.join(".env").exists());
}

#[test]
fn sync_pushes_to_bare_remote_and_verifies_head_match() {
    let dir = TempDir::new().expect("tempdir");
    let bare_dir = dir.path().join("remote.git");
    let work_dir = dir.path().join("work");
    std::fs::create_dir_all(&bare_dir).expect("mkdir bare");
    std::fs::create_dir_all(&work_dir).expect("mkdir work");

    let run_git = |cwd: &std::path::Path, args: &[&str]| {
        let out = Command::new("git")
            .current_dir(cwd)
            .args(args)
            .output()
            .expect("git");
        assert!(
            out.status.success(),
            "git {:?} failed: {}",
            args,
            String::from_utf8_lossy(&out.stderr)
        );
    };

    run_git(&bare_dir, &["init", "--bare", "-b", "main"]);
    run_git(&work_dir, &["init", "-b", "main"]);
    run_git(&work_dir, &["config", "user.name", "Test User"]);
    run_git(&work_dir, &["config", "user.email", "test@example.com"]);
    run_git(
        &work_dir,
        &["remote", "add", "origin", &bare_dir.display().to_string()],
    );
    std::fs::write(work_dir.join("app.rs"), "fn main() {}\n").expect("write app");
    run_git(&work_dir, &["add", "app.rs"]);
    run_git(&work_dir, &["commit", "-m", "init"]);

    assert!(pgh_cmd(&dir).arg("init").status().expect("init").success());
    let sync = pgh_cmd(&dir)
        .args(["sync"])
        .arg(&work_dir)
        .args(["--push", "--json"])
        .output()
        .expect("pgh sync --push");
    assert!(
        sync.status.success(),
        "stderr: {}",
        String::from_utf8_lossy(&sync.stderr)
    );
    let val: serde_json::Value = serde_json::from_slice(&sync.stdout).expect("sync json");
    assert_eq!(val["in_sync"], true);
    assert_eq!(val["is_dirty"], false);
    assert_eq!(val["local_head"], val["remote_head"]);
}

#[test]
fn full_cli_vault_backup_verify_delete_and_recovery_restore() {
    let dir = TempDir::new().expect("tempdir");
    let repo_dir = dir.path().join("vault-app");
    std::fs::create_dir_all(&repo_dir).expect("mkdir");

    let run_git = |args: &[&str]| {
        let out = Command::new("git")
            .current_dir(&repo_dir)
            .args(args)
            .output()
            .expect("git");
        assert!(out.status.success());
    };
    run_git(&["init", "-b", "main"]);
    run_git(&["config", "user.name", "Test User"]);
    run_git(&["config", "user.email", "test@example.com"]);
    std::fs::write(repo_dir.join(".gitignore"), ".env\n").expect("write gitignore");
    std::fs::write(repo_dir.join("main.rs"), "fn main() {}\n").expect("write main.rs");
    std::fs::write(repo_dir.join(".env"), "TOP_SECRET=pgh-roundtrip-ok\n").expect("write env");
    run_git(&["add", ".gitignore", "main.rs"]);
    run_git(&["commit", "-m", "initial"]);

    // Ignored scan classifies .env as important.
    let scan = pgh_cmd(&dir)
        .args(["ignored", "scan"])
        .arg(&repo_dir)
        .arg("--json")
        .output()
        .expect("ignored scan");
    assert!(scan.status.success());
    let scan_val: serde_json::Value = serde_json::from_slice(&scan.stdout).expect("scan json");
    assert_eq!(scan_val["important"].as_array().map(|a| a.len()), Some(1));

    // Init vault.
    let vinit = pgh_cmd(&dir)
        .env("PROGIT_VAULT_PASSPHRASE", "cli-test-passphrase-123")
        .args(["vault", "init"])
        .arg(&repo_dir)
        .arg("--json")
        .output()
        .expect("vault init");
    assert!(
        vinit.status.success(),
        "stderr: {}",
        String::from_utf8_lossy(&vinit.stderr)
    );
    let vinit_val: serde_json::Value = serde_json::from_slice(&vinit.stdout).expect("vinit json");
    let recovery = vinit_val["recovery_phrase"]
        .as_str()
        .expect("recovery phrase")
        .to_string();

    // Encrypted backup.
    let backup = pgh_cmd(&dir)
        .env("PROGIT_VAULT_PASSPHRASE", "cli-test-passphrase-123")
        .args(["backup"])
        .arg(&repo_dir)
        .arg("--json")
        .output()
        .expect("backup");
    assert!(
        backup.status.success(),
        "stderr: {}",
        String::from_utf8_lossy(&backup.stderr)
    );
    let backup_val: serde_json::Value =
        serde_json::from_slice(&backup.stdout).expect("backup json");
    assert_eq!(backup_val["file_count"], 1);

    // Verify with passphrase.
    let verify = pgh_cmd(&dir)
        .env("PROGIT_VAULT_PASSPHRASE", "cli-test-passphrase-123")
        .args(["vault", "verify"])
        .arg(&repo_dir)
        .arg("--json")
        .output()
        .expect("verify");
    assert!(verify.status.success());
    let verify_val: serde_json::Value =
        serde_json::from_slice(&verify.stdout).expect("verify json");
    assert_eq!(verify_val["ok"], true);

    // Delete plaintext .env and restore using ONLY the 24-word recovery phrase.
    std::fs::remove_file(repo_dir.join(".env")).expect("remove .env");
    assert!(!repo_dir.join(".env").exists());

    let restore = pgh_cmd(&dir)
        .env("PROGIT_RECOVERY_PHRASE", &recovery)
        .args(["restore"])
        .arg(&repo_dir)
        .args(["--recovery", "--json"])
        .output()
        .expect("restore");
    assert!(
        restore.status.success(),
        "stderr: {}",
        String::from_utf8_lossy(&restore.stderr)
    );
    let restored = std::fs::read_to_string(repo_dir.join(".env")).expect("read restored .env");
    assert_eq!(restored, "TOP_SECRET=pgh-roundtrip-ok\n");
}

#[test]
fn import_registry_workspace_scan_and_piped_no_args_help() {
    let dir = TempDir::new().expect("tempdir");
    let ws = dir.path().join("workspace");
    std::fs::create_dir_all(ws.join("local-app")).expect("mkdir local-app");
    std::fs::create_dir_all(ws.join("unregistered-app")).expect("mkdir unregistered-app");

    let reg_file = ws.join("projects_registry.json");
    std::fs::write(
        &reg_file,
        r#"{
            "Main": [
                { "Folder": "local-app", "App": "Local App", "Desc": "On disk", "Vis": "PRIVATE", "Url": "https://github.com/example/local-app.git" },
                { "Folder": "cloud-app", "App": "Cloud App", "Desc": "Not cloned", "Vis": "PUBLIC", "Url": "https://github.com/example/cloud-app.git" }
            ],
            "Extra": [
                { "Folder": "old-mirror", "App": "Old Mirror", "Desc": "Archived", "Vis": "UPSTREAM", "Url": "https://github.com/example/old-mirror.git" }
            ]
        }"#,
    )
    .expect("write registry");

    let imp = pgh_cmd(&dir)
        .args(["import-registry"])
        .arg(&reg_file)
        .arg("--json")
        .output()
        .expect("import-registry");
    assert!(
        imp.status.success(),
        "stderr: {}",
        String::from_utf8_lossy(&imp.stderr)
    );
    let imp_val: serde_json::Value = serde_json::from_slice(&imp.stdout).expect("imp json");
    assert_eq!(imp_val["inserted"], 3);
    assert_eq!(imp_val["local_count"], 1);
    assert_eq!(imp_val["cloud_count"], 2);

    // Re-import is idempotent (0 inserted, 3 updated).
    let imp2 = pgh_cmd(&dir)
        .args(["import-registry"])
        .arg(&reg_file)
        .arg("--json")
        .output()
        .expect("re-import");
    assert!(imp2.status.success());
    let imp2_val: serde_json::Value = serde_json::from_slice(&imp2.stdout).expect("imp2 json");
    assert_eq!(imp2_val["inserted"], 0);
    assert_eq!(imp2_val["updated"], 3);

    // Workspace scan detects unregistered-app and ignores registered ones.
    let scan = pgh_cmd(&dir)
        .args(["workspace", "scan", "--json"])
        .output()
        .expect("workspace scan");
    assert!(scan.status.success());
    let scan_val: serde_json::Value = serde_json::from_slice(&scan.stdout).expect("scan json");
    let list = scan_val[0]["unregistered"]
        .as_array()
        .expect("unregistered array");
    assert_eq!(list.len(), 1);
    assert_eq!(list[0], "unregistered-app");

    // Running `pgh` with piped stdin (non-TTY) prints help and exits 0 without hanging.
    let no_args = pgh_cmd(&dir).output().expect("pgh no args");
    assert!(no_args.status.success());
    let help = String::from_utf8_lossy(&no_args.stdout);
    assert!(help.contains("Usage: pgh"));
}
