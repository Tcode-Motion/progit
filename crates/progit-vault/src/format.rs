//! Encrypted `.progit/` vault format, headers, manifests, key slots, and path guards.

use std::path::{Component, Path, PathBuf};

use base64::engine::general_purpose::STANDARD as BASE64;
use base64::Engine;
use secrecy::SecretString;
use serde::{Deserialize, Serialize};
use uuid::Uuid;

use progit_core::platform::{ensure_private_dir, write_file_atomic};
use progit_core::time::utc_now_rfc3339;
use progit_core::{ProGitError, Result};
use progit_security::{
    decrypt_envelope, derive_key_argon2id, encrypt_envelope, generate_recovery_phrase,
    normalize_recovery_phrase, KdfParams, SecretKey,
};

/// Current `.progit/` vault format version.
pub const VAULT_FORMAT_VERSION: u32 = 1;
/// Directory name placed inside managed project repositories.
pub const VAULT_DIR_NAME: &str = ".progit";
/// Public non-sensitive header filename inside `.progit/`.
pub const VAULT_HEADER_FILE: &str = "vault.json";
/// Subdirectory holding encrypted backup manifests.
pub const MANIFESTS_DIR_NAME: &str = "manifests";
/// Subdirectory holding content-addressed encrypted object blobs.
pub const OBJECTS_DIR_NAME: &str = "objects";

/// Type of key-encryption-key slot wrapping the Vault Root Key (VK).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum KeySlotKind {
    /// Wrapped using a user-supplied passphrase via Argon2id.
    Passphrase,
    /// Wrapped using the 24-word BIP-39 recovery phrase via Argon2id.
    Recovery,
}

/// Wrapped Vault Root Key slot stored in `.progit/vault.json`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct KeySlot {
    /// Unique slot UUID.
    pub slot_id: String,
    /// Slot kind (`passphrase` or `recovery`).
    pub kind: KeySlotKind,
    /// Argon2id parameters & random salt for this slot.
    pub kdf: KdfParams,
    /// Base64-encoded `PGT1` envelope encrypting the 32-byte Vault Root Key.
    pub wrapped_vk_b64: String,
    /// RFC 3339 creation timestamp.
    pub created_at: String,
}

/// Public non-sensitive header stored at `.progit/vault.json`.
///
/// Never contains filenames, local paths, tokens, plaintext keys, or recovery phrases.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct VaultHeader {
    /// Vault format version (`1`).
    pub format_version: u32,
    /// Unique vault UUID bound into AEAD Associated Data.
    pub vault_id: String,
    /// Active cipher suite name.
    pub cipher_suite: String,
    /// Key slots capable of unwrapping the Vault Root Key.
    pub key_slots: Vec<KeySlot>,
    /// RFC 3339 creation timestamp.
    pub created_at: String,
}

/// Reference to an encrypted chunk stored under `.progit/objects/`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ChunkRef {
    /// Object identifier (SHA-256 hex of ciphertext envelope).
    pub object_id: String,
    /// SHA-256 hex of the stored ciphertext envelope.
    pub ciphertext_sha256: String,
    /// Byte offset in the original plaintext file.
    pub offset: u64,
    /// Plaintext byte length represented by this chunk.
    pub length: u64,
}

/// Metadata for a single encrypted file inside a decrypted manifest.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ManifestEntry {
    /// Normalized strictly-relative POSIX path (no `..`, no absolute prefix).
    pub relative_path: String,
    /// Total plaintext byte length.
    pub size_bytes: u64,
    /// SHA-256 hex of the original plaintext file.
    pub plaintext_sha256: String,
    /// Optional POSIX permission mode.
    pub unix_mode: Option<u32>,
    /// Ordered chunks that reconstruct the file.
    pub chunks: Vec<ChunkRef>,
}

/// Decrypted backup manifest stored encrypted at `.progit/manifests/<backup_id>.enc`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct BackupManifest {
    /// Manifest schema version (`1`).
    pub manifest_version: u32,
    /// Unique backup snapshot UUID.
    pub backup_id: String,
    /// Owning vault UUID (must match `vault.json`).
    pub vault_id: String,
    /// Optional preceding backup snapshot UUID.
    pub parent_backup_id: Option<String>,
    /// Source Git commit SHA associated with this snapshot.
    pub git_commit: Option<String>,
    /// RFC 3339 timestamp when snapshot was created.
    pub created_at: String,
    /// Backed-up file entries.
    pub entries: Vec<ManifestEntry>,
}

