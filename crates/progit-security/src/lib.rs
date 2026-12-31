//! `progit-security` — Audited client-side cryptographic primitives for ProGit.
//!
//! Uses only vetted RustCrypto and standard crates:
//! - `chacha20poly1305` (`XChaCha20-Poly1305`, 192-bit CSPRNG nonce)
//! - `argon2` (`Argon2id` memory-hard KDF)
//! - `sha2` (`SHA-256` digests)
//! - `bip39` (24-word recovery phrase with checksum)
//! - `rand::rngs::OsRng` (OS CSPRNG)
//! - `zeroize` / `secrecy` (memory clearing on drop)
//!
//! No custom cryptography and no `unsafe` code.

pub mod workspace_key;
pub use workspace_key::{
    decrypt_workspace_snapshot, encrypt_workspace_snapshot, generate_workspace_key,
    validate_workspace_key, WorkspaceSnapshotContainer, WORKSPACE_KEY_LEN,
    WORKSPACE_SNAPSHOT_VERSION,
};

use argon2::{Algorithm, Argon2, Params, Version};
use base64::engine::general_purpose::STANDARD as BASE64;
use base64::Engine;
use bip39::{Language, Mnemonic};
use chacha20poly1305::aead::{Aead, KeyInit, Payload};
use chacha20poly1305::{XChaCha20Poly1305, XNonce};
use rand::rngs::OsRng;
use rand::RngCore;
use secrecy::{ExposeSecret, SecretString};
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use zeroize::{Zeroize, ZeroizeOnDrop, Zeroizing};

use progit_core::{ProGitError, Result};

/// Magic bytes prefixing every ProGit binary encrypted envelope.
pub const ENVELOPE_MAGIC: &[u8; 4] = b"PGT1";
/// Framing format version byte.
pub const ENVELOPE_VERSION: u8 = 1;
/// Cipher suite ID byte for `XChaCha20-Poly1305`.
pub const CIPHER_SUITE_XCHACHA20_POLY1305: u8 = 1;
/// Length of a 256-bit key in bytes.
pub const KEY_LEN: usize = 32;
/// Length of an `XChaCha20-Poly1305` nonce in bytes (192 bits).
pub const XNONCE_LEN: usize = 24;
/// Default Argon2id memory cost in KiB (64 MiB).
pub const DEFAULT_ARGON2_MEMORY_KIB: u32 = 65_536;
/// Default Argon2id iteration count.
pub const DEFAULT_ARGON2_ITERATIONS: u32 = 3;
/// Default Argon2id parallelism degree.
pub const DEFAULT_ARGON2_PARALLELISM: u32 = 1;

/// A 256-bit symmetric key that is automatically zeroized when dropped.
#[derive(Clone, Zeroize, ZeroizeOnDrop)]
pub struct SecretKey([u8; KEY_LEN]);

impl SecretKey {
    /// Generate a fresh random 256-bit key from the OS CSPRNG.
    pub fn generate() -> Self {
        let mut bytes = [0u8; KEY_LEN];
        OsRng.fill_bytes(&mut bytes);
        Self(bytes)
    }

    /// Construct a key from raw bytes.
    pub fn from_bytes(bytes: [u8; KEY_LEN]) -> Self {
        Self(bytes)
    }

    /// Borrow the raw key bytes for immediate cryptographic use.
    pub fn as_bytes(&self) -> &[u8; KEY_LEN] {
        &self.0
    }
}

/// Stored Argon2id KDF parameters (non-sensitive public metadata).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct KdfParams {
    /// KDF algorithm identifier (always `"argon2id"`).
    pub algorithm: String,
    /// Memory cost in KiB.
    pub memory_kib: u32,
    /// Time cost (iterations).
    pub iterations: u32,
    /// Parallelism lanes.
    pub parallelism: u32,
    /// Base64-encoded random 16-byte salt.
    pub salt_b64: String,
}

impl KdfParams {
    /// Generate production-strength Argon2id parameters with a fresh random salt.
    pub fn generate_default() -> Self {
        Self::generate(
            DEFAULT_ARGON2_MEMORY_KIB,
            DEFAULT_ARGON2_ITERATIONS,
            DEFAULT_ARGON2_PARALLELISM,
        )
    }

