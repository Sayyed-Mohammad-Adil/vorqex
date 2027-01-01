//! Error types for the VORQEX Universal Build Engine.

use std::path::PathBuf;

/// Result alias using [`BuildError`].
pub type Result<T> = std::result::Result<T, BuildError>;

/// Errors returned by build planning, dependency resolution, caching, and compilation.
#[derive(Debug, thiserror::Error)]
pub enum BuildError {
    /// No recognized build manifest was found in the project directory.
    #[error("could not detect a supported build system in {0}")]
    UnsupportedProject(PathBuf),

    /// Required build tool is not installed on `PATH`.
    #[error("required build tool '{tool}' is not installed ({install_hint})")]
    ToolNotInstalled {
        /// Missing executable name.
        tool: String,
        /// Installation guidance.
        install_hint: String,
    },

    /// A build or dependency step exited with a non-zero code.
    #[error("build step '{step}' failed (exit {exit_code:?}): {stderr}")]
    StepFailed {
        /// Step name (e.g., `"cargo-build"`).
        step: String,
        /// Process exit code if available.
        exit_code: Option<i32>,
        /// Captured stderr output.
        stderr: String,
    },

    /// A build step exceeded its configured timeout.
    #[error("build step '{step}' timed out after {timeout_ms} ms")]
    Timeout {
        /// Step name.
        step: String,
        /// Timeout ceiling in milliseconds.
        timeout_ms: u64,
    },

    /// Filesystem I/O error.
    #[error("build I/O error at {path}: {source}")]
    Io {
        /// Associated filesystem path.
        path: PathBuf,
        /// Underlying OS error.
        #[source]
        source: std::io::Error,
    },

    /// Cache serialization or persistence error.
    #[error("build cache error: {0}")]
    Cache(String),
}

impl BuildError {
    /// Helper attaching filesystem path context to an I/O error.
    #[must_use]
    pub fn io(path: impl Into<PathBuf>, source: std::io::Error) -> Self {
        Self::Io {
            path: path.into(),
            source,
        }
    }
}
