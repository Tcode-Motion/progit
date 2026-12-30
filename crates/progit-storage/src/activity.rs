//! Non-sensitive persisted operation activity history (Migration 3).
//!
//! Never stores passphrases, recovery phrases, tokens, or encryption keys.

use rusqlite::params;
use serde::Serialize;
use uuid::Uuid;

use progit_core::redact::redact_secrets;
use progit_core::time::utc_now_rfc3339;
use progit_core::{ProGitError, Result};

use crate::db::Database;

/// Persisted operation activity entry.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct ActivityRecord {
    /// Unique activity UUID.
    pub id: String,
    /// Optional associated project UUID.
    pub project_id: Option<String>,
    /// Short operation name (e.g., `backup`, `push`, `register_project`).
    pub operation: String,
    /// Outcome (`success` or `error`).
    pub status: String,
    /// Redacted non-sensitive summary.
    pub summary: String,
    /// RFC 3339 start timestamp.
    pub started_at: String,
    /// RFC 3339 finish timestamp.
    pub finished_at: String,
}

impl Database {
    /// Persist a non-sensitive activity log entry (always redacted).
    pub fn record_activity(
        &self,
        project_id: Option<&str>,
        operation: &str,
        status: &str,
        summary: &str,
    ) -> Result<ActivityRecord> {
        let id = Uuid::new_v4().to_string();
        let now = utc_now_rfc3339();
        let safe_summary = redact_secrets(summary);
        self.connection()
            .execute(
                "INSERT INTO activity_log (id, project_id, operation, status, summary, started_at, finished_at)
                 VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?6)",
                params![id, project_id, operation, status, safe_summary, now],
            )
            .map_err(|err| ProGitError::Storage(format!("failed recording activity: {err}")))?;

        Ok(ActivityRecord {
            id,
            project_id: project_id.map(str::to_string),
            operation: operation.to_string(),
            status: status.to_string(),
            summary: safe_summary,
            started_at: now.clone(),
            finished_at: now,
        })
    }

    /// List recent activity records ordered newest first.
    pub fn list_activity(&self, limit: usize) -> Result<Vec<ActivityRecord>> {
        let mut stmt = self
            .connection()
            .prepare(
                "SELECT id, project_id, operation, status, summary, started_at, finished_at
                 FROM activity_log ORDER BY rowid DESC LIMIT ?1",
            )
            .map_err(|err| {
                ProGitError::Storage(format!("failed preparing list_activity: {err}"))
            })?;

        let rows = stmt
            .query_map(params![limit.clamp(1, 500) as i64], |row| {
                Ok(ActivityRecord {
                    id: row.get(0)?,
                    project_id: row.get(1)?,
                    operation: row.get(2)?,
                    status: row.get(3)?,
                    summary: row.get(4)?,
                    started_at: row.get(5)?,
                    finished_at: row.get(6)?,
                })
            })
            .map_err(|err| ProGitError::Storage(format!("failed querying activity_log: {err}")))?;

        let mut out = Vec::new();
        for row in rows {
            out.push(row.map_err(|err| {
                ProGitError::Storage(format!("activity row decode error: {err}"))
            })?);
        }
        Ok(out)
    }

    /// Rename an existing registered project entry.
    pub fn rename_project(&self, id: &str, new_name: &str) -> Result<()> {
        let trimmed = new_name.trim();
        if trimmed.is_empty() {
            return Err(ProGitError::Validation(
                "new project name must not be empty".to_string(),
            ));
        }
        let now = utc_now_rfc3339();
        let affected = self
            .connection()
            .execute(
                "UPDATE projects SET name = ?1, updated_at = ?2 WHERE id = ?3",
                params![trimmed, now, id],
            )
            .map_err(|err| ProGitError::Storage(format!("failed renaming project: {err}")))?;
        if affected == 0 {
            return Err(ProGitError::Validation("project not found".to_string()));
        }
        Ok(())
    }

    /// Update a registered project's local path (used when relocating safely).
    pub fn update_project_path(&self, id: &str, new_path: &str) -> Result<()> {
        let now = utc_now_rfc3339();
        let affected = self
            .connection()
            .execute(
                "UPDATE projects SET local_path = ?1, updated_at = ?2 WHERE id = ?3",
                params![new_path.trim(), now, id],
            )
            .map_err(|err| ProGitError::Storage(format!("failed updating project path: {err}")))?;
        if affected == 0 {
            return Err(ProGitError::Validation("project not found".to_string()));
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn activity_log_redacts_secrets_and_orders_newest_first() {
        let db = match Database::open_in_memory() {
            Ok(db) => db,
            Err(e) => panic!("db failed: {e}"),
        };
        assert_eq!(db.schema_version().ok(), Some(3));
        assert!(db
            .record_activity(None, "sync", "success", "pushed main")
            .is_ok());
        assert!(db
            .record_activity(None, "auth", "error", "token=ghp_supersecret123")
            .is_ok());
        let rows = db.list_activity(10).unwrap_or_default();
        assert_eq!(rows.len(), 2);
        assert_eq!(rows[0].operation, "auth");
        assert!(!rows[0].summary.contains("supersecret123"));
    }
}