    /// Generate Argon2id parameters with caller-supplied costs (used in fast unit tests).
    pub fn generate(memory_kib: u32, iterations: u32, parallelism: u32) -> Self {
        let mut salt = [0u8; 16];
        OsRng.fill_bytes(&mut salt);
        Self {
            algorithm: "argon2id".to_string(),
            memory_kib,
            iterations,
            parallelism,
            salt_b64: BASE64.encode(salt),
        }
    }
}

/// Minimum allowed Argon2id memory cost in KiB (8 MiB).
pub const MIN_ARGON2_MEMORY_KIB: u32 = 8_192;
/// Maximum allowed Argon2id memory cost in KiB (1 GiB, prevents header-driven OOM DoS).
pub const MAX_ARGON2_MEMORY_KIB: u32 = 1_048_576;
/// Minimum allowed Argon2id iteration count.
pub const MIN_ARGON2_ITERATIONS: u32 = 1;
/// Maximum allowed Argon2id iteration count (prevents header-driven CPU DoS).
pub const MAX_ARGON2_ITERATIONS: u32 = 20;
/// Maximum allowed Argon2id parallelism degree.
pub const MAX_ARGON2_PARALLELISM: u32 = 16;

/// Derive a 256-bit key encryption key (KEK) from a secret input using Argon2id.
pub fn derive_key_argon2id(secret: &SecretString, params: &KdfParams) -> Result<SecretKey> {
    if params.algorithm != "argon2id" {
        return Err(ProGitError::Validation(format!(
            "unsupported KDF algorithm '{}'",
            params.algorithm
        )));
    }
    if !(MIN_ARGON2_MEMORY_KIB..=MAX_ARGON2_MEMORY_KIB).contains(&params.memory_kib) {
        return Err(ProGitError::Validation(format!(
            "Argon2id memory_kib {} out of safe bounds ({MIN_ARGON2_MEMORY_KIB}..={MAX_ARGON2_MEMORY_KIB})",
            params.memory_kib
        )));
    }
    if !(MIN_ARGON2_ITERATIONS..=MAX_ARGON2_ITERATIONS).contains(&params.iterations) {
        return Err(ProGitError::Validation(format!(
            "Argon2id iterations {} out of safe bounds ({MIN_ARGON2_ITERATIONS}..={MAX_ARGON2_ITERATIONS})",
            params.iterations
        )));
    }
    if !(1..=MAX_ARGON2_PARALLELISM).contains(&params.parallelism) {
        return Err(ProGitError::Validation(format!(
            "Argon2id parallelism {} out of safe bounds (1..={MAX_ARGON2_PARALLELISM})",
            params.parallelism
        )));
    }
    let salt = BASE64
        .decode(&params.salt_b64)
        .map_err(|err| ProGitError::Validation(format!("invalid KDF salt base64: {err}")))?;
    if salt.len() < 8 {
        return Err(ProGitError::Validation(
            "KDF salt is shorter than 8 bytes".to_string(),
        ));
    }

    let argon_params = Params::new(
        params.memory_kib,
        params.iterations,
        params.parallelism,
        Some(KEY_LEN),
    )
    .map_err(|err| ProGitError::Validation(format!("invalid Argon2id params: {err}")))?;
    let argon = Argon2::new(Algorithm::Argon2id, Version::V0x13, argon_params);

    let mut out = [0u8; KEY_LEN];
    argon
        .hash_password_into(secret.expose_secret().as_bytes(), &salt, &mut out)
        .map_err(|err| ProGitError::Process(format!("Argon2id derivation failed: {err}")))?;
    Ok(SecretKey::from_bytes(out))
}

/// Generate a fresh 24-word BIP-39 recovery phrase (256 bits of CSPRNG entropy).
pub fn generate_recovery_phrase() -> SecretString {
    let mut entropy = [0u8; 32];
    OsRng.fill_bytes(&mut entropy);
    // 32 bytes always produces a valid 24-word English BIP-39 mnemonic.
    let mnemonic = Mnemonic::from_entropy_in(Language::English, &entropy)
        .unwrap_or_else(|_| unreachable!("32 bytes is always valid BIP-39 entropy"));
    entropy.zeroize();
    let phrase = mnemonic.to_string();
    SecretString::from(phrase)
}

