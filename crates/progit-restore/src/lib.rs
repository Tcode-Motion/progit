//! `progit-restore` — Verified decryption and safe restoration of backed-up
//! Git-ignored files into their original relative paths.

use std::path::Path;

use serde::Serialize;

use progit_backup::{load_manifest, object_aad};
use progit_core::platform::write_file_atomic;
use progit_core::{ProGitError, Result};
use progit_security::{decrypt_envelope, sha256_hex, SecretKey};
use progit_vault::{validate_safe_relative_path, Vault};
use zeroize::Zeroizing;

/// Reject pre-existing symlink components along `destination_root / safe_rel`
/// so restoration cannot be redirected outside the intended destination root.
fn reject_symlink_components(destination_root: &Path, safe_rel: &str) -> Result<()> {
    let mut current = destination_root.to_path_buf();
    for component in safe_rel.split('/') {
        current.push(component);
        if let Ok(meta) = std::fs::symlink_metadata(&current) {
            if meta.file_type().is_symlink() {
                return Err(ProGitError::Validation(format!(
                    "refusing to restore through symlink component '{}'",
                    current.display()
                )));
            }
        }
    }
    Ok(())
}

/// Summary returned after restoring a backup snapshot.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct RestoreReport {
    /// Restored backup snapshot UUID.
    pub backup_id: String,
    /// Number of files verified and written.
    pub files_restored: usize,
    /// Total plaintext bytes restored.
    pub total_bytes_restored: u64,
    /// Relative paths written to the destination directory.
    pub restored_paths: Vec<String>,
}

/// Verify and restore every file recorded in `backup_id` into `destination_root`.
///
/// Rejects path traversal, absolute paths, Windows reserved names, tampered
/// ciphertexts, and SHA-256 mismatches **before** writing any destination file.
pub fn restore_backup(
    vault: &Vault,
    vk: &SecretKey,
    backup_id: &str,
    destination_root: &Path,
) -> Result<RestoreReport> {
    let header = vault.load_header()?;
    let manifest = load_manifest(vault, vk, backup_id)?;

    let mut restored_paths = Vec::with_capacity(manifest.entries.len());
    let mut total_bytes_restored = 0u64;

    for entry in &manifest.entries {
        let safe_rel = validate_safe_relative_path(&entry.relative_path)?;
        reject_symlink_components(destination_root, &safe_rel)?;
        let mut reconstructed = Zeroizing::new(Vec::with_capacity(entry.size_bytes as usize));

        for (idx, chunk_ref) in entry.chunks.iter().enumerate() {
            let obj_path = vault.object_path(&chunk_ref.object_id);
            if !obj_path.exists() {
                return Err(ProGitError::Validation(format!(
                    "missing encrypted object '{}' for '{}' chunk #{idx}",
                    chunk_ref.object_id, safe_rel
                )));
            }
            let envelope = std::fs::read(&obj_path)?;
            if sha256_hex(&envelope) != chunk_ref.ciphertext_sha256 {
                return Err(ProGitError::Validation(format!(
                    "ciphertext hash mismatch for object '{}' ('{safe_rel}' chunk #{idx})",
                    chunk_ref.object_id
                )));
            }
            let aad = object_aad(&header.vault_id, &safe_rel, idx);
            let plaintext = decrypt_envelope(vk, &envelope, &aad)?;
            reconstructed.extend_from_slice(&plaintext);
        }

        if sha256_hex(&reconstructed) != entry.plaintext_sha256 {
            return Err(ProGitError::Validation(format!(
                "plaintext SHA-256 mismatch while restoring '{safe_rel}'"
            )));
        }

        let target_path = destination_root.join(&safe_rel);
        write_file_atomic(&target_path, &reconstructed)?;

        #[cfg(unix)]
        if let Some(mode) = entry.unix_mode {
            use std::os::unix::fs::PermissionsExt;
            let mut perms = std::fs::metadata(&target_path)?.permissions();
            perms.set_mode(mode);
            std::fs::set_permissions(&target_path, perms)?;
        }

        total_bytes_restored += reconstructed.len() as u64;
        restored_paths.push(safe_rel);
    }

    Ok(RestoreReport {
        backup_id: backup_id.to_string(),
        files_restored: restored_paths.len(),
        total_bytes_restored,
        restored_paths,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use progit_backup::create_backup;
    use progit_security::KdfParams;
    use secrecy::{ExposeSecret, SecretString};

    #[test]
    fn full_backup_delete_and_recovery_restore_round_trip() {
        let src_dir = match tempfile::tempdir() {
            Ok(d) => d,
            Err(e) => panic!("tempdir: {e}"),
        };
        let nested = src_dir.path().join("config");
        assert!(std::fs::create_dir_all(&nested).is_ok());
        let original_bytes = b"SECRET_TOKEN=roundtrip-value-0123456789abcdef\n";
        assert!(std::fs::write(nested.join(".env.local"), original_bytes).is_ok());

        let vault = Vault::at_project(src_dir.path());
        let pass = SecretString::from("my-strong-pass".to_string());
        let (_, recovery_phrase) = match vault.init(&pass, Some(KdfParams::generate(8_192, 1, 1))) {
            Ok(r) => r,
            Err(e) => panic!("init: {e}"),
        };
        let (_, vk) = match vault.unlock_with_passphrase(&pass) {
            Ok(r) => r,
            Err(e) => panic!("unlock: {e}"),
        };

        let backup = match create_backup(
            &vault,
            &vk,
            Some("cafebabe".to_string()),
            &["config/.env.local".to_string()],
            10,
        ) {
            Ok(b) => b,
            Err(e) => panic!("backup: {e}"),
        };

        // Delete original plaintext file.
        assert!(std::fs::remove_file(nested.join(".env.local")).is_ok());
        assert!(!nested.join(".env.local").exists());

        // Simulate new machine recovery using ONLY the 24-word BIP-39 recovery phrase.
        let restore_dir = match tempfile::tempdir() {
            Ok(d) => d,
            Err(e) => panic!("restore tempdir: {e}"),
        };
        let (_, recovered_vk) = match vault.unlock_with_recovery(recovery_phrase.expose_secret()) {
            Ok(r) => r,
            Err(e) => panic!("recovery unlock: {e}"),
        };

        let restored =
            match restore_backup(&vault, &recovered_vk, &backup.backup_id, restore_dir.path()) {
                Ok(r) => r,
                Err(e) => panic!("restore: {e}"),
            };
        assert_eq!(restored.files_restored, 1);
        assert_eq!(restored.restored_paths, vec!["config/.env.local"]);

        let recovered_bytes = std::fs::read(restore_dir.path().join("config/.env.local"));
        assert_eq!(
            recovered_bytes.ok().as_deref(),
            Some(original_bytes.as_slice())
        );
    }
}
