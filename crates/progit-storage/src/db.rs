//! SQLite database wrapper, migrations, metadata storage, and integrity checks.

use std::path::Path;
use std::time::Duration;

use rusqlite::{params, Connection, OpenFlags, OptionalExtension};
use serde::Serialize;

use progit_core::platform::{ensure_private_dir, set_private_file_permissions};
use progit_core::time::utc_now_rfc3339;
use progit_core::{ProGitError, Result};

use crate::migrations::{CURRENT_SCHEMA_VERSION, MIGRATIONS};

/// Result of running `PRAGMA integrity_check;`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct IntegrityReport {
    /// `true` when SQLite returned a single `"ok"` row.
    pub ok: bool,
    /// Raw diagnostic lines returned by SQLite.
    pub messages: Vec<String>,
}

/// Non-destructive read-only inspection result for `pgh doctor`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct DatabaseInspection {
    /// Whether the database file exists on disk.
    pub exists: bool,
    /// Whether the database could be opened read-only.
    pub accessible: bool,
    /// Detected schema version, if readable.
    pub schema_version: Option<u32>,
    /// Result of `PRAGMA integrity_check;`, if readable.
    pub integrity: Option<IntegrityReport>,
    /// Error summary if inspection failed.
    pub error: Option<String>,
}

/// Handle to ProGit's local SQLite database.
pub struct Database {
    conn: Connection,
}

impl Database {
    /// Open (or create) the SQLite database at `path`, apply safe pragmas, and
    /// run any pending schema migrations.
    pub fn open(path: &Path) -> Result<Self> {
        if let Some(parent) = path.parent().filter(|p| !p.as_os_str().is_empty()) {
            ensure_private_dir(parent)?;
        }

        let conn = Connection::open(path).map_err(|err| {
            ProGitError::Storage(format!(
                "failed to open database '{}': {err}",
                path.display()
            ))
        })?;

        let db = Self::configure(conn, true)?;
        let _ = set_private_file_permissions(path);
        Ok(db)
    }

    /// Open an isolated in-memory SQLite database (useful for tests).
    pub fn open_in_memory() -> Result<Self> {
        let conn = Connection::open_in_memory()
            .map_err(|err| ProGitError::Storage(format!("failed to open memory DB: {err}")))?;
        Self::configure(conn, false)
    }

    fn configure(conn: Connection, enable_wal: bool) -> Result<Self> {
        conn.busy_timeout(Duration::from_millis(5_000))
            .map_err(|err| ProGitError::Storage(format!("failed to set busy_timeout: {err}")))?;

        conn.execute_batch("PRAGMA foreign_keys = ON;")
            .map_err(|err| ProGitError::Storage(format!("failed to enable foreign_keys: {err}")))?;

        if enable_wal {
            conn.execute_batch("PRAGMA journal_mode = WAL;")
                .map_err(|err| ProGitError::Storage(format!("failed to enable WAL mode: {err}")))?;
        }

        let mut db = Self { conn };
        db.run_migrations()?;
        Ok(db)
    }