/// Validate a BIP-39 recovery phrase and normalize whitespace to single spaces.
pub fn normalize_recovery_phrase(raw: &str) -> Result<SecretString> {
    let normalized = raw.split_whitespace().collect::<Vec<_>>().join(" ");
    let parsed = Mnemonic::parse_in_normalized(Language::English, &normalized)
        .map_err(|err| ProGitError::Validation(format!("invalid recovery phrase: {err}")))?;
    Ok(SecretString::from(parsed.to_string()))
}

/// Encrypt `plaintext` with `XChaCha20-Poly1305` and wrap it in a `PGT1` binary envelope.
///
/// Header bytes (`PGT1` || version || suite || nonce) are authenticated along with
/// caller-provided `context_aad` to prevent tampering or cross-vault transplant attacks.
pub fn encrypt_envelope(key: &SecretKey, plaintext: &[u8], context_aad: &[u8]) -> Result<Vec<u8>> {
    let cipher = XChaCha20Poly1305::new(key.as_bytes().into());

    let mut nonce_bytes = [0u8; XNONCE_LEN];
    OsRng.fill_bytes(&mut nonce_bytes);
    let nonce = XNonce::from_slice(&nonce_bytes);

    let header_len = ENVELOPE_MAGIC.len() + 2 + XNONCE_LEN;
    let mut header = Vec::with_capacity(header_len);
    header.extend_from_slice(ENVELOPE_MAGIC);
    header.push(ENVELOPE_VERSION);
    header.push(CIPHER_SUITE_XCHACHA20_POLY1305);
    header.extend_from_slice(&nonce_bytes);

    let mut aad = Vec::with_capacity(header.len() + context_aad.len());
    aad.extend_from_slice(&header);
    aad.extend_from_slice(context_aad);

    let ciphertext = cipher
        .encrypt(
            nonce,
            Payload {
                msg: plaintext,
                aad: &aad,
            },
        )
        .map_err(|_| ProGitError::Process("AEAD encryption failed".to_string()))?;

    let mut envelope = header;
    envelope.extend_from_slice(&ciphertext);
    Ok(envelope)
}

/// Verify and decrypt a `PGT1` binary envelope using `key` and matching `context_aad`.
pub fn decrypt_envelope(
    key: &SecretKey,
    envelope: &[u8],
    context_aad: &[u8],
) -> Result<Zeroizing<Vec<u8>>> {
    let header_len = ENVELOPE_MAGIC.len() + 2 + XNONCE_LEN;
    if envelope.len() < header_len + 16 {
        return Err(ProGitError::Validation(
            "encrypted envelope is truncated or malformed".to_string(),
        ));
    }
    if &envelope[..4] != ENVELOPE_MAGIC {
        return Err(ProGitError::Validation(
            "invalid encrypted envelope magic header".to_string(),
        ));
    }
    if envelope[4] != ENVELOPE_VERSION {
        return Err(ProGitError::Validation(format!(
            "unsupported envelope version {}",
            envelope[4]
        )));
    }
    if envelope[5] != CIPHER_SUITE_XCHACHA20_POLY1305 {
        return Err(ProGitError::Validation(format!(
            "unsupported cipher suite id {}",
            envelope[5]
        )));
    }

    let header = &envelope[..header_len];
    let nonce = XNonce::from_slice(&envelope[6..header_len]);
    let ciphertext = &envelope[header_len..];

    let mut aad = Vec::with_capacity(header.len() + context_aad.len());
    aad.extend_from_slice(header);
    aad.extend_from_slice(context_aad);

    let cipher = XChaCha20Poly1305::new(key.as_bytes().into());
    let plaintext = cipher
        .decrypt(
            nonce,
            Payload {
                msg: ciphertext,
                aad: &aad,
            },
        )
        .map_err(|_| {
            ProGitError::Validation(
                "decryption failed: wrong key, tampered ciphertext, or mismatched vault context"
                    .to_string(),
            )
        })?;
    Ok(Zeroizing::new(plaintext))
}

