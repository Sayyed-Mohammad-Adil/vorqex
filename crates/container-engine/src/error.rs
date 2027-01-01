//! Error types for the VORQEX Container Engine.

use std::path::PathBuf;

/// Result alias using [`ContainerError`].
pub type Result<T> = std::result::Result<T, ContainerError>;

/// Errors returned by container creation, OCI bundle generation, and lifecycle management.
#[derive(Debug, thiserror::Error)]
pub enum ContainerError {
    /// Invalid container specification or unsafe path.
    #[error("invalid container specification: {0}")]
    InvalidSpec(String),

    /// A container with the given ID already exists.
    #[error("container '{0}' already exists")]
    AlreadyExists(String),

    /// Requested container ID was not found.
    #[error("container '{0}' not found")]
    NotFound(String),

    /// Container capacity limit exceeded for this operating mode.
    #[error("container capacity limit exceeded (max {0})")]
    CapacityExceeded(usize),

    /// Requested isolation or OS capability is not supported on this host.
    #[error("container security/capability violation for '{id}': {reason}")]
    SecurityViolation {
        /// Container identifier.
        id: String,
        /// Violation details.
        reason: String,
    },

    /// Invalid state transition (e.g., starting an already running container).
    #[error("invalid state transition for container '{id}': {reason}")]
    InvalidState {
        /// Container identifier.
        id: String,
        /// Details.
        reason: String,
    },

    /// Filesystem I/O error managing OCI bundles or rootfs.
    #[error("container I/O error at {path}: {source}")]
    Io {
        /// Associated filesystem path.
        path: PathBuf,
        /// Underlying OS error.
        #[source]
        source: std::io::Error,
    },

    /// Underlying process engine error.
    #[error("container process error: {0}")]
    Process(#[from] vorqex_process_engine::ProcessError),

    /// JSON serialization error for OCI `config.json`.
    #[error("OCI config serialization failed: {0}")]
    OciSerialization(#[from] serde_json::Error),
}

impl ContainerError {
    /// Helper attaching filesystem path context to an I/O error.
    #[must_use]
    pub fn io(path: impl Into<PathBuf>, source: std::io::Error) -> Self {
        Self::Io {
            path: path.into(),
            source,
        }
    }
}
