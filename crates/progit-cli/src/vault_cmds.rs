//! Handlers for `pgh ignored`, `pgh vault`, `pgh backup`, and `pgh restore`.

use std::io::{self, Write};
use std::path::PathBuf;

use anyhow::{bail, Result};
use secrecy::{ExposeSecret, SecretString};
use serde::Serialize;

use progit_backup::{create_backup, verify_backup, DEFAULT_CHUNK_SIZE_BYTES};
use progit_config::{load_or_default, Config};
use progit_core::{AppPaths, ExitCode};
use progit_git::GitCli;
use progit_restore::restore_backup;
use progit_storage::Database;
use progit_vault::{classify_ignored_path, ClassifiedIgnored, IgnoredClass, Vault};

fn resolve_target_path(paths: &AppPaths, ident: Option<&str>) -> Result<(Config, PathBuf)> {
    let config = load_or_default(&paths.config_file).unwrap_or_else(|_| Config::default());
    let path = if let Some(raw) = ident {
        let db_path = config
            .storage
            .database_path
            .clone()
            .unwrap_or_else(|| paths.database_file.clone());
        if db_path.exists() {
            if let Ok(db) = Database::open(&db_path) {
                if let Ok(Some(proj)) = db.find_project(raw) {
                    return Ok((config, PathBuf::from(proj.local_path)));
                }
            }
        }
        PathBuf::from(raw)
    } else {
        std::env::current_dir()?
    };
    Ok((config, path))
}

