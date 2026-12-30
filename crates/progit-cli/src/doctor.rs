//! Real environment diagnostics for `pgh doctor`.

use serde::Serialize;

use progit_config::{load, Config, CURRENT_CONFIG_VERSION};
use progit_core::platform::inspect_dir_permissions;
use progit_core::redact::redact_secrets;
use progit_core::AppPaths;
use progit_git::GitCli;
use progit_github::{AuthState, GhCli};
use progit_storage::{inspect_file, CURRENT_SCHEMA_VERSION};

/// Severity status of a single diagnostic check.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum CheckStatus {
    /// Check passed with no issues.
    Ok,
    /// Optional capability missing or suboptimal configuration.
    Warn,
    /// Required capability missing or invalid state.
    Error,
}

impl CheckStatus {
    /// Uppercase label for human-readable output.
    pub fn label(self) -> &'static str {
        match self {
            Self::Ok => "OK",
            Self::Warn => "WARN",
            Self::Error => "ERROR",
        }
    }
}

/// Individual diagnostic check record.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct DiagnosticCheck {
    /// Short name of the check.
    pub name: String,
    /// Outcome status (`ok`, `warn`, `error`).
    pub status: CheckStatus,
    /// One-line summary.
    pub summary: String,
    /// Optional redacted extra detail.
    pub detail: Option<String>,
}

/// Aggregate report returned by `pgh doctor`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct DoctorReport {
    /// Ordered list of diagnostic checks performed.
    pub checks: Vec<DiagnosticCheck>,
    /// Number of checks with status `ok`.
    pub ok_count: usize,
    /// Number of checks with status `warn`.
    pub warn_count: usize,
    /// Number of checks with status `error`.
    pub error_count: usize,
}

impl DoctorReport {
    /// Returns `true` when at least one check failed with `error`.
    pub fn has_errors(&self) -> bool {
        self.error_count > 0
    }
}