/// Non-sensitive summary returned by `pgh vault status`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct VaultStatus {
    /// Whether `.progit/vault.json` exists.
    pub initialized: bool,
    /// Path to the `.progit/` directory.
    pub vault_dir: PathBuf,
    /// Vault UUID, if initialized.
    pub vault_id: Option<String>,
    /// Format version, if initialized.
    pub format_version: Option<u32>,
    /// Cipher suite name, if initialized.
    pub cipher_suite: Option<String>,
    /// Number of key slots (`passphrase` / `recovery`).
    pub key_slot_count: usize,
    /// Number of encrypted manifests present.
    pub manifest_count: usize,
    /// Number of encrypted object files present.
    pub object_count: usize,
}

/// Validate a manifest entry relative path against path traversal and Windows reserved names.
pub fn validate_safe_relative_path(raw: &str) -> Result<String> {
    let normalized = raw.replace('\\', "/");
    if normalized.is_empty() || normalized.starts_with('/') {
        return Err(ProGitError::Validation(format!(
            "unsafe absolute or empty path in manifest: '{raw}'"
        )));
    }
    // Reject Windows drive prefixes like `C:...`
    let bytes = normalized.as_bytes();
    if bytes.len() >= 2 && bytes[0].is_ascii_alphabetic() && bytes[1] == b':' {
        return Err(ProGitError::Validation(format!(
            "unsafe drive-prefixed path in manifest: '{raw}'"
        )));
    }

    let path = Path::new(&normalized);
    let mut clean_parts = Vec::new();
    for comp in path.components() {
        match comp {
            Component::Normal(s) => {
                let s_str = s.to_string_lossy();
                let stem = s_str
                    .split('.')
                    .next()
                    .unwrap_or_default()
                    .to_ascii_uppercase();
                if matches!(
                    stem.as_str(),
                    "CON"
                        | "PRN"
                        | "AUX"
                        | "NUL"
                        | "COM1"
                        | "COM2"
                        | "COM3"
                        | "COM4"
                        | "COM5"
                        | "COM6"
                        | "COM7"
                        | "COM8"
                        | "COM9"
                        | "LPT1"
                        | "LPT2"
                        | "LPT3"
                        | "LPT4"
                        | "LPT5"
                        | "LPT6"
                        | "LPT7"
                        | "LPT8"
                        | "LPT9"
                ) {
                    return Err(ProGitError::Validation(format!(
                        "Windows reserved device name in manifest path: '{raw}'"
                    )));
                }
                clean_parts.push(s_str.into_owned());
            }
            Component::CurDir => {}
            Component::ParentDir | Component::RootDir | Component::Prefix(_) => {
                return Err(ProGitError::Validation(format!(
                    "path traversal rejected in manifest path: '{raw}'"
                )));
            }
        }
    }

    if clean_parts.is_empty() {
        return Err(ProGitError::Validation(format!(
            "manifest path resolved empty: '{raw}'"
        )));
    }

    Ok(clean_parts.join("/"))
}

/// Handle to a `.progit/` encrypted vault directory inside a managed project.
#[derive(Debug, Clone)]
pub struct Vault {
    /// Root path of the managed project.
    pub project_root: PathBuf,
    /// Path to `<project_root>/.progit`.
    pub vault_dir: PathBuf,
}

impl Vault {
    /// Open a vault handle targeting `<project_root>/.progit`.
    pub fn at_project(project_root: &Path) -> Self {
        Self {
            project_root: project_root.to_path_buf(),
            vault_dir: project_root.join(VAULT_DIR_NAME),
        }
    }

    /// Return the path to `vault.json`.
    pub fn header_path(&self) -> PathBuf {
        self.vault_dir.join(VAULT_HEADER_FILE)
    }

    /// Return the path to `.progit/manifests/`.
    pub fn manifests_dir(&self) -> PathBuf {
        self.vault_dir.join(MANIFESTS_DIR_NAME)
    }

