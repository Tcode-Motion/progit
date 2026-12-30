//! `progit-storage` — Local SQLite database layer storing application metadata
//! and schema migration history (with project registry tables added in Phase 2).

pub mod db;
pub mod migrations;

pub use db::{inspect_file, Database, DatabaseInspection, IntegrityReport};
pub use migrations::CURRENT_SCHEMA_VERSION;
