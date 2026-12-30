//! Heuristic classification of Git-ignored paths into important user data vs.
//! regenerable build caches and dependencies.

use serde::Serialize;

/// Classification assigned to a discovered Git-ignored path.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum IgnoredClass {
    /// Likely contains secrets, local config, keys, or non-regenerable data.
    Important,
    /// Reproducible dependencies, build artifacts, or caches.
    Regenerable,
    /// Unclassified ignored entry — shown for user review.
    Unknown,
}

/// Classified ignored entry.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct ClassifiedIgnored {
    /// Normalized repository-relative path.
    pub path: String,
    /// Assigned classification.
    pub class: IgnoredClass,
    /// Short reason explaining the classification.
    pub reason: &'static str,
}

const REGENERABLE_SEGMENTS: &[&str] = &[
    "node_modules",
    "target",
    ".venv",
    "venv",
    "__pycache__",
    ".next",
    ".nuxt",
    ".gradle",
    ".cache",
    "dist",
    "build",
    "coverage",
    ".pytest_cache",
    ".mypy_cache",
    ".turbo",
    "out",
];

const IMPORTANT_EXTENSIONS: &[&str] = &[
    ".pem",
    ".key",
    ".p12",
    ".pfx",
    ".jks",
    ".keystore",
    ".crt",
    ".der",
    ".sqlite",
    ".sqlite3",
    ".db",
    ".kdbx",
];

/// Classify a repository-relative ignored path.
pub fn classify_ignored_path(raw_path: &str) -> ClassifiedIgnored {
    let path = raw_path.replace('\\', "/");
    let trimmed = path.trim_end_matches('/');
    let lower = trimmed.to_ascii_lowercase();
    let filename = lower.rsplit('/').next().unwrap_or(&lower);

    // Check regenerable directory segments first.
    for segment in lower.split('/') {
        if REGENERABLE_SEGMENTS.contains(&segment) {
            return ClassifiedIgnored {
                path,
                class: IgnoredClass::Regenerable,
                reason: "matches regenerable cache/dependency directory",
            };
        }
    }

    // Check important filenames.
    if filename == ".env"
        || filename.starts_with(".env.")
        || filename.starts_with("id_rsa")
        || filename.starts_with("id_ed25519")
        || filename.contains(".local.")
        || filename.starts_with("secrets.")
        || filename == "secrets"
    {
        return ClassifiedIgnored {
            path,
            class: IgnoredClass::Important,
            reason: "matches sensitive env/config/key filename pattern",
        };
    }

    // Check important extensions.
    for ext in IMPORTANT_EXTENSIONS {
        if filename.ends_with(ext) {
            return ClassifiedIgnored {
                path,
                class: IgnoredClass::Important,
                reason: "matches key/certificate/local-database extension",
            };
        }
    }

    ClassifiedIgnored {
        path,
        class: IgnoredClass::Unknown,
        reason: "no heuristic match; review before backup",
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn classifies_important_regenerable_and_unknown() {
        assert_eq!(classify_ignored_path(".env").class, IgnoredClass::Important);
        assert_eq!(
            classify_ignored_path("apps/api/.env.local").class,
            IgnoredClass::Important
        );
        assert_eq!(
            classify_ignored_path("certs/dev.pem").class,
            IgnoredClass::Important
        );
        assert_eq!(
            classify_ignored_path("node_modules/").class,
            IgnoredClass::Regenerable
        );
        assert_eq!(
            classify_ignored_path("target/debug/app").class,
            IgnoredClass::Regenerable
        );
        assert_eq!(
            classify_ignored_path("notes/scratch.txt").class,
            IgnoredClass::Unknown
        );
    }
}
