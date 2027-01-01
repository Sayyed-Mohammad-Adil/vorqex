//! Unified error types for VORQEX core and dependent engines.

use std::path::PathBuf;

/// Result alias using [`VorqexError`].
pub type Result<T> = std::result::Result<T, VorqexError>;

/// Top-level error type for VORQEX foundation operations.
#[derive(Debug, thiserror::Error)]
pub enum VorqexError {
    /// Failed to read or write a filesystem path.
    #[error("I/O error at {path}: {source}")]
    Io {
        /// Filesystem path associated with the error.
        path: PathBuf,
        /// Underlying OS I/O error.
        #[source]
        source: std::io::Error,
    },

    /// Failed to parse TOML configuration.
    #[error("invalid TOML configuration: {0}")]
    TomlParse(#[from] toml::de::Error),

    /// Failed to serialize TOML configuration.
    #[error("failed to serialize TOML configuration: {0}")]
    TomlSerialize(#[from] toml::ser::Error),

    /// Invalid configuration or input parameter.
    #[error("validation error: {0}")]
    Validation(String),

    /// Invalid operating mode string.
    #[error("unknown operating mode '{0}' (expected: nano, lite, standard, full, enterprise)")]
    InvalidOperatingMode(String),

    /// Configuration file already exists when initializing without overwrite.
    #[error("configuration already exists at {0}")]
    AlreadyExists(PathBuf),

    /// Failed to initialize tracing or runtime infrastructure.
    #[error("initialization error: {0}")]
    Init(String),
}

impl VorqexError {
    /// Helper to attach path context to a [`std::io::Error`].
    #[must_use]
    pub fn io(path: impl Into<PathBuf>, source: std::io::Error) -> Self {
        Self::Io {
            path: path.into(),
            source,
        }
    }
}
