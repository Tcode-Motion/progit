//! `progit-backup` — End-to-end encrypted backup creation, integrity
//! verification, and safe pre-deletion verification gate.

use std::path::Path;

use serde::Serialize;
use uuid::Uuid;

use progit_core::platform::{ensure_private_dir, write_file_atomic};
use progit_core::time::utc_now_rfc3339;
use progit_core::{ProGitError, Result};
use progit_git::RepoStatus;
use progit_security::{decrypt_envelope, encrypt_envelope, sha256_hex, SecretKey};
use progit_vault::{validate_safe_relative_path, BackupManifest, ChunkRef, ManifestEntry, Vault};

/// Default chunk size (16 MiB) staying well under GitHub's 100 MiB file limit.
pub const DEFAULT_CHUNK_SIZE_BYTES: usize = 16 * 1024 * 1024;
/// Warning threshold for single encrypted object sizes (80 MiB).
pub const GITHUB_OBJECT_WARN_BYTES: usize = 80 * 1024 * 1024;

/// Summary returned after creating an encrypted backup snapshot.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct BackupReport {
    /// Created snapshot UUID.
    pub backup_id: String,
    /// Owning vault UUID.
    pub vault_id: String,
    /// Number of files encrypted.
    pub file_count: usize,
    /// Total plaintext bytes backed up.
    pub total_plaintext_bytes: u64,
    /// Total encrypted object chunks written.
    pub chunk_count: usize,
    /// Any warnings (e.g., large object nearing GitHub's 100 MiB limit).
    pub warnings: Vec<String>,
}

/// Result of verifying an encrypted backup manifest and every referenced object.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct VerifyReport {
    /// Verified snapshot UUID.
    pub backup_id: String,
    /// `true` only when manifest and all chunks decrypt cleanly and match SHA-256 hashes.
    pub ok: bool,
    /// Number of files checked.
    pub files_checked: usize,
    /// Number of encrypted chunks checked.
    pub chunks_checked: usize,
    /// List of integrity/tamper/missing-object errors detected.
    pub errors: Vec<String>,
}

/// Result of evaluating the mandatory pre-deletion verification gate (Phase 6).
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct DeletionGateReport {
    /// `true` only when every single safety condition passed.
    pub allowed: bool,
    /// Reasons blocking local deletion.
    pub blockers: Vec<String>,
    /// Verified backup IDs that passed integrity checks.
    pub verified_backup_id: Option<String>,
}

/// AAD string binding an encrypted backup manifest to its vault and backup ID.
pub fn manifest_aad(vault_id: &str, backup_id: &str) -> Vec<u8> {
    format!("vault:{vault_id}:manifest:{backup_id}").into_bytes()
}

/// AAD string binding an encrypted chunk object to its vault, path, and chunk index.
pub fn object_aad(vault_id: &str, relative_path: &str, chunk_index: usize) -> Vec<u8> {
    format!("vault:{vault_id}:path:{relative_path}:chunk:{chunk_index}").into_bytes()
}

