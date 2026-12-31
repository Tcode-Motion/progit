//! `progit-storage` — Local SQLite database layer storing application metadata,
//! schema migration history, and registered project records.

pub mod activity;
pub mod db;
pub mod migrations;
pub mod projects;

pub use activity::ActivityRecord;
pub use db::{inspect_file, Database, DatabaseInspection, IntegrityReport};
pub use migrations::CURRENT_SCHEMA_VERSION;
pub use projects::{LocationState, NewProject, ProjectGroup, ProjectRecord, ProjectStatus};