    fn run_migrations(&mut self) -> Result<()> {
        let has_migrations_table: bool = self
            .conn
            .query_row(
                "SELECT EXISTS(SELECT 1 FROM sqlite_master WHERE type='table' AND name='schema_migrations')",
                [],
                |row| row.get(0),
            )
            .map_err(|err| ProGitError::Storage(format!("failed checking schema table: {err}")))?;

        let current_version: u32 = if has_migrations_table {
            self.conn
                .query_row(
                    "SELECT COALESCE(MAX(version), 0) FROM schema_migrations",
                    [],
                    |row| row.get(0),
                )
                .map_err(|err| {
                    ProGitError::Storage(format!("failed reading schema version: {err}"))
                })?
        } else {
            0
        };

        if current_version > CURRENT_SCHEMA_VERSION {
            return Err(ProGitError::Storage(format!(
                "database schema version {current_version} is newer than supported version {CURRENT_SCHEMA_VERSION}; please upgrade pgh"
            )));
        }

        for migration in MIGRATIONS {
            if migration.version <= current_version {
                continue;
            }
            let tx = self.conn.transaction().map_err(|err| {
                ProGitError::Storage(format!(
                    "failed starting migration {} transaction: {err}",
                    migration.version
                ))
            })?;
            tx.execute_batch(migration.sql).map_err(|err| {
                ProGitError::Storage(format!(
                    "failed applying migration {} ({}): {err}",
                    migration.version, migration.name
                ))
            })?;
            let now = utc_now_rfc3339();
            tx.execute(
                "INSERT INTO schema_migrations (version, name, applied_at) VALUES (?1, ?2, ?3)",
                params![migration.version, migration.name, now],
            )
            .map_err(|err| {
                ProGitError::Storage(format!(
                    "failed recording migration {}: {err}",
                    migration.version
                ))
            })?;
            tx.commit().map_err(|err| {
                ProGitError::Storage(format!(
                    "failed committing migration {}: {err}",
                    migration.version
                ))
            })?;
        }

        let now = utc_now_rfc3339();
        if self.get_metadata("created_at")?.is_none() {
            self.set_metadata("created_at", &now)?;
        }
        self.set_metadata("schema_version", &CURRENT_SCHEMA_VERSION.to_string())?;
        Ok(())
    }

    /// Return the current applied schema version.
    pub fn schema_version(&self) -> Result<u32> {
        self.conn
            .query_row(
                "SELECT COALESCE(MAX(version), 0) FROM schema_migrations",
                [],
                |row| row.get(0),
            )
            .map_err(|err| ProGitError::Storage(format!("failed reading schema version: {err}")))
    }

    /// Fetch a metadata value by key.
    pub fn get_metadata(&self, key: &str) -> Result<Option<String>> {
        self.conn
            .query_row(
                "SELECT value FROM app_metadata WHERE key = ?1",
                params![key],
                |row| row.get(0),
            )
            .optional()
            .map_err(|err| ProGitError::Storage(format!("failed reading metadata '{key}': {err}")))
    }

    /// Insert or update a non-sensitive application metadata entry.
    pub fn set_metadata(&self, key: &str, value: &str) -> Result<()> {
        let now = utc_now_rfc3339();
        self.conn
            .execute(
                "INSERT INTO app_metadata (key, value, updated_at) VALUES (?1, ?2, ?3)
                 ON CONFLICT(key) DO UPDATE SET value = excluded.value, updated_at = excluded.updated_at",
                params![key, value, now],
            )
            .map_err(|err| ProGitError::Storage(format!("failed writing metadata '{key}': {err}")))?;
        Ok(())
    }

    /// Execute SQLite's `PRAGMA integrity_check;`.
    pub fn integrity_check(&self) -> Result<IntegrityReport> {
        run_integrity_check(&self.conn)
    }

    pub(crate) fn connection(&self) -> &Connection {
        &self.conn
    }
}

fn run_integrity_check(conn: &Connection) -> Result<IntegrityReport> {
    let mut stmt = conn
        .prepare("PRAGMA integrity_check;")
        .map_err(|err| ProGitError::Storage(format!("failed preparing integrity_check: {err}")))?;
    let rows = stmt
        .query_map([], |row| row.get::<_, String>(0))
        .map_err(|err| ProGitError::Storage(format!("failed running integrity_check: {err}")))?;

    let mut messages = Vec::new();
    for row in rows {
        messages.push(
            row.map_err(|err| ProGitError::Storage(format!("integrity_check row error: {err}")))?,
        );
    }

    let ok = messages.len() == 1 && messages[0].eq_ignore_ascii_case("ok");
    Ok(IntegrityReport { ok, messages })
}

