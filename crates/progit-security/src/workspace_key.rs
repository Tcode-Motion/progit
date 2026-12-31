//! Zero-account 64-character Workspace Key generation, validation, and encrypted
//! cross-device workspace snapshot envelopes (`workspace.pgw`).
//!
//! Uses only `OsRng` (384 bits of entropy), `Argon2id`, and `XChaCha20-Poly1305`.
//! Never derives keys from predictable hardware IDs and never persists plaintext keys.

use base64::engine::general_purpose::{STANDARD as BASE64, URL_SAFE_NO_PAD};
use base64::Engine;
use rand::rngs::OsRng;
use rand::RngCore;
use secrecy::SecretString;
use serde::{Deserialize, Serialize};
use zeroize::{Zeroize, Zeroizing};

use progit_core::{ProGitError, Result};

use crate::{decrypt_envelope, derive_key_argon2id, encrypt_envelope, KdfParams};

/// Exact length of a ProGit Workspace Key (48 random bytes base64url-encoded = 384 bits).
pub const WORKSPACE_KEY_LEN: usize = 64;
/// Format version for `workspace.pgw` encrypted snapshot containers.
pub const WORKSPACE_SNAPSHOT_VERSION: u32 = 1;

/// Non-sensitive outer container persisted as `workspace.pgw` inside the user's
/// private `<github-user>/progit-workspace` repository.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct WorkspaceSnapshotContainer {
    /// Snapshot container format version (`1`).
    pub format_version: u32,
    /// Argon2id KDF parameters and random salt.
    pub kdf: KdfParams,
    /// Base64-encoded `PGT1` AEAD envelope encrypting the workspace JSON payload.
    pub envelope_b64: String,
}

/// Generate a fresh 64-character copy-safe Workspace Key (`[A-Za-z0-9-_]`, 384 bits entropy).
pub fn generate_workspace_key() -> SecretString {
    let mut raw = [0u8; 48];
    OsRng.fill_bytes(&mut raw);
    let encoded = URL_SAFE_NO_PAD.encode(raw);
    raw.zeroize();
    debug_assert_eq!(encoded.len(), WORKSPACE_KEY_LEN);
    SecretString::from(encoded)
}

/// Validate a user-provided 64-character Workspace Key (`[A-Za-z0-9-_]`).
pub fn validate_workspace_key(raw: &str) -> Result<SecretString> {
    let trimmed = raw.trim();
    if trimmed.len() != WORKSPACE_KEY_LEN {
        return Err(ProGitError::Validation(format!(
            "workspace key must be exactly {WORKSPACE_KEY_LEN} characters (got {})",
            trimmed.len()
        )));
    }
    if !trimmed
        .bytes()
        .all(|b| b.is_ascii_alphanumeric() || b == b'-' || b == b'_')
    {
        return Err(ProGitError::Validation(
            "workspace key contains invalid characters (expected A-Z, a-z, 0-9, '-', '_')"
                .to_string(),
        ));
    }
    Ok(SecretString::from(trimmed.to_string()))
}

fn workspace_aad(github_login: &str) -> Vec<u8> {
    format!(
        "progit-workspace:{}",
        github_login.trim().to_ascii_lowercase()
    )
    .into_bytes()
}

/// Encrypt a serialized workspace JSON payload into a `workspace.pgw` JSON container.
///
/// Binds `github_login` into AEAD Associated Data so a snapshot cannot be silently
/// replayed across different GitHub accounts.
pub fn encrypt_workspace_snapshot(
    key: &SecretString,
    plaintext_json: &[u8],
    github_login: &str,
    kdf_override: Option<KdfParams>,
) -> Result<Vec<u8>> {
    let kdf = kdf_override.unwrap_or_else(KdfParams::generate_default);
    let derived = derive_key_argon2id(key, &kdf)?;
    let aad = workspace_aad(github_login);
    let envelope = encrypt_envelope(&derived, plaintext_json, &aad)?;
    let container = WorkspaceSnapshotContainer {
        format_version: WORKSPACE_SNAPSHOT_VERSION,
        kdf,
        envelope_b64: BASE64.encode(&envelope),
    };
    serde_json::to_vec_pretty(&container).map_err(|err| {
        ProGitError::Process(format!("failed serializing workspace snapshot: {err}"))
    })
}

/// Verify and decrypt a `workspace.pgw` JSON container using `key` and matching `github_login`.
pub fn decrypt_workspace_snapshot(
    key: &SecretString,
    container_bytes: &[u8],
    github_login: &str,
) -> Result<Zeroizing<Vec<u8>>> {
    let container: WorkspaceSnapshotContainer =
        serde_json::from_slice(container_bytes).map_err(|err| {
            ProGitError::Validation(format!("invalid workspace.pgw container: {err}"))
        })?;
    if container.format_version != WORKSPACE_SNAPSHOT_VERSION {
        return Err(ProGitError::Validation(format!(
            "unsupported workspace snapshot version {}",
            container.format_version
        )));
    }
    let envelope = BASE64.decode(&container.envelope_b64).map_err(|err| {
        ProGitError::Validation(format!("invalid snapshot envelope base64: {err}"))
    })?;
    let derived = derive_key_argon2id(key, &container.kdf)?;
    let aad = workspace_aad(github_login);
    decrypt_envelope(&derived, &envelope, &aad)
}

#[cfg(test)]
mod tests {
    use super::*;
    use secrecy::ExposeSecret;

    #[test]
    fn generates_unique_valid_64_char_workspace_keys() {
        let k1 = generate_workspace_key();
        let k2 = generate_workspace_key();
        assert_eq!(k1.expose_secret().len(), WORKSPACE_KEY_LEN);
        assert_eq!(k2.expose_secret().len(), WORKSPACE_KEY_LEN);
        assert_ne!(k1.expose_secret(), k2.expose_secret());
        assert!(validate_workspace_key(k1.expose_secret()).is_ok());
        assert!(validate_workspace_key("too-short").is_err());
        let bad_char = format!("{}!", &k1.expose_secret()[..63]);
        assert!(validate_workspace_key(&bad_char).is_err());
    }

    #[test]
    fn workspace_snapshot_round_trip_and_aad_binding() {
        let key = generate_workspace_key();
        let wrong_key = generate_workspace_key();
        let payload = br#"{"projects":[{"name":"demo-app"}]}"#;

        let encrypted = match encrypt_workspace_snapshot(
            &key,
            payload,
            "Tcode-Motion",
            Some(KdfParams::generate(8_192, 1, 1)),
        ) {
            Ok(b) => b,
            Err(e) => panic!("encrypt failed: {e}"),
        };

        // Ensure plaintext project name does not appear in encrypted snapshot.
        assert!(!String::from_utf8_lossy(&encrypted).contains("demo-app"));

        // Matching key + GitHub login succeeds (case-insensitive login match).
        let dec = match decrypt_workspace_snapshot(&key, &encrypted, "tcode-motion") {
            Ok(d) => d,
            Err(e) => panic!("decrypt failed: {e}"),
        };
        assert_eq!(dec.as_slice(), payload);

        // Wrong key rejected.
        assert!(decrypt_workspace_snapshot(&wrong_key, &encrypted, "Tcode-Motion").is_err());

        // Wrong GitHub account rejected (AAD mismatch).
        assert!(decrypt_workspace_snapshot(&key, &encrypted, "other-user").is_err());
    }
}
