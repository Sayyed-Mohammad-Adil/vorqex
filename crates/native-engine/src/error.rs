//! Error types for the VORQEX Native Execution Engine.

use std::path::PathBuf;

/// Result alias using [`NativeExecError`].
pub type Result<T> = std::result::Result<T, NativeExecError>;

/// Errors returned during native binary inspection, verification, or execution.
#[derive(Debug, thiserror::Error)]
pub enum NativeExecError {
    /// Target binary does not exist or could not be read.
    #[error("binary I/O error at {path}: {source}")]
    Io {
        /// Binary filesystem path.
        path: PathBuf,
        /// Underlying OS error.
        #[source]
        source: std::io::Error,
    },

    /// Binary format is incompatible with the active host OS or CPU architecture.
    #[error("incompatible binary at {path}: {reason}")]
    IncompatibleBinary {
        /// Binary filesystem path.
        path: PathBuf,
        /// Reason for incompatibility.
        reason: String,
    },

    /// Binary is missing execute permission bits.
    #[error("binary at {0} is not marked executable")]
    NotExecutable(PathBuf),

    /// Pre-execution SHA-256 or Ed25519 signature verification failed.
    #[error("runtime verification failed for {path}: {reason}")]
    VerificationFailed {
        /// Binary filesystem path.
        path: PathBuf,
        /// Verification error details.
        reason: String,
    },

    /// Process engine failed to start or supervise the native binary.
    #[error("process execution failed: {0}")]
    Process(#[from] vorqex_process_engine::ProcessError),

    /// One-shot native command exceeded its configured timeout.
    #[error("native execution timed out after {0} ms")]
    Timeout(u64),
}

impl NativeExecError {
    /// Helper attaching filesystem path context to an I/O error.
    #[must_use]
    pub fn io(path: impl Into<PathBuf>, source: std::io::Error) -> Self {
        Self::Io {
            path: path.into(),
            source,
        }
    }
}
