//! Registered project persistence in the local SQLite database.

use std::collections::HashSet;
use std::path::Path;

use rusqlite::{params, OptionalExtension, Row};
use serde::Serialize;
use uuid::Uuid;

use progit_core::time::utc_now_rfc3339;
use progit_core::{ProGitError, Result};

use crate::db::Database;

/// Default directory names skipped when scanning workspace roots for new projects.
pub const DEFAULT_SCAN_IGNORE: &[&str] = &[
    "$RECYCLE.BIN",
    "System Volume Information",
    ".git",
    ".vscode",
    ".idea",
    "node_modules",
    "target",
];

/// Lifecycle state of a registered project.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum ProjectStatus {
    /// Project files exist locally and are actively tracked.
    Active,
    /// Project has been verified, backed up, and archived off local disk.
    Archived,
}

impl ProjectStatus {
    /// String stored in SQLite.
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Active => "active",
            Self::Archived => "archived",
        }
    }

    fn from_db(raw: &str) -> Self {
        match raw {
            "archived" => Self::Archived,
            _ => Self::Active,
        }
    }
}

/// Whether a registered project currently lives on local disk or only on GitHub.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Default)]
#[serde(rename_all = "lowercase")]
pub enum LocationState {
    /// Project directory exists locally.
    #[default]
    Local,
    /// Project is registered with a remote URL and not currently cloned locally.
    Cloud,
}

impl LocationState {
    /// String stored in SQLite.
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Local => "local",
            Self::Cloud => "cloud",
        }
    }

    fn from_db(raw: &str) -> Self {
        match raw {
            "cloud" => Self::Cloud,
            _ => Self::Local,
        }
    }
}

/// Grouping tab used by the interactive launcher and Desktop Launchpad.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Default)]
#[serde(rename_all = "lowercase")]
pub enum ProjectGroup {
    /// Primary everyday projects.
    #[default]
    Main,
    /// Archived or upstream mirror projects.
    Archived,
}

impl ProjectGroup {
    /// String stored in SQLite.
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Main => "main",
            Self::Archived => "archived",
        }
    }

    fn from_db(raw: &str) -> Self {
        match raw {
            "archived" => Self::Archived,
            _ => Self::Main,
        }
    }
}

/// Stored metadata for a registered ProGit project.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct ProjectRecord {
    /// Unique project UUID.
    pub id: String,
    /// Unique human-friendly project/folder name.
    pub name: String,
    /// Canonical local filesystem path (or planned clone destination for cloud entries).
    pub local_path: String,
    /// Current lifecycle state.
    pub status: ProjectStatus,
    /// Associated Git remote URL, if detected/configured.
    pub remote_url: Option<String>,
    /// Default or last-seen branch name.
    pub default_branch: Option<String>,
    /// Timestamp of the last verified encrypted backup.
    pub last_backup_at: Option<String>,
    /// Optional friendly display name shown in the launcher.
    pub app_name: Option<String>,
    /// Optional short project description.
    pub description: Option<String>,
    /// Optional visibility label (`private`, `public`, `upstream`).
    pub visibility: Option<String>,
    /// Launcher tab group (`main` or `archived`).
    pub project_group: ProjectGroup,
    /// Whether the folder is currently `local` or `cloud`-only.
    pub location_state: LocationState,
    /// RFC 3339 creation timestamp.
    pub created_at: String,
    /// RFC 3339 last-update timestamp.
    pub updated_at: String,
}

/// Parameters required to register a new project.
#[derive(Debug, Clone, Default)]
pub struct NewProject {
    /// Unique project/folder name.
    pub name: String,
    /// Canonical local path string (or expected target path for cloud entries).
    pub local_path: String,
    /// Optional Git remote URL.
    pub remote_url: Option<String>,
    /// Optional branch name.
    pub default_branch: Option<String>,
    /// Optional friendly display name.
    pub app_name: Option<String>,
    /// Optional short description.
    pub description: Option<String>,
    /// Optional visibility label (`private`, `public`, `upstream`).
    pub visibility: Option<String>,
    /// Launcher group (`main` or `archived`).
    pub project_group: ProjectGroup,
    /// Initial location state (`local` or `cloud`).
    pub location_state: LocationState,
}

