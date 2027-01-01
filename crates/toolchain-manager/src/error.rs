//! Error types for the VORQEX Native Toolchain Manager.

use std::path::PathBuf;

/// Result alias using [`ToolchainError`].
pub type Result<T> = std::result::Result<T, ToolchainError>;

/// Errors returned by native toolchain discovery and compilation.
#[derive(Debug, thiserror::Error)]
pub enum ToolchainError {
    /// Required native compiler/toolchain is not installed on the host.
    #[error("native toolchain '{toolchain}' is not installed ({install_hint})")]
    NotInstalled {
        /// Toolchain identifier.
        toolchain: String,
        /// Actionable installation guidance.
        install_hint: String,
    },

    /// Source file or directory does not exist or is invalid.
    #[error("invalid source path: {0}")]
    InvalidSource(PathBuf),

    /// Compiler exited with a non-zero status code.
    #[error("compilation with '{toolchain}' failed (exit {exit_code:?}): {stderr}")]
    CompileFailed {
        /// Compiler executable name.
        toolchain: String,
        /// Process exit code if available.
        exit_code: Option<i32>,
        /// Captured compiler stderr output.
        stderr: String,
    },

    /// Compilation exceeded the configured timeout.
    #[error("compilation with '{toolchain}' timed out after {timeout_ms} ms")]
    Timeout {
        /// Compiler executable name.
        toolchain: String,
        /// Timeout ceiling in milliseconds.
        timeout_ms: u64,
    },

    /// Filesystem I/O error.
    #[error("toolchain I/O error at {path}: {source}")]
    Io {
        /// Associated filesystem path.
        path: PathBuf,
        /// Underlying OS error.
        #[source]
        source: std::io::Error,
    },
}

impl ToolchainError {
    /// Helper attaching filesystem path context to an I/O error.
    #[must_use]
    pub fn io(path: impl Into<PathBuf>, source: std::io::Error) -> Self {
        Self::Io {
            path: path.into(),
            source,
        }
    }
}
