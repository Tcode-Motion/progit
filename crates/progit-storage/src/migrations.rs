//! Versioned SQLite schema migrations for ProGit's local database.
//!
//! No plaintext API tokens, passwords, or encryption keys are ever stored here.

/// Current latest SQLite schema version.
pub const CURRENT_SCHEMA_VERSION: u32 = 4;

/// A single versioned SQL migration.
pub struct Migration {
    /// Monotonic migration version number starting at 1.
    pub version: u32,
    /// Human-readable migration name.
    pub name: &'static str,
    /// SQL statements executed inside a transaction.
    pub sql: &'static str,
}

/// Ordered list of all migrations. Append only — never mutate applied migrations.
pub const MIGRATIONS: &[Migration] = &[
    Migration {
        version: 1,
        name: "initial_metadata",
        sql: "
            CREATE TABLE IF NOT EXISTS schema_migrations (
                version INTEGER PRIMARY KEY,
                name TEXT NOT NULL,
                applied_at TEXT NOT NULL
            );

            CREATE TABLE IF NOT EXISTS app_metadata (
                key TEXT PRIMARY KEY,
                value TEXT NOT NULL,
                updated_at TEXT NOT NULL
            );
        ",
    },
    Migration {
        version: 2,
        name: "projects_registry",
        sql: "
            CREATE TABLE IF NOT EXISTS projects (
                id TEXT PRIMARY KEY,
                name TEXT NOT NULL UNIQUE,
                local_path TEXT NOT NULL UNIQUE,
                status TEXT NOT NULL DEFAULT 'active',
                remote_url TEXT,
                default_branch TEXT,
                last_backup_at TEXT,
                created_at TEXT NOT NULL,
                updated_at TEXT NOT NULL
            );
        ",
    },
    Migration {
        version: 3,
        name: "activity_log",
        sql: "
            CREATE TABLE IF NOT EXISTS activity_log (
                id TEXT PRIMARY KEY,
                project_id TEXT,
                operation TEXT NOT NULL,
                status TEXT NOT NULL,
                summary TEXT NOT NULL,
                started_at TEXT NOT NULL,
                finished_at TEXT NOT NULL
            );
        ",
    },
    Migration {
        version: 4,
        name: "workspace_launcher_fields",
        sql: "
            ALTER TABLE projects ADD COLUMN app_name TEXT;
            ALTER TABLE projects ADD COLUMN description TEXT;
            ALTER TABLE projects ADD COLUMN visibility TEXT;
            ALTER TABLE projects ADD COLUMN project_group TEXT NOT NULL DEFAULT 'main';
            ALTER TABLE projects ADD COLUMN location_state TEXT NOT NULL DEFAULT 'local';
        ",
    },
];
