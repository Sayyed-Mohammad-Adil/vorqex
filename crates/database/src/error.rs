//! Error types for the VORQEX Database Engine.

use std::path::PathBuf;

/// Result alias using [`DatabaseError`].
pub type Result<T> = std::result::Result<T, DatabaseError>;

/// Errors returned by database engine operations.
#[derive(Debug, thiserror::Error)]
pub enum DatabaseError {
    /// Invalid database or cache configuration.
    #[error("invalid database configuration: {0}")]
    InvalidConfig(String),

    /// SQLite backend error.
    #[cfg(feature = "sqlite")]
    #[error("sqlite error: {0}")]
    Sqlite(#[from] rusqlite::Error),

    /// Filesystem I/O error during backup, recovery, or initialization.
    #[error("database I/O error at {path}: {source}")]
    Io {
        /// Associated filesystem path.
        path: PathBuf,
        /// Underlying OS error.
        #[source]
        source: std::io::Error,
    },

    /// Schema migration failure.
    #[error("migration v{version} ({name}) failed: {reason}")]
    Migration {
        /// Migration version number.
        version: u32,
        /// Migration name.
        name: String,
        /// Failure details.
        reason: String,
    },

    /// Database integrity verification failed (e.g., corrupted backup or file).
    #[error("database integrity check failed: {0}")]
    IntegrityFailed(String),

    /// Requested backend feature is not enabled or configured.
    #[error("database backend unavailable: {0}")]
    BackendUnavailable(String),

    /// Internal synchronization lock was poisoned.
    #[error("internal database lock poisoned")]
    LockPoisoned,
}

impl DatabaseError {
    /// Helper to attach path context to a [`std::io::Error`].
    #[must_use]
    pub fn io(path: impl Into<PathBuf>, source: std::io::Error) -> Self {
        Self::Io {
            path: path.into(),
            source,
        }
    }
}

impl From<DatabaseError> for vorqex_core::VorqexError {
    fn from(err: DatabaseError) -> Self {
        Self::Init(err.to_string())
    }
}
