//! SQLite persistence, path sanitization, `.part` staging, and atomic file commit engine.

pub mod db;
pub mod error;
pub mod sanitize;
pub mod staging;

pub use db::{HistoryRecord, StorageDb, TrustedDevice};
pub use error::StorageError;
pub use sanitize::{is_windows_reserved_name, sanitize_relative_path};
pub use staging::{atomic_commit, resolve_collision, staging_part_path};