/// Non-destructively inspect a SQLite database file without creating it.
pub fn inspect_file(path: &Path) -> DatabaseInspection {
    if !path.exists() {
        return DatabaseInspection {
            exists: false,
            accessible: false,
            schema_version: None,
            integrity: None,
            error: Some("database file does not exist".to_string()),
        };
    }

    let conn = match Connection::open_with_flags(
        path,
        OpenFlags::SQLITE_OPEN_READ_ONLY | OpenFlags::SQLITE_OPEN_NO_MUTEX,
    ) {
        Ok(conn) => conn,
        Err(err) => {
            return DatabaseInspection {
                exists: true,
                accessible: false,
                schema_version: None,
                integrity: None,
                error: Some(format!("failed to open database read-only: {err}")),
            };
        }
    };

    let schema_version = conn
        .query_row(
            "SELECT COALESCE(MAX(version), 0) FROM schema_migrations",
            [],
            |row| row.get::<_, u32>(0),
        )
        .ok();

    let (integrity, error) = match run_integrity_check(&conn) {
        Ok(report) => {
            let err = if report.ok {
                None
            } else {
                Some(report.messages.join("; "))
            };
            (Some(report), err)
        }
        Err(err) => (None, Some(err.to_string())),
    };

    DatabaseInspection {
        exists: true,
        accessible: true,
        schema_version,
        integrity,
        error,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn memory_db_migrates_and_passes_integrity() {
        let db = match Database::open_in_memory() {
            Ok(db) => db,
            Err(err) => panic!("open_in_memory failed: {err}"),
        };
        assert_eq!(db.schema_version().ok(), Some(CURRENT_SCHEMA_VERSION));
        assert!(db.get_metadata("created_at").ok().flatten().is_some());

        assert!(db.set_metadata("app_version", "0.1.0").is_ok());
        assert_eq!(
            db.get_metadata("app_version").ok().flatten().as_deref(),
            Some("0.1.0")
        );

        let report = match db.integrity_check() {
            Ok(r) => r,
            Err(err) => panic!("integrity_check failed: {err}"),
        };
        assert!(report.ok);
    }

    #[test]
    fn file_db_reopen_is_idempotent_and_inspectable() {
        let dir = match tempfile::tempdir() {
            Ok(dir) => dir,
            Err(err) => panic!("tempdir failed: {err}"),
        };
        let path = dir.path().join("progit.db");

        // Non-destructive inspect does not create missing file.
        let missing = inspect_file(&path);
        assert!(!missing.exists);
        assert!(!path.exists());

        {
            let db = match Database::open(&path) {
                Ok(db) => db,
                Err(err) => panic!("open failed: {err}"),
            };
            assert!(db.set_metadata("app_version", "0.1.0").is_ok());
        }

        // Re-opening runs zero duplicate migrations.
        {
            let db = match Database::open(&path) {
                Ok(db) => db,
                Err(err) => panic!("reopen failed: {err}"),
            };
            assert_eq!(db.schema_version().ok(), Some(CURRENT_SCHEMA_VERSION));
            assert_eq!(
                db.get_metadata("app_version").ok().flatten().as_deref(),
                Some("0.1.0")
            );
        }

        let inspection = inspect_file(&path);
        assert!(inspection.exists);
        assert!(inspection.accessible);
        assert_eq!(inspection.schema_version, Some(CURRENT_SCHEMA_VERSION));
        assert_eq!(inspection.integrity.as_ref().map(|r| r.ok), Some(true));
        assert!(inspection.error.is_none());
    }

    #[test]
    fn rejects_future_schema_version() {
        let dir = match tempfile::tempdir() {
            Ok(dir) => dir,
            Err(err) => panic!("tempdir failed: {err}"),
        };
        let path = dir.path().join("future.db");
        {
            let conn = match Connection::open(&path) {
                Ok(c) => c,
                Err(err) => panic!("open failed: {err}"),
            };
            let res = conn.execute_batch(
                "CREATE TABLE schema_migrations (version INTEGER PRIMARY KEY, name TEXT NOT NULL, applied_at TEXT NOT NULL);
                 INSERT INTO schema_migrations VALUES (999, 'future', '2099-01-01T00:00:00Z');",
            );
            assert!(res.is_ok());
        }
        let err = Database::open(&path).err();
        assert!(err.is_some());
        if let Some(e) = err {
            assert!(e.to_string().contains("newer than supported"));
        }
    }
}