/// Encrypt selected repository-relative files into `.progit/objects/` and write an encrypted manifest.
pub fn create_backup(
    vault: &Vault,
    vk: &SecretKey,
    git_commit: Option<String>,
    relative_paths: &[String],
    chunk_size: usize,
) -> Result<BackupReport> {
    let header = vault.load_header()?;
    let effective_chunk_size = chunk_size.max(1);
    let backup_id = Uuid::new_v4().to_string();
    let parent_backup_id = vault.list_manifests().last().cloned();
    let now = utc_now_rfc3339();

    let mut entries = Vec::with_capacity(relative_paths.len());
    let mut total_plaintext_bytes = 0u64;
    let mut chunk_count = 0usize;
    let mut warnings = Vec::new();

    for raw_rel in relative_paths {
        let rel = validate_safe_relative_path(raw_rel)?;
        let full_path = vault.project_root.join(&rel);
        if !full_path.is_file() {
            return Err(ProGitError::Validation(format!(
                "backup source file not found or not a regular file: '{}'",
                full_path.display()
            )));
        }

        let plaintext = std::fs::read(&full_path)?;
        let plaintext_sha256 = sha256_hex(&plaintext);
        let size_bytes = plaintext.len() as u64;
        total_plaintext_bytes += size_bytes;

        let mut chunks = Vec::new();
        let slice_iter: Vec<&[u8]> = if plaintext.is_empty() {
            vec![&[]]
        } else {
            plaintext.chunks(effective_chunk_size).collect()
        };

        let mut offset = 0u64;
        for (idx, chunk) in slice_iter.into_iter().enumerate() {
            let aad = object_aad(&header.vault_id, &rel, idx);
            let envelope = encrypt_envelope(vk, chunk, &aad)?;
            if envelope.len() >= GITHUB_OBJECT_WARN_BYTES {
                warnings.push(format!(
                    "encrypted chunk for '{rel}' (#{idx}) is {} bytes (approaching GitHub 100 MiB limit)",
                    envelope.len()
                ));
            }
            let object_id = sha256_hex(&envelope);
            let obj_path = vault.object_path(&object_id);
            if let Some(parent) = obj_path.parent() {
                ensure_private_dir(parent)?;
            }
            write_file_atomic(&obj_path, &envelope)?;

            chunks.push(ChunkRef {
                object_id: object_id.clone(),
                ciphertext_sha256: object_id,
                offset,
                length: chunk.len() as u64,
            });
            offset += chunk.len() as u64;
            chunk_count += 1;
        }

        #[cfg(unix)]
        let unix_mode = {
            use std::os::unix::fs::PermissionsExt;
            std::fs::metadata(&full_path)
                .ok()
                .map(|m| m.permissions().mode() & 0o777)
        };
        #[cfg(not(unix))]
        let unix_mode = None;

        entries.push(ManifestEntry {
            relative_path: rel,
            size_bytes,
            plaintext_sha256,
            unix_mode,
            chunks,
        });
    }

    let manifest = BackupManifest {
        manifest_version: 1,
        backup_id: backup_id.clone(),
        vault_id: header.vault_id.clone(),
        parent_backup_id,
        git_commit,
        created_at: now,
        entries,
    };

    let manifest_bytes = serde_json::to_vec(&manifest)
        .map_err(|err| ProGitError::Process(format!("failed serializing manifest: {err}")))?;
    let encrypted_manifest = encrypt_envelope(
        vk,
        &manifest_bytes,
        &manifest_aad(&header.vault_id, &backup_id),
    )?;
    ensure_private_dir(&vault.manifests_dir())?;
    write_file_atomic(&vault.manifest_path(&backup_id), &encrypted_manifest)?;

    Ok(BackupReport {
        backup_id,
        vault_id: header.vault_id,
        file_count: manifest.entries.len(),
        total_plaintext_bytes,
        chunk_count,
        warnings,
    })
}

/// Decrypt and load a backup manifest from `.progit/manifests/<backup_id>.enc`.
pub fn load_manifest(vault: &Vault, vk: &SecretKey, backup_id: &str) -> Result<BackupManifest> {
    let header = vault.load_header()?;
    let path = vault.manifest_path(backup_id);
    if !path.exists() {
        return Err(ProGitError::Validation(format!(
            "manifest '{}' not found",
            backup_id
        )));
    }
    let encrypted = std::fs::read(&path)?;
    let decrypted = decrypt_envelope(vk, &encrypted, &manifest_aad(&header.vault_id, backup_id))?;
    let manifest: BackupManifest = serde_json::from_slice(&decrypted)
        .map_err(|err| ProGitError::Validation(format!("corrupt manifest JSON: {err}")))?;
    if manifest.vault_id != header.vault_id {
        return Err(ProGitError::Validation(
            "manifest vault_id does not match vault.json".to_string(),
        ));
    }
    Ok(manifest)
}