    /// Return the path to `.progit/objects/`.
    pub fn objects_dir(&self) -> PathBuf {
        self.vault_dir.join(OBJECTS_DIR_NAME)
    }

    /// Return the path where an encrypted object blob is stored.
    pub fn object_path(&self, object_id: &str) -> PathBuf {
        let prefix = object_id.get(..2).unwrap_or("00");
        self.objects_dir()
            .join(prefix)
            .join(format!("{object_id}.enc"))
    }

    /// Return the path where an encrypted manifest is stored.
    pub fn manifest_path(&self, backup_id: &str) -> PathBuf {
        self.manifests_dir().join(format!("{backup_id}.enc"))
    }

    /// Initialize a new encrypted `.progit/` vault with both passphrase and 24-word recovery slots.
    ///
    /// Returns `(header, recovery_phrase)`. The recovery phrase is **never** written to disk.
    pub fn init(
        &self,
        passphrase: &SecretString,
        kdf_params: Option<KdfParams>,
    ) -> Result<(VaultHeader, SecretString)> {
        if self.header_path().exists() {
            return Err(ProGitError::Validation(format!(
                "vault already initialized at '{}'",
                self.vault_dir.display()
            )));
        }

        ensure_private_dir(&self.vault_dir)?;
        ensure_private_dir(&self.manifests_dir())?;
        ensure_private_dir(&self.objects_dir())?;

        let vault_id = Uuid::new_v4().to_string();
        let vk = SecretKey::generate();
        let recovery_phrase = generate_recovery_phrase();
        let now = utc_now_rfc3339();

        let pass_kdf = kdf_params
            .clone()
            .unwrap_or_else(KdfParams::generate_default);
        let rec_kdf = match kdf_params {
            Some(p) => KdfParams::generate(p.memory_kib, p.iterations, p.parallelism),
            None => KdfParams::generate_default(),
        };

        let pass_slot = wrap_vk_slot(
            &vault_id,
            KeySlotKind::Passphrase,
            passphrase,
            pass_kdf,
            &vk,
            &now,
        )?;
        let rec_slot = wrap_vk_slot(
            &vault_id,
            KeySlotKind::Recovery,
            &recovery_phrase,
            rec_kdf,
            &vk,
            &now,
        )?;

        let header = VaultHeader {
            format_version: VAULT_FORMAT_VERSION,
            vault_id,
            cipher_suite: "xchacha20-poly1305".to_string(),
            key_slots: vec![pass_slot, rec_slot],
            created_at: now,
        };

        let json = serde_json::to_vec_pretty(&header)
            .map_err(|err| ProGitError::Process(format!("failed serializing vault.json: {err}")))?;
        write_file_atomic(&self.header_path(), &json)?;

        let notice = b"This directory is an encrypted ProGit vault. Do not commit plaintext secrets or recovery phrases.\n";
        let _ = write_file_atomic(&self.vault_dir.join("README.txt"), notice);

        Ok((header, recovery_phrase))
    }

    /// Load and validate `.progit/vault.json`.
    pub fn load_header(&self) -> Result<VaultHeader> {
        let path = self.header_path();
        if !path.exists() {
            return Err(ProGitError::Validation(format!(
                "no ProGit vault found at '{}'",
                self.vault_dir.display()
            )));
        }
        let raw = std::fs::read_to_string(&path)?;
        let header: VaultHeader = serde_json::from_str(&raw)
            .map_err(|err| ProGitError::Validation(format!("corrupt vault.json: {err}")))?;
        if header.format_version != VAULT_FORMAT_VERSION {
            return Err(ProGitError::Validation(format!(
                "unsupported vault format_version {}",
                header.format_version
            )));
        }
        Ok(header)
    }

    /// Unwrap the Vault Root Key using a passphrase.
    pub fn unlock_with_passphrase(
        &self,
        passphrase: &SecretString,
    ) -> Result<(VaultHeader, SecretKey)> {
        let header = self.load_header()?;
        let vk = unwrap_vk_from_slots(&header, KeySlotKind::Passphrase, passphrase)?;
        Ok((header, vk))
    }

    /// Unwrap the Vault Root Key using the 24-word BIP-39 recovery phrase.
    pub fn unlock_with_recovery(&self, phrase: &str) -> Result<(VaultHeader, SecretKey)> {
        let normalized = normalize_recovery_phrase(phrase)?;
        let header = self.load_header()?;
        let vk = unwrap_vk_from_slots(&header, KeySlotKind::Recovery, &normalized)?;
        Ok((header, vk))
    }