fn read_secret(env_var: &str, prompt: &str) -> Result<SecretString> {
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

#[derive(Serialize)]
struct IgnoredScanReport {
    root_path: String,
    important: Vec<ClassifiedIgnored>,
    regenerable: Vec<ClassifiedIgnored>,
    unknown: Vec<ClassifiedIgnored>,
}

pub fn cmd_ignored_scan(paths: &AppPaths, project: Option<&str>, json: bool) -> Result<ExitCode> {
    let (config, target) = resolve_target_path(paths, project)?;
    let git = GitCli::new(config.git.binary_path);
    let root = git.repo_root(&target)?;
    let ignored = git.list_ignored_files(&root)?;

    let mut important = Vec::new();
    let mut regenerable = Vec::new();
    let mut unknown = Vec::new();

    for entry in ignored {
        let classified = classify_ignored_path(&entry);
        match classified.class {
            IgnoredClass::Important => important.push(classified),
            IgnoredClass::Regenerable => regenerable.push(classified),
            IgnoredClass::Unknown => unknown.push(classified),
        }
    }

    if json {
        let report = IgnoredScanReport {
            root_path: root.display().to_string(),
            important,
            regenerable,
            unknown,
        };
        println!("{}", serde_json::to_string_pretty(&report)?);
    } else {
        println!("Ignored-file scan: {}", root.display());
        println!("  Important ({}):", important.len());
        for i in &important {
            println!("    + {}", i.path);
        }
        println!("  Regenerable ({}):", regenerable.len());
        for r in &regenerable {
            println!("    - {}", r.path);
        }
        println!("  Unknown / review ({}):", unknown.len());
        for u in &unknown {
            println!("    ? {}", u.path);
        }
    }

    Ok(ExitCode::Success)
}

pub fn cmd_vault_init(paths: &AppPaths, project: Option<&str>, json: bool) -> Result<ExitCode> {
    let (config, target) = resolve_target_path(paths, project)?;
    let git = GitCli::new(config.git.binary_path);
    let root = git.repo_root(&target)?;
    let vault = Vault::at_project(&root);

    let pass = read_secret("PROGIT_VAULT_PASSPHRASE", "Enter new vault passphrase")?;
    let (header, recovery_phrase) = vault.init(&pass, None)?;

    if json {
        println!(
            "{}",
            serde_json::to_string_pretty(&serde_json::json!({
                "vault_id": header.vault_id,
                "vault_dir": vault.vault_dir,
                "cipher_suite": header.cipher_suite,
                "recovery_phrase": recovery_phrase.expose_secret(),
                "warning": "Store the recovery phrase offline. ProGit never saves it to disk."
            }))?
        );
    } else {
        println!(
            "Initialized encrypted vault at {}",
            vault.vault_dir.display()
        );
        println!("  Vault ID: {}", header.vault_id);
        println!("  Cipher:   {}", header.cipher_suite);
        println!("\nIMPORTANT — Save your 24-word recovery phrase offline (NOT in Git):");
        println!("  {}", recovery_phrase.expose_secret());
    }

    Ok(ExitCode::Success)
}

pub fn cmd_vault_status(paths: &AppPaths, project: Option<&str>, json: bool) -> Result<ExitCode> {
    let (_config, target) = resolve_target_path(paths, project)?;
    let vault = Vault::at_project(&target);
    let status = vault.status();

    if json {
        println!("{}", serde_json::to_string_pretty(&status)?);
    } else if !status.initialized {
        println!(
            "No ProGit vault initialized at {}",
            status.vault_dir.display()
        );
    } else {
        println!("Vault: {}", status.vault_dir.display());
        println!("  ID:        {}", status.vault_id.as_deref().unwrap_or("-"));
        println!("  Format:    v{}", status.format_version.unwrap_or(0));
        println!(
            "  Cipher:    {}",
            status.cipher_suite.as_deref().unwrap_or("-")
        );
        println!("  Key slots: {}", status.key_slot_count);
        println!("  Manifests: {}", status.manifest_count);
        println!("  Objects:   {}", status.object_count);
    }

    Ok(ExitCode::Success)
}

pub fn cmd_vault_verify(
    paths: &AppPaths,
    project: Option<&str>,
    backup_id: Option<&str>,
    use_recovery: bool,
    json: bool,
) -> Result<ExitCode> {
    let (_config, target) = resolve_target_path(paths, project)?;
    let vault = Vault::at_project(&target);
    let vk = if use_recovery {
        let phrase = read_secret("PROGIT_RECOVERY_PHRASE", "Enter 24-word recovery phrase")?;
        vault.unlock_with_recovery(phrase.expose_secret())?.1
    } else {
        let pass = read_secret("PROGIT_VAULT_PASSPHRASE", "Enter vault passphrase")?;
        vault.unlock_with_passphrase(&pass)?.1
    };

    let target_id = match backup_id {
        Some(id) => id.to_string(),
        None => vault
            .list_manifests()
            .last()
            .cloned()
            .ok_or_else(|| anyhow::anyhow!("no backup manifests found in vault"))?,
    };

    let report = verify_backup(&vault, &vk, &target_id);
    if json {
        println!("{}", serde_json::to_string_pretty(&report)?);
    } else if report.ok {
        println!(
            "Verification OK: {} ({} files, {} chunks)",
            report.backup_id, report.files_checked, report.chunks_checked
        );
    } else {
        println!("Verification FAILED: {}", report.backup_id);
        for err in &report.errors {
            println!("  - {err}");
        }
    }

    if report.ok {
        Ok(ExitCode::Success)
    } else {
        Ok(ExitCode::VerificationFailed)
    }
}

pub fn cmd_vault_rotate_passphrase(
    paths: &AppPaths,
    project: Option<&str>,
    json: bool,
) -> Result<ExitCode> {
    let (_config, target) = resolve_target_path(paths, project)?;
    let vault = Vault::at_project(&target);
    let current = read_secret("PROGIT_VAULT_PASSPHRASE", "Enter current vault passphrase")?;
    let next = read_secret("PROGIT_NEW_VAULT_PASSPHRASE", "Enter new vault passphrase")?;
    let header = vault.rotate_passphrase(&current, &next, None)?;

    if json {
        println!(
            "{}",
            serde_json::to_string_pretty(&serde_json::json!({
                "vault_id": header.vault_id,
                "rotated": true,
                "key_slot_count": header.key_slots.len()
            }))?
        );
    } else {
        println!(
            "Rotated passphrase slot for vault {} (recovery slot unchanged).",
            header.vault_id
        );
    }

    Ok(ExitCode::Success)
}

pub fn cmd_backup(paths: &AppPaths, project: Option<&str>, json: bool) -> Result<ExitCode> {
    let (config, target) = resolve_target_path(paths, project)?;
    let git = GitCli::new(config.git.binary_path);
    let repo_status = git.inspect_repo(&target)?;
    let vault = Vault::at_project(&repo_status.root_path);

    let pass = read_secret("PROGIT_VAULT_PASSPHRASE", "Enter vault passphrase")?;
    let (_header, vk) = vault.unlock_with_passphrase(&pass)?;

    let ignored = git.list_ignored_files(&repo_status.root_path)?;
    let important_paths: Vec<String> = ignored
        .into_iter()
        .filter(|p| {
            let full = repo_status.root_path.join(p);
            full.is_file() && classify_ignored_path(p).class == IgnoredClass::Important
        })
        .collect();

    if important_paths.is_empty() {
        bail!("no important Git-ignored files found to back up");
    }

    let report = create_backup(
        &vault,
        &vk,
        repo_status.head_oid,
        &important_paths,
        DEFAULT_CHUNK_SIZE_BYTES,
    )?;

    if json {
        println!("{}", serde_json::to_string_pretty(&report)?);
    } else {
        println!(
            "Created encrypted backup {}: {} file(s), {} byte(s), {} chunk(s)",
            report.backup_id, report.file_count, report.total_plaintext_bytes, report.chunk_count
        );
        for warn in &report.warnings {
            println!("  WARN: {warn}");
        }
    }

    Ok(ExitCode::Success)
}

pub fn cmd_restore(
    paths: &AppPaths,
    project: &str,
    backup_id: Option<&str>,
    dest: Option<PathBuf>,
    use_recovery: bool,
    json: bool,
) -> Result<ExitCode> {
    let (_config, target) = resolve_target_path(paths, Some(project))?;
    let vault = Vault::at_project(&target);
    let vk = if use_recovery {
        let phrase = read_secret("PROGIT_RECOVERY_PHRASE", "Enter 24-word recovery phrase")?;
        vault.unlock_with_recovery(phrase.expose_secret())?.1
    } else {
        let pass = read_secret("PROGIT_VAULT_PASSPHRASE", "Enter vault passphrase")?;
        vault.unlock_with_passphrase(&pass)?.1
    };

    let target_id = match backup_id {
        Some(id) => id.to_string(),
        None => vault
            .list_manifests()
            .last()
            .cloned()
            .ok_or_else(|| anyhow::anyhow!("no backup manifests found in vault"))?,
    };
    let dest_root = dest.unwrap_or_else(|| target.clone());
    let report = restore_backup(&vault, &vk, &target_id, &dest_root)?;

    if json {
        println!("{}", serde_json::to_string_pretty(&report)?);
    } else {
        println!(
            "Restored {} file(s) ({} byte(s)) to {}",
            report.files_restored,
            report.total_bytes_restored,
            dest_root.display()
        );
    }

    Ok(ExitCode::Success)
}