/// Verify manifest authenticity, object existence, ciphertext hashes, AEAD tags,
/// and reconstructed plaintext SHA-256 digests for a single backup snapshot.
pub fn verify_backup(vault: &Vault, vk: &SecretKey, backup_id: &str) -> VerifyReport {
    let header = match vault.load_header() {
        Ok(h) => h,
        Err(err) => {
            return VerifyReport {
                backup_id: backup_id.to_string(),
                ok: false,
                files_checked: 0,
                chunks_checked: 0,
                errors: vec![err.to_string()],
            };
        }
    };

    let manifest = match load_manifest(vault, vk, backup_id) {
        Ok(m) => m,
        Err(err) => {
            return VerifyReport {
                backup_id: backup_id.to_string(),
                ok: false,
                files_checked: 0,
                chunks_checked: 0,
                errors: vec![err.to_string()],
            };
        }
    };

    let mut errors = Vec::new();
    let mut chunks_checked = 0usize;

    for entry in &manifest.entries {
        if let Err(err) = validate_safe_relative_path(&entry.relative_path) {
            errors.push(err.to_string());
            continue;
        }

        let mut reconstructed = Vec::new();
        for (idx, chunk_ref) in entry.chunks.iter().enumerate() {
            chunks_checked += 1;
            let obj_path = vault.object_path(&chunk_ref.object_id);
            if !obj_path.exists() {
                errors.push(format!(
                    "missing object '{}' for '{}' chunk #{idx}",
                    chunk_ref.object_id, entry.relative_path
                ));
                continue;
            }
            let envelope = match std::fs::read(&obj_path) {
                Ok(b) => b,
                Err(err) => {
                    errors.push(format!("failed reading '{}': {err}", obj_path.display()));
                    continue;
                }
            };
            let actual_ct_hash = sha256_hex(&envelope);
            if actual_ct_hash != chunk_ref.ciphertext_sha256 {
                errors.push(format!(
                    "ciphertext hash mismatch for object '{}' ('{}' chunk #{idx})",
                    chunk_ref.object_id, entry.relative_path
                ));
                continue;
            }
            let aad = object_aad(&header.vault_id, &entry.relative_path, idx);
            match decrypt_envelope(vk, &envelope, &aad) {
                Ok(pt) => reconstructed.extend_from_slice(&pt),
                Err(err) => errors.push(format!(
                    "decryption failed for '{}' chunk #{idx}: {err}",
                    entry.relative_path
                )),
            }
        }

        if sha256_hex(&reconstructed) != entry.plaintext_sha256 {
            errors.push(format!(
                "plaintext SHA-256 mismatch for '{}'",
                entry.relative_path
            ));
        }
    }

    VerifyReport {
        backup_id: backup_id.to_string(),
        ok: errors.is_empty(),
        files_checked: manifest.entries.len(),
        chunks_checked,
        errors,
    }
}

/// Evaluate the mandatory pre-deletion verification gate before allowing local folder deletion.
///
/// Enforces:
/// 1. Clean working tree (zero staged/unstaged/untracked/conflicted files).
/// 2. Local HEAD commit matches remote HEAD commit (no unpushed commits).
/// 3. Encrypted `.progit/` backup exists and passes full cryptographic verification.
pub fn evaluate_deletion_gate(
    repo_status: &RepoStatus,
    remote_head_oid: Option<&str>,
    vault: &Vault,
    vk: &SecretKey,
    backup_id: Option<&str>,
) -> DeletionGateReport {
    let mut blockers = Vec::new();

    if repo_status.is_dirty {
        blockers.push(format!(
            "working tree is dirty (staged {}, unstaged {}, untracked {}, conflicts {})",
            repo_status.staged_count,
            repo_status.unstaged_count,
            repo_status.untracked_count,
            repo_status.conflict_count
        ));
    }

    match (&repo_status.head_oid, remote_head_oid) {
        (None, _) => blockers.push("repository has no commits".to_string()),
        (Some(_), None) => blockers.push("remote HEAD could not be verified".to_string()),
        (Some(local), Some(remote)) if local != remote => {
            blockers.push(format!(
                "local HEAD ({local}) does not match remote HEAD ({remote})"
            ));
        }
        _ => {}
    }

    let target_backup = backup_id
        .map(str::to_string)
        .or_else(|| vault.list_manifests().last().cloned());

    let mut verified_backup_id = None;
    match target_backup {
        None => blockers.push("no encrypted .progit/ backup manifest found".to_string()),
        Some(id) => {
            let report = verify_backup(vault, vk, &id);
            if report.ok {
                verified_backup_id = Some(id);
            } else {
                blockers.push(format!(
                    "backup verification failed for '{id}': {}",
                    report.errors.join("; ")
                ));
            }
        }
    }

    DeletionGateReport {
        allowed: blockers.is_empty(),
        blockers,
        verified_backup_id,
    }
}