/// Run all real Phase 1 environment diagnostics.
pub fn run_doctor(paths: &AppPaths) -> DoctorReport {
    let mut checks = Vec::new();

    // 1. Operating system & architecture.
    checks.push(DiagnosticCheck {
        name: "os".to_string(),
        status: CheckStatus::Ok,
        summary: format!("{} ({})", std::env::consts::OS, std::env::consts::ARCH),
        detail: Some(format!("family={}", std::env::consts::FAMILY)),
    });

    // 2. Runtime information (binary & working directory).
    let exe_path = std::env::current_exe()
        .map(|p| p.display().to_string())
        .unwrap_or_else(|_| "unknown".to_string());
    let cwd = std::env::current_dir()
        .map(|p| p.display().to_string())
        .unwrap_or_else(|_| "unknown".to_string());
    checks.push(DiagnosticCheck {
        name: "runtime".to_string(),
        status: CheckStatus::Ok,
        summary: format!("pgh v{}", env!("CARGO_PKG_VERSION")),
        detail: Some(format!("exe={exe_path}, cwd={cwd}")),
    });

    // 3. Application configuration validity.
    let active_config = match load(&paths.config_file) {
        Ok(loaded) => {
            let status = if loaded.migrated {
                CheckStatus::Warn
            } else {
                CheckStatus::Ok
            };
            let summary = if loaded.migrated {
                format!("valid (migrated in memory to v{})", CURRENT_CONFIG_VERSION)
            } else {
                format!("valid (v{})", loaded.config.schema_version)
            };
            checks.push(DiagnosticCheck {
                name: "config".to_string(),
                status,
                summary,
                detail: Some(paths.config_file.display().to_string()),
            });
            loaded.config
        }
        Err(_err) if !paths.config_file.exists() => {
            checks.push(DiagnosticCheck {
                name: "config".to_string(),
                status: CheckStatus::Warn,
                summary: "not initialized — run `pgh init`".to_string(),
                detail: Some(paths.config_file.display().to_string()),
            });
            Config::default()
        }
        Err(err) => {
            checks.push(DiagnosticCheck {
                name: "config".to_string(),
                status: CheckStatus::Error,
                summary: "invalid configuration".to_string(),
                detail: Some(redact_secrets(&err.to_string())),
            });
            Config::default()
        }
    };

    let db_path = active_config
        .storage
        .database_path
        .clone()
        .unwrap_or_else(|| paths.database_file.clone());
    let cache_dir = active_config
        .storage
        .cache_dir
        .clone()
        .unwrap_or_else(|| paths.cache_dir.clone());

    // 4. Local SQLite database accessibility & integrity.
    let db_info = inspect_file(&db_path);
    if !db_info.exists {
        checks.push(DiagnosticCheck {
            name: "database".to_string(),
            status: CheckStatus::Warn,
            summary: "not initialized — run `pgh init`".to_string(),
            detail: Some(db_path.display().to_string()),
        });
    } else if !db_info.accessible {
        checks.push(DiagnosticCheck {
            name: "database".to_string(),
            status: CheckStatus::Error,
            summary: "inaccessible".to_string(),
            detail: db_info.error.map(|e| redact_secrets(&e)),
        });
    } else if let Some(ref integrity) = db_info.integrity {
        if integrity.ok {
            let ver = db_info
                .schema_version
                .map(|v| v.to_string())
                .unwrap_or_else(|| "unknown".to_string());
            let status = if db_info.schema_version == Some(CURRENT_SCHEMA_VERSION) {
                CheckStatus::Ok
            } else {
                CheckStatus::Warn
            };
            checks.push(DiagnosticCheck {
                name: "database".to_string(),
                status,
                summary: format!("accessible, schema v{ver}, integrity ok"),
                detail: Some(db_path.display().to_string()),
            });
        } else {
            checks.push(DiagnosticCheck {
                name: "database".to_string(),
                status: CheckStatus::Error,
                summary: "integrity check failed".to_string(),
                detail: Some(redact_secrets(&integrity.messages.join("; "))),
            });
        }
    } else {
        checks.push(DiagnosticCheck {
            name: "database".to_string(),
            status: CheckStatus::Error,
            summary: "integrity check could not run".to_string(),
            detail: db_info.error.map(|e| redact_secrets(&e)),
        });
    }

    // 5. Storage directories & permissions.
    for (label, dir_path) in [
        ("dir.config", &paths.config_dir),
        ("dir.data", &paths.data_dir),
        ("dir.cache", &cache_dir),
    ] {
        let info = inspect_dir_permissions(dir_path);
        let (status, summary) = if !info.exists {
            (
                CheckStatus::Warn,
                "directory does not exist yet".to_string(),
            )
        } else if !info.writable {
            (CheckStatus::Error, "directory is not writable".to_string())
        } else if let Some(ref warn) = info.warning {
            (CheckStatus::Warn, warn.clone())
        } else {
            (CheckStatus::Ok, format!("writable ({})", info.mode_summary))
        };
        checks.push(DiagnosticCheck {
            name: label.to_string(),
            status,
            summary,
            detail: Some(dir_path.display().to_string()),
        });
    }

    // 6. Official Git CLI & Git LFS.
    let git = GitCli::new(active_config.git.binary_path.clone());
    match git.inspect(&active_config.git.min_version) {
        Ok(info) => {
            if info.meets_minimum {
                checks.push(DiagnosticCheck {
                    name: "git".to_string(),
                    status: CheckStatus::Ok,
                    summary: info.raw_version.clone(),
                    detail: Some(info.resolved_path.display().to_string()),
                });
            } else {
                checks.push(DiagnosticCheck {
                    name: "git".to_string(),
                    status: CheckStatus::Error,
                    summary: format!(
                        "{} (below required minimum {})",
                        info.raw_version, info.min_version
                    ),
                    detail: Some(info.resolved_path.display().to_string()),
                });
            }

            match info.lfs_version {
                Some(lfs) => checks.push(DiagnosticCheck {
                    name: "git_lfs".to_string(),
                    status: CheckStatus::Ok,
                    summary: lfs,
                    detail: None,
                }),
                None => checks.push(DiagnosticCheck {
                    name: "git_lfs".to_string(),
                    status: CheckStatus::Warn,
                    summary: "Git LFS not detected (optional in Phase 1)".to_string(),
                    detail: None,
                }),
            }
        }
        Err(err) => {
            checks.push(DiagnosticCheck {
                name: "git".to_string(),
                status: CheckStatus::Error,
                summary: "Git executable missing or failed".to_string(),
                detail: Some(redact_secrets(&err.to_string())),
            });
        }
    }

    // 7. Official GitHub CLI (`gh`) and authentication state (never tokens).
    let gh = GhCli::new(active_config.github.gh_binary_path.clone());
    let gh_status = gh.status();
    match gh_status.auth_state {
        AuthState::Authenticated => {
            checks.push(DiagnosticCheck {
                name: "github_cli".to_string(),
                status: CheckStatus::Ok,
                summary: gh_status.version.unwrap_or_else(|| "installed".to_string()),
                detail: gh_status.resolved_path.map(|p| p.display().to_string()),
            });
            checks.push(DiagnosticCheck {
                name: "github_auth".to_string(),
                status: CheckStatus::Ok,
                summary: gh_status
                    .detail
                    .unwrap_or_else(|| "authenticated".to_string()),
                detail: None,
            });
        }
        AuthState::Unauthenticated => {
            checks.push(DiagnosticCheck {
                name: "github_cli".to_string(),
                status: CheckStatus::Ok,
                summary: gh_status.version.unwrap_or_else(|| "installed".to_string()),
                detail: gh_status.resolved_path.map(|p| p.display().to_string()),
            });
            checks.push(DiagnosticCheck {
                name: "github_auth".to_string(),
                status: CheckStatus::Warn,
                summary: "not logged in".to_string(),
                detail: gh_status.detail,
            });
        }
        AuthState::Unavailable => {
            checks.push(DiagnosticCheck {
                name: "github_cli".to_string(),
                status: CheckStatus::Warn,
                summary: "GitHub CLI (`gh`) not found (optional; Git works independently)"
                    .to_string(),
                detail: gh_status.detail,
            });
        }
        AuthState::Error => {
            checks.push(DiagnosticCheck {
                name: "github_cli".to_string(),
                status: CheckStatus::Warn,
                summary: gh_status.version.unwrap_or_else(|| "installed".to_string()),
                detail: gh_status.resolved_path.map(|p| p.display().to_string()),
            });
            checks.push(DiagnosticCheck {
                name: "github_auth".to_string(),
                status: CheckStatus::Warn,
                summary: "could not determine authentication status".to_string(),
                detail: gh_status.detail.map(|d| redact_secrets(&d)),
            });
        }
    }

    let ok_count = checks
        .iter()
        .filter(|c| c.status == CheckStatus::Ok)
        .count();
    let warn_count = checks
        .iter()
        .filter(|c| c.status == CheckStatus::Warn)
        .count();
    let error_count = checks
        .iter()
        .filter(|c| c.status == CheckStatus::Error)
        .count();

    DoctorReport {
        checks,
        ok_count,
        warn_count,
        error_count,
    }
}

/// Format a [`DoctorReport`] as human-readable terminal text.
pub fn render_doctor_text(report: &DoctorReport) -> String {
    let mut out = String::new();
    for check in &report.checks {
        out.push_str(&format!(
            "[{:<5}] {:<12} {}\n",
            check.status.label(),
            check.name,
            check.summary
        ));
        if let Some(ref detail) = check.detail {
            out.push_str(&format!("        {}\n", redact_secrets(detail)));
        }
    }
    out.push_str(&format!(
        "\nSummary: {} ok, {} warning(s), {} error(s)\n",
        report.ok_count, report.warn_count, report.error_count
    ));
    out
}
