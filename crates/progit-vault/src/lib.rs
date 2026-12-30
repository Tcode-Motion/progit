//! `progit-vault` — Encrypted `.progit/` vault format, manifests, path safety,
//! and ignored-file classification.

pub mod classify;
pub mod format;

pub use classify::{classify_ignored_path, ClassifiedIgnored, IgnoredClass};
pub use format::{
    validate_safe_relative_path, BackupManifest, ChunkRef, KeySlot, KeySlotKind, ManifestEntry,
    Vault, VaultHeader, VaultStatus, MANIFESTS_DIR_NAME, OBJECTS_DIR_NAME, VAULT_DIR_NAME,
    VAULT_FORMAT_VERSION, VAULT_HEADER_FILE,
};