/// Safely calculate total bytes occupied by a directory tree (for archival dry-run previews).
pub fn directory_size_bytes(dir: &Path) -> u64 {
    let Ok(entries) = std::fs::read_dir(dir) else {
        return 0;
    };
    let mut total = 0u64;
    for entry in entries.flatten() {
        let path = entry.path();
        if path.is_dir() {
            total += directory_size_bytes(&path);
        } else if let Ok(meta) = path.metadata() {
            total += meta.len();
        }
    }
    total
}

#[cfg(test)]
mod tests {
    use super::*;
    use progit_security::KdfParams;
    use secrecy::SecretString;

    #[test]
    fn backup_verify_and_tamper_detection_end_to_end() {
        let dir = match tempfile::tempdir() {
            Ok(d) => d,
            Err(e) => panic!("tempdir: {e}"),
        };
        let env_path = dir.path().join(".env");
        assert!(std::fs::write(&env_path, "API_KEY=topsecret1234567890\n").is_ok());

        let vault = Vault::at_project(dir.path());
        let pass = SecretString::from("test-passphrase-123".to_string());
        let (_, _phrase) = match vault.init(&pass, Some(KdfParams::generate(8_192, 1, 1))) {
            Ok(r) => r,
            Err(e) => panic!("init: {e}"),
        };
        let (_, vk) = match vault.unlock_with_passphrase(&pass) {
            Ok(r) => r,
            Err(e) => panic!("unlock: {e}"),
        };

        let report = match create_backup(
            &vault,
            &vk,
            Some("deadbeef".to_string()),
            &[".env".to_string()],
            8, // force multi-chunk encryption
        ) {
            Ok(r) => r,
            Err(e) => panic!("backup: {e}"),
        };
        assert_eq!(report.file_count, 1);
        assert!(report.chunk_count >= 3);

        // Fresh backup passes full cryptographic verification.
        let ok_report = verify_backup(&vault, &vk, &report.backup_id);
        assert!(ok_report.ok, "errors: {:?}", ok_report.errors);
        assert_eq!(ok_report.files_checked, 1);

        // Corrupt a single byte in the first chunk object -> verification MUST fail.
        let manifest = match load_manifest(&vault, &vk, &report.backup_id) {
            Ok(m) => m,
            Err(e) => panic!("load_manifest: {e}"),
        };
        let first_obj = vault.object_path(&manifest.entries[0].chunks[0].object_id);
        let mut bytes = match std::fs::read(&first_obj) {
            Ok(b) => b,
            Err(e) => panic!("read obj: {e}"),
        };
        let last = bytes.len() - 1;
        bytes[last] ^= 0xFF;
        assert!(std::fs::write(&first_obj, &bytes).is_ok());

        let tampered = verify_backup(&vault, &vk, &report.backup_id);
        assert!(!tampered.ok);
        assert!(!tampered.errors.is_empty());

        // Delete object -> verification catches missing object.
        assert!(std::fs::remove_file(&first_obj).is_ok());
        let missing = verify_backup(&vault, &vk, &report.backup_id);
        assert!(!missing.ok);
        assert!(missing.errors.iter().any(|e| e.contains("missing object")));
    }
}
