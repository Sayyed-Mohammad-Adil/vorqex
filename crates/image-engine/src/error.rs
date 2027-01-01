//! Error types for the VORQEX Image Engine.

use std::path::PathBuf;

/// Result alias using [`ImageError`].
pub type Result<T> = std::result::Result<T, ImageError>;

/// Errors returned by image parsing, packing, verification, unpacking, and pruning.
#[derive(Debug, thiserror::Error)]
pub enum ImageError {
    /// Invalid OCI image reference string.
    #[error("invalid image reference '{0}': {1}")]
    InvalidReference(String, String),

    /// Requested image tag or digest was not found in the local image store.
    #[error("image '{0}' not found")]
    NotFound(String),

    /// Content-addressed blob missing or SHA-256 digest verification failed.
    #[error("image integrity check failed for {digest}: {reason}")]
    IntegrityFailed {
        /// Expected blob digest (`sha256:...`).
        digest: String,
        /// Failure details.
        reason: String,
    },

    /// Unsafe path detected while packing or unpacking an image layer.
    #[error("unsafe layer entry path '{0}' rejected")]
    UnsafePath(String),

    /// Ed25519 signature verification failed.
    #[error("image signature verification failed: {0}")]
    SignatureFailed(String),

    /// Filesystem I/O error.
    #[error("image store I/O error at {path}: {source}")]
    Io {
        /// Associated filesystem path.
        path: PathBuf,
        /// Underlying OS error.
        #[source]
        source: std::io::Error,
    },

    /// JSON serialization/deserialization error.
    #[error("OCI image JSON error: {0}")]
    Json(#[from] serde_json::Error),
}

impl ImageError {
    /// Helper attaching filesystem path context to an I/O error.
    #[must_use]
    pub fn io(path: impl Into<PathBuf>, source: std::io::Error) -> Self {
        Self::Io {
            path: path.into(),
            source,
        }
    }
}