    /// Rotate the passphrase key slot by re-wrapping the existing Vault Root Key
    /// with a fresh Argon2id salt and new passphrase. Leaves the recovery slot intact.
    pub fn rotate_passphrase(
        &self,
        current_passphrase: &SecretString,
        new_passphrase: &SecretString,
        kdf_params: Option<KdfParams>,
    ) -> Result<VaultHeader> {
        let (mut header, vk) = self.unlock_with_passphrase(current_passphrase)?;
        let now = utc_now_rfc3339();
        let new_kdf = kdf_params.unwrap_or_else(KdfParams::generate_default);
        let new_slot = wrap_vk_slot(
            &header.vault_id,
            KeySlotKind::Passphrase,
            new_passphrase,
            new_kdf,
            &vk,
            &now,
        )?;
        header
            .key_slots
            .retain(|s| s.kind != KeySlotKind::Passphrase);
        header.key_slots.insert(0, new_slot);

        let json = serde_json::to_vec_pretty(&header)
            .map_err(|err| ProGitError::Process(format!("failed serializing vault.json: {err}")))?;
        write_file_atomic(&self.header_path(), &json)?;
        Ok(header)
    }

    /// Return a non-sensitive summary of the vault state.
    pub fn status(&self) -> VaultStatus {
        let Ok(header) = self.load_header() else {
            return VaultStatus {
                initialized: false,
                vault_dir: self.vault_dir.clone(),
                vault_id: None,
                format_version: None,
                cipher_suite: None,
                key_slot_count: 0,
                manifest_count: 0,
                object_count: 0,
            };
        };

        let manifest_count = list_manifest_ids(&self.manifests_dir()).len();
        let object_count = count_files_recursive(&self.objects_dir(), "enc");

        VaultStatus {
            initialized: true,
            vault_dir: self.vault_dir.clone(),
            vault_id: Some(header.vault_id),
            format_version: Some(header.format_version),
            cipher_suite: Some(header.cipher_suite),
            key_slot_count: header.key_slots.len(),
            manifest_count,
            object_count,
        }
    }

    /// List backup manifest IDs present in `.progit/manifests/` sorted lexicographically.
    pub fn list_manifests(&self) -> Vec<String> {
        list_manifest_ids(&self.manifests_dir())
    }
}

fn slot_aad(vault_id: &str, slot_id: &str) -> Vec<u8> {
    format!("vault:{vault_id}:slot:{slot_id}").into_bytes()
}

fn wrap_vk_slot(
    vault_id: &str,
    kind: KeySlotKind,
    secret: &SecretString,
    kdf: KdfParams,
    vk: &SecretKey,
    now: &str,
) -> Result<KeySlot> {
    let slot_id = Uuid::new_v4().to_string();
    let kek = derive_key_argon2id(secret, &kdf)?;
    let wrapped = encrypt_envelope(&kek, vk.as_bytes(), &slot_aad(vault_id, &slot_id))?;
    Ok(KeySlot {
        slot_id,
        kind,
        kdf,
        wrapped_vk_b64: BASE64.encode(wrapped),
        created_at: now.to_string(),
    })
}

fn unwrap_vk_from_slots(
    header: &VaultHeader,
    kind: KeySlotKind,
    secret: &SecretString,
) -> Result<SecretKey> {
    for slot in header.key_slots.iter().filter(|s| s.kind == kind) {
        let kek = derive_key_argon2id(secret, &slot.kdf)?;
        let wrapped = BASE64
            .decode(&slot.wrapped_vk_b64)
            .map_err(|err| ProGitError::Validation(format!("corrupt key slot base64: {err}")))?;
        if let Ok(raw_vk) =
            decrypt_envelope(&kek, &wrapped, &slot_aad(&header.vault_id, &slot.slot_id))
        {
            if raw_vk.len() == progit_security::KEY_LEN {
                let mut bytes = [0u8; progit_security::KEY_LEN];
                bytes.copy_from_slice(&raw_vk);
                return Ok(SecretKey::from_bytes(bytes));
            }
        }
    }
    Err(ProGitError::Validation(
        "failed to unlock vault: invalid credential".to_string(),
    ))
}