const SELECT_COLS: &str = "id, name, local_path, status, remote_url, default_branch, \
    last_backup_at, created_at, updated_at, app_name, description, visibility, \
    project_group, location_state";

fn strip_verbatim(raw: String) -> String {
    raw.strip_prefix(r"\\?\").map(str::to_string).unwrap_or(raw)
}

fn map_project_row(row: &Row<'_>) -> rusqlite::Result<ProjectRecord> {
    let status_raw: String = row.get(3)?;
    let local_raw: String = row.get(2)?;
    let group_raw: String = row.get(12)?;
    let loc_raw: String = row.get(13)?;
    Ok(ProjectRecord {
        id: row.get(0)?,
        name: row.get(1)?,
        local_path: strip_verbatim(local_raw),
        status: ProjectStatus::from_db(&status_raw),
        remote_url: row.get(4)?,
        default_branch: row.get(5)?,
        last_backup_at: row.get(6)?,
        created_at: row.get(7)?,
        updated_at: row.get(8)?,
        app_name: row.get(9)?,
        description: row.get(10)?,
        visibility: row.get(11)?,
        project_group: ProjectGroup::from_db(&group_raw),
        location_state: LocationState::from_db(&loc_raw),
    })
}

impl Database {
    /// Register a new local or cloud project in the SQLite registry.
    pub fn add_project(&self, input: &NewProject) -> Result<ProjectRecord> {
        let trimmed_name = input.name.trim();
        if trimmed_name.is_empty() {
            return Err(ProGitError::Validation(
                "project name must not be empty".to_string(),
            ));
        }

        if let Some(existing) = self.find_project(trimmed_name)? {
            return Err(ProGitError::Validation(format!(
                "a project named '{}' is already registered ({})",
                existing.name, existing.local_path
            )));
        }
        if let Some(existing) = self.find_project(&input.local_path)? {
            return Err(ProGitError::Validation(format!(
                "path '{}' is already registered as '{}'",
                existing.local_path, existing.name
            )));
        }

        let id = Uuid::new_v4().to_string();
        let now = utc_now_rfc3339();
        let status = match input.location_state {
            LocationState::Local => ProjectStatus::Active,
            LocationState::Cloud => ProjectStatus::Archived,
        };
        let norm_vis = input.visibility.as_deref().map(|v| v.to_ascii_lowercase());

        self.connection()
            .execute(
                "INSERT INTO projects
                    (id, name, local_path, status, remote_url, default_branch, last_backup_at,
                     created_at, updated_at, app_name, description, visibility, project_group, location_state)
                 VALUES (?1, ?2, ?3, ?4, ?5, ?6, NULL, ?7, ?7, ?8, ?9, ?10, ?11, ?12)",
                params![
                    id,
                    trimmed_name,
                    input.local_path,
                    status.as_str(),
                    input.remote_url,
                    input.default_branch,
                    now,
                    input.app_name,
                    input.description,
                    norm_vis,
                    input.project_group.as_str(),
                    input.location_state.as_str(),
                ],
            )
            .map_err(|err| ProGitError::Storage(format!("failed inserting project: {err}")))?;

        Ok(ProjectRecord {
            id,
            name: trimmed_name.to_string(),
            local_path: input.local_path.clone(),
            status,
            remote_url: input.remote_url.clone(),
            default_branch: input.default_branch.clone(),
            last_backup_at: None,
            app_name: input.app_name.clone(),
            description: input.description.clone(),
            visibility: norm_vis,
            project_group: input.project_group,
            location_state: input.location_state,
            created_at: now.clone(),
            updated_at: now,
        })
    }

    /// Insert a new project from an imported registry or update its metadata/location if it already exists.
    ///
    /// Returns `(record, was_inserted)`.
    pub fn upsert_imported_project(&self, input: &NewProject) -> Result<(ProjectRecord, bool)> {
        if let Some(existing) = self.find_project(input.name.trim())? {
            let now = utc_now_rfc3339();
            let norm_vis = input.visibility.as_deref().map(|v| v.to_ascii_lowercase());
            let status = match input.location_state {
                LocationState::Local => ProjectStatus::Active,
                LocationState::Cloud => ProjectStatus::Archived,
            };
            self.connection()
                .execute(
                    "UPDATE projects
                     SET remote_url = COALESCE(?1, remote_url),
                         app_name = COALESCE(?2, app_name),
                         description = COALESCE(?3, description),
                         visibility = COALESCE(?4, visibility),
                         project_group = ?5,
                         location_state = ?6,
                         status = ?7,
                         updated_at = ?8
                     WHERE id = ?9",
                    params![
                        input.remote_url,
                        input.app_name,
                        input.description,
                        norm_vis,
                        input.project_group.as_str(),
                        input.location_state.as_str(),
                        status.as_str(),
                        now,
                        existing.id
                    ],
                )
                .map_err(|err| {
                    ProGitError::Storage(format!("failed updating imported project: {err}"))
                })?;
            let updated = self.find_project(&existing.id)?.ok_or_else(|| {
                ProGitError::Storage("updated project vanished unexpectedly".to_string())
            })?;
            return Ok((updated, false));
        }
        let created = self.add_project(input)?;
        Ok((created, true))
    }

    /// List all registered projects ordered by name.
    pub fn list_projects(&self) -> Result<Vec<ProjectRecord>> {
        let sql = format!("SELECT {SELECT_COLS} FROM projects ORDER BY name ASC");
        let mut stmt = self.connection().prepare(&sql).map_err(|err| {
            ProGitError::Storage(format!("failed preparing list_projects: {err}"))
        })?;

        let rows = stmt
            .query_map([], map_project_row)
            .map_err(|err| ProGitError::Storage(format!("failed querying projects: {err}")))?;

        let mut results = Vec::new();
        for row in rows {
            results.push(
                row.map_err(|err| {
                    ProGitError::Storage(format!("project row decode error: {err}"))
                })?,
            );
        }
        Ok(results)
    }

    /// Find a registered project by UUID, exact name, or exact local path.
    pub fn find_project(&self, identifier: &str) -> Result<Option<ProjectRecord>> {
        let trimmed = identifier.trim();
        let sql = format!(
            "SELECT {SELECT_COLS} FROM projects WHERE id = ?1 OR name = ?1 OR local_path = ?1 LIMIT 1"
        );
        self.connection()
            .query_row(&sql, params![trimmed], map_project_row)
            .optional()
            .map_err(|err| ProGitError::Storage(format!("failed looking up project: {err}")))
    }

    /// Unregister a project from SQLite (never deletes local files).
    pub fn remove_project(&self, id: &str) -> Result<bool> {
        let affected = self
            .connection()
            .execute("DELETE FROM projects WHERE id = ?1", params![id])
            .map_err(|err| ProGitError::Storage(format!("failed removing project: {err}")))?;
        Ok(affected > 0)
    }

    /// Update a project's detected Git remote URL and branch.
    pub fn update_project_git_info(
        &self,
        id: &str,
        remote_url: Option<&str>,
        branch: Option<&str>,
    ) -> Result<()> {
        let now = utc_now_rfc3339();
        self.connection()
            .execute(
                "UPDATE projects SET remote_url = ?1, default_branch = ?2, updated_at = ?3 WHERE id = ?4",
                params![remote_url, branch, now, id],
            )
            .map_err(|err| ProGitError::Storage(format!("failed updating project git info: {err}")))?;
        Ok(())
    }

    /// Update a project's lifecycle status (`active` / `archived`).
    pub fn set_project_status(&self, id: &str, status: ProjectStatus) -> Result<()> {
        let now = utc_now_rfc3339();
        self.connection()
            .execute(
                "UPDATE projects SET status = ?1, updated_at = ?2 WHERE id = ?3",
                params![status.as_str(), now, id],
            )
            .map_err(|err| {
                ProGitError::Storage(format!("failed updating project status: {err}"))
            })?;
        Ok(())
    }

    /// Update a project's `local` / `cloud` state (and optionally its local path).
    pub fn set_project_location_state(
        &self,
        id: &str,
        state: LocationState,
        local_path: Option<&str>,
    ) -> Result<()> {
        let now = utc_now_rfc3339();
        let status = match state {
            LocationState::Local => ProjectStatus::Active,
            LocationState::Cloud => ProjectStatus::Archived,
        };
        self.connection()
            .execute(
                "UPDATE projects
                 SET location_state = ?1,
                     status = ?2,
                     local_path = COALESCE(?3, local_path),
                     updated_at = ?4
                 WHERE id = ?5",
                params![state.as_str(), status.as_str(), local_path, now, id],
            )
            .map_err(|err| {
                ProGitError::Storage(format!("failed updating project location state: {err}"))
            })?;
        Ok(())
    }

    /// Record the timestamp of the latest verified encrypted backup.
    pub fn record_project_backup(&self, id: &str, timestamp: &str) -> Result<()> {
        let now = utc_now_rfc3339();
        self.connection()
            .execute(
                "UPDATE projects SET last_backup_at = ?1, updated_at = ?2 WHERE id = ?3",
                params![timestamp, now, id],
            )
            .map_err(|err| {
                ProGitError::Storage(format!("failed recording backup timestamp: {err}"))
            })?;
        Ok(())
    }

    /// Update editable metadata fields for a registered project.
    #[allow(clippy::too_many_arguments)]
    pub fn update_project_details(
        &self,
        id: &str,
        name: &str,
        app_name: Option<&str>,
        description: Option<&str>,
        visibility: Option<&str>,
        remote_url: Option<&str>,
        group: ProjectGroup,
    ) -> Result<()> {
        let trimmed_name = name.trim();
        if trimmed_name.is_empty() {
            return Err(ProGitError::Validation(
                "project name must not be empty".to_string(),
            ));
        }
        let norm_vis = visibility.map(|v| v.to_ascii_lowercase());
        let now = utc_now_rfc3339();
        self.connection()
            .execute(
                "UPDATE projects
                 SET name = ?1,
                     app_name = ?2,
                     description = ?3,
                     visibility = ?4,
                     remote_url = ?5,
                     project_group = ?6,
                     updated_at = ?7
                 WHERE id = ?8",
                params![
                    trimmed_name,
                    app_name,
                    description,
                    norm_vis,
                    remote_url,
                    group.as_str(),
                    now,
                    id
                ],
            )
            .map_err(|err| {
                ProGitError::Storage(format!("failed updating project details: {err}"))
            })?;
        Ok(())
    }

    /// Scan `root` for immediate subdirectories not yet registered in ProGit.
    pub fn scan_unregistered_folders(&self, root: &Path) -> Result<Vec<String>> {
        if !root.is_dir() {
            return Ok(Vec::new());
        }
        let known_names: HashSet<String> = self
            .list_projects()?
            .into_iter()
            .map(|p| p.name.to_ascii_lowercase())
            .collect();
        let ignored: HashSet<String> = DEFAULT_SCAN_IGNORE
            .iter()
            .map(|s| s.to_ascii_lowercase())
            .collect();

        let mut found = Vec::new();
        for entry in std::fs::read_dir(root)? {
            let entry = entry?;
            let meta = entry.metadata()?;
            if !meta.is_dir() {
                continue;
            }
            let name = entry.file_name().to_string_lossy().into_owned();
            let lower = name.to_ascii_lowercase();
            if name.starts_with('.') || ignored.contains(&lower) || known_names.contains(&lower) {
                continue;
            }
            found.push(name);
        }
        found.sort_by_key(|a| a.to_ascii_lowercase());
        Ok(found)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn project_crud_round_trip_and_uniqueness() {
        let db = match Database::open_in_memory() {
            Ok(db) => db,
            Err(err) => panic!("open_in_memory failed: {err}"),
        };

        let created = match db.add_project(&NewProject {
            name: "demo-app".to_string(),
            local_path: "/tmp/demo-app".to_string(),
            remote_url: Some("https://github.com/alice/demo-app.git".to_string()),
            default_branch: Some("main".to_string()),
            ..NewProject::default()
        }) {
            Ok(p) => p,
            Err(err) => panic!("add_project failed: {err}"),
        };

        // Duplicate name and duplicate path are rejected.
        assert!(db
            .add_project(&NewProject {
                name: "demo-app".to_string(),
                local_path: "/tmp/other".to_string(),
                ..NewProject::default()
            })
            .is_err());
        assert!(db
            .add_project(&NewProject {
                name: "other".to_string(),
                local_path: "/tmp/demo-app".to_string(),
                ..NewProject::default()
            })
            .is_err());

        assert_eq!(db.list_projects().ok().map(|v| v.len()), Some(1));
        assert!(db.find_project(&created.id).ok().flatten().is_some());
        assert!(db.find_project("demo-app").ok().flatten().is_some());

        assert!(db
            .set_project_status(&created.id, ProjectStatus::Archived)
            .is_ok());
        let fetched = db.find_project(&created.id).ok().flatten();
        assert_eq!(fetched.map(|p| p.status), Some(ProjectStatus::Archived));

        assert_eq!(db.remove_project(&created.id).ok(), Some(true));
        assert_eq!(db.list_projects().ok().map(|v| v.len()), Some(0));
    }

    #[test]
    fn cloud_upsert_location_transition_and_folder_scan() {
        let dir = match tempfile::tempdir() {
            Ok(d) => d,
            Err(e) => panic!("tempdir: {e}"),
        };
        assert!(std::fs::create_dir(dir.path().join("registered-app")).is_ok());
        assert!(std::fs::create_dir(dir.path().join("brand-new-app")).is_ok());
        assert!(std::fs::create_dir(dir.path().join(".hidden")).is_ok());
        assert!(std::fs::create_dir(dir.path().join("node_modules")).is_ok());

        let db = match Database::open_in_memory() {
            Ok(db) => db,
            Err(err) => panic!("open_in_memory failed: {err}"),
        };

        let (rec, inserted) = match db.upsert_imported_project(&NewProject {
            name: "registered-app".to_string(),
            local_path: dir.path().join("registered-app").display().to_string(),
            remote_url: Some("https://github.com/alice/registered-app.git".to_string()),
            app_name: Some("Registered App".to_string()),
            description: Some("Demo description".to_string()),
            visibility: Some("PRIVATE".to_string()),
            project_group: ProjectGroup::Main,
            location_state: LocationState::Local,
            ..NewProject::default()
        }) {
            Ok(r) => r,
            Err(e) => panic!("upsert: {e}"),
        };
        assert!(inserted);
        assert_eq!(rec.visibility.as_deref(), Some("private"));
        assert_eq!(rec.location_state, LocationState::Local);

        // Second upsert updates rather than duplicating.
        let (_, inserted_again) = match db.upsert_imported_project(&NewProject {
            name: "registered-app".to_string(),
            local_path: dir.path().join("registered-app").display().to_string(),
            project_group: ProjectGroup::Archived,
            location_state: LocationState::Cloud,
            ..NewProject::default()
        }) {
            Ok(r) => r,
            Err(e) => panic!("upsert 2: {e}"),
        };
        assert!(!inserted_again);
        let refreshed = db.find_project(&rec.id).ok().flatten();
        assert_eq!(
            refreshed.as_ref().map(|p| p.project_group),
            Some(ProjectGroup::Archived)
        );
        assert_eq!(
            refreshed.as_ref().map(|p| p.location_state),
            Some(LocationState::Cloud)
        );

        let unregistered = match db.scan_unregistered_folders(dir.path()) {
            Ok(v) => v,
            Err(e) => panic!("scan: {e}"),
        };
        assert_eq!(unregistered, vec!["brand-new-app"]);
    }
}