/// Compute lowercase hex SHA-256 digest of `bytes`.
pub fn sha256_hex(bytes: &[u8]) -> String {
    let mut hasher = Sha256::new();
    hasher.update(bytes);
    hex::encode(hasher.finalize())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn envelope_round_trip_nonce_uniqueness_and_tamper_rejection() {
        let key = SecretKey::generate();
        let wrong_key = SecretKey::generate();
        let aad = b"vault-123:object-abc";
        let plaintext = b"DATABASE_URL=postgres://secret\n";

        let ct1 = match encrypt_envelope(&key, plaintext, aad) {
            Ok(c) => c,
            Err(e) => panic!("encrypt failed: {e}"),
        };
        let ct2 = match encrypt_envelope(&key, plaintext, aad) {
            Ok(c) => c,
            Err(e) => panic!("encrypt failed: {e}"),
        };

        // Random 192-bit nonces must differ between encryptions.
        assert_ne!(ct1, ct2);

        // Valid decryption recovers exact plaintext.
        let pt = match decrypt_envelope(&key, &ct1, aad) {
            Ok(p) => p,
            Err(e) => panic!("decrypt failed: {e}"),
        };
        assert_eq!(pt.as_slice(), plaintext);

        // Wrong key rejected.
        assert!(decrypt_envelope(&wrong_key, &ct1, aad).is_err());

        // Mismatched AAD rejected (prevents cross-vault transplant).
        assert!(decrypt_envelope(&key, &ct1, b"vault-999:object-abc").is_err());

        // Tampered ciphertext rejected.
        let mut tampered = ct1.clone();
        let last = tampered.len() - 1;
        tampered[last] ^= 0x01;
        assert!(decrypt_envelope(&key, &tampered, aad).is_err());
    }

    #[test]
    fn argon2id_and_bip39_recovery_phrase_round_trip() {
        let phrase = generate_recovery_phrase();
        let words: Vec<&str> = phrase.expose_secret().split_whitespace().collect();
        assert_eq!(words.len(), 24);
        assert!(normalize_recovery_phrase(phrase.expose_secret()).is_ok());
        assert!(normalize_recovery_phrase("invalid words not a mnemonic").is_err());

        let params = KdfParams::generate(8_192, 1, 1);
        let k1 = match derive_key_argon2id(&phrase, &params) {
            Ok(k) => k,
            Err(e) => panic!("kdf1 failed: {e}"),
        };
        let k2 = match derive_key_argon2id(&phrase, &params) {
            Ok(k) => k,
            Err(e) => panic!("kdf2 failed: {e}"),
        };
        assert_eq!(k1.as_bytes(), k2.as_bytes());
    }

    #[test]
    fn sha256_matches_known_vector() {
        assert_eq!(
            sha256_hex(b"hello"),
            "2cf24dba5fb0a30e26e83b2ac5b9e29e1b161e5c1fa7425e73043362938b9824"
        );
    }

    #[test]
    fn argon2id_rejects_out_of_bounds_params() {
        let phrase = generate_recovery_phrase();
        let huge_mem = KdfParams::generate(MAX_ARGON2_MEMORY_KIB + 1024, 1, 1);
        assert!(derive_key_argon2id(&phrase, &huge_mem).is_err());

        let tiny_mem = KdfParams::generate(1024, 1, 1);
        assert!(derive_key_argon2id(&phrase, &tiny_mem).is_err());

        let zero_iter = KdfParams::generate(MIN_ARGON2_MEMORY_KIB, 0, 1);
        assert!(derive_key_argon2id(&phrase, &zero_iter).is_err());

        let huge_iter = KdfParams::generate(MIN_ARGON2_MEMORY_KIB, MAX_ARGON2_ITERATIONS + 1, 1);
        assert!(derive_key_argon2id(&phrase, &huge_iter).is_err());

        let huge_par = KdfParams::generate(MIN_ARGON2_MEMORY_KIB, 1, MAX_ARGON2_PARALLELISM + 1);
        assert!(derive_key_argon2id(&phrase, &huge_par).is_err());
    }
}