fn list_manifest_ids(dir: &Path) -> Vec<String> {
    let Ok(entries) = std::fs::read_dir(dir) else {
        return Vec::new();
    };
    let mut ids = Vec::new();
    for entry in entries.flatten() {
        let path = entry.path();
        if path.extension().and_then(|e| e.to_str()) == Some("enc") {
            if let Some(stem) = path.file_stem().and_then(|s| s.to_str()) {
                ids.push(stem.to_string());
            }
        }
    }
    ids.sort();
    ids
}

fn count_files_recursive(dir: &Path, ext: &str) -> usize {
    let Ok(entries) = std::fs::read_dir(dir) else {
        return 0;
    };
    let mut count = 0usize;
    for entry in entries.flatten() {
        let path = entry.path();
        if path.is_dir() {
            count += count_files_recursive(&path, ext);
        } else if path.extension().and_then(|e| e.to_str()) == Some(ext) {
            count += 1;
        }
    }
    count
}

#[cfg(test)]
mod tests {
    use super::*;
    use secrecy::ExposeSecret;

    #[test]
    fn vault_init_unlock_with_passphrase_and_recovery() {
        let dir = match tempfile::tempdir() {
            Ok(d) => d,
            Err(e) => panic!("tempdir: {e}"),
        };
        let vault = Vault::at_project(dir.path());
        assert!(!vault.status().initialized);

        let pass = SecretString::from("correct-horse-battery-staple".to_string());
        let fast_kdf = Some(KdfParams::generate(8_192, 1, 1));
        let (header, phrase) = match vault.init(&pass, fast_kdf) {
            Ok(r) => r,
            Err(e) => panic!("vault init failed: {e}"),
        };

        assert_eq!(header.key_slots.len(), 2);
        assert!(vault.status().initialized);

        let (_, vk1) = match vault.unlock_with_passphrase(&pass) {
            Ok(r) => r,
            Err(e) => panic!("passphrase unlock failed: {e}"),
        };
        let (_, vk2) = match vault.unlock_with_recovery(phrase.expose_secret()) {
            Ok(r) => r,
            Err(e) => panic!("recovery unlock failed: {e}"),
        };
        assert_eq!(vk1.as_bytes(), vk2.as_bytes());

        // Wrong passphrase rejected.
        let wrong = SecretString::from("wrong-passphrase".to_string());
        assert!(vault.unlock_with_passphrase(&wrong).is_err());

        // Recovery phrase is never persisted in vault.json.
        let header_text = std::fs::read_to_string(vault.header_path()).unwrap_or_default();
        assert!(!header_text.contains(phrase.expose_secret()));

        // Key rotation replaces passphrase slot while preserving VK and recovery slot.
        let new_pass = SecretString::from("new-rotated-passphrase-456".to_string());
        assert!(vault
            .rotate_passphrase(&pass, &new_pass, Some(KdfParams::generate(8_192, 1, 1)))
            .is_ok());
        assert!(vault.unlock_with_passphrase(&pass).is_err());
        let (_, vk_rotated) = match vault.unlock_with_passphrase(&new_pass) {
            Ok(r) => r,
            Err(e) => panic!("rotated unlock failed: {e}"),
        };
        assert_eq!(vk1.as_bytes(), vk_rotated.as_bytes());
        let (_, vk_rec_after) = match vault.unlock_with_recovery(phrase.expose_secret()) {
            Ok(r) => r,
            Err(e) => panic!("recovery unlock after rotate failed: {e}"),
        };
        assert_eq!(vk1.as_bytes(), vk_rec_after.as_bytes());
    }

    #[test]
    fn rejects_path_traversal_and_reserved_names() {
        assert_eq!(
            validate_safe_relative_path("apps/web/.env.local")
                .ok()
                .as_deref(),
            Some("apps/web/.env.local")
        );
        assert!(validate_safe_relative_path("../escape.txt").is_err());
        assert!(validate_safe_relative_path("/etc/passwd").is_err());
        assert!(validate_safe_relative_path("C:\\Windows\\System32").is_err());
        assert!(validate_safe_relative_path("dir/CON.txt").is_err());
    }
}
