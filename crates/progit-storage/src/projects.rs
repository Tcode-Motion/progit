//! Registered project persistence in the local SQLite database.

use rusqlite::{params, OptionalExtension, Row};
use serde::Serialize;
use uuid::Uuid;

use progit_core::time::utc_now_rfc3339;
use progit_core::{ProGitError, Result};

use crate::db::Database;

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

/// Stored metadata for a registered ProGit project.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct ProjectRecord {
    /// Unique project UUID.
    pub id: String,
    /// Unique human-friendly project name.
    pub name: String,
    /// Canonical local filesystem path.
    pub local_path: String,
    /// Current lifecycle state.
    pub status: ProjectStatus,
    /// Associated Git remote URL, if detected/configured.
    pub remote_url: Option<String>,
    /// Default or last-seen branch name.
    pub default_branch: Option<String>,
    /// Timestamp of the last verified encrypted backup (Phase 5+).
    pub last_backup_at: Option<String>,
    /// RFC 3339 creation timestamp.
    pub created_at: String,
    /// RFC 3339 last-update timestamp.
    pub updated_at: String,
}

/// Parameters required to register a new project.
#[derive(Debug, Clone)]
pub struct NewProject {
    /// Unique project name.
    pub name: String,
    /// Canonical local path string.
    pub local_path: String,
    /// Optional Git remote URL.
    pub remote_url: Option<String>,
    /// Optional branch name.
    pub default_branch: Option<String>,
}

fn map_project_row(row: &Row<'_>) -> rusqlite::Result<ProjectRecord> {
    let status_raw: String = row.get(3)?;
    Ok(ProjectRecord {
        id: row.get(0)?,
        name: row.get(1)?,
        local_path: row.get(2)?,
        status: ProjectStatus::from_db(&status_raw),
        remote_url: row.get(4)?,
        default_branch: row.get(5)?,
        last_backup_at: row.get(6)?,
        created_at: row.get(7)?,
        updated_at: row.get(8)?,
    })
}

impl Database {
    /// Register a new local project in the SQLite registry.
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
        self.connection()
            .execute(
                "INSERT INTO projects
                    (id, name, local_path, status, remote_url, default_branch, last_backup_at, created_at, updated_at)
                 VALUES (?1, ?2, ?3, ?4, ?5, ?6, NULL, ?7, ?7)",
                params![
                    id,
                    trimmed_name,
                    input.local_path,
                    ProjectStatus::Active.as_str(),
                    input.remote_url,
                    input.default_branch,
                    now
                ],
            )
            .map_err(|err| ProGitError::Storage(format!("failed inserting project: {err}")))?;

        Ok(ProjectRecord {
            id,
            name: trimmed_name.to_string(),
            local_path: input.local_path.clone(),
            status: ProjectStatus::Active,
            remote_url: input.remote_url.clone(),
            default_branch: input.default_branch.clone(),
            last_backup_at: None,
            created_at: now.clone(),
            updated_at: now,
        })
    }

    /// List all registered projects ordered by name.
    pub fn list_projects(&self) -> Result<Vec<ProjectRecord>> {
        let mut stmt = self
            .connection()
            .prepare(
                "SELECT id, name, local_path, status, remote_url, default_branch, last_backup_at, created_at, updated_at
                 FROM projects ORDER BY name ASC",
            )
            .map_err(|err| ProGitError::Storage(format!("failed preparing list_projects: {err}")))?;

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
        self.connection()
            .query_row(
                "SELECT id, name, local_path, status, remote_url, default_branch, last_backup_at, created_at, updated_at
                 FROM projects
                 WHERE id = ?1 OR name = ?1 OR local_path = ?1
                 LIMIT 1",
                params![trimmed],
                map_project_row,
            )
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
        }) {
            Ok(p) => p,
            Err(err) => panic!("add_project failed: {err}"),
        };

        // Duplicate name and duplicate path are rejected.
        assert!(db
            .add_project(&NewProject {
                name: "demo-app".to_string(),
                local_path: "/tmp/other".to_string(),
                remote_url: None,
                default_branch: None,
            })
            .is_err());
        assert!(db
            .add_project(&NewProject {
                name: "other".to_string(),
                local_path: "/tmp/demo-app".to_string(),
                remote_url: None,
                default_branch: None,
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
}
