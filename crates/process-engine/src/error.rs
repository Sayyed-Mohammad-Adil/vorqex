//! Error types for the VORQEX Process Engine.

/// Result alias using [`ProcessError`].
pub type Result<T> = std::result::Result<T, ProcessError>;

/// Errors returned by process management and supervision operations.
#[derive(Debug, thiserror::Error)]
pub enum ProcessError {
    /// Invalid process specification.
    #[error("invalid process specification: {0}")]
    InvalidSpec(String),

    /// A process with the given ID is already registered.
    #[error("process '{0}' already exists")]
    AlreadyExists(String),

    /// Requested process ID was not found.
    #[error("process '{0}' not found")]
    NotFound(String),

    /// Maximum managed process capacity reached for this operating mode.
    #[error("process capacity limit exceeded (max {0})")]
    CapacityExceeded(usize),

    /// Isolation or security policy rejected the process launch.
    #[error("security policy rejected process '{id}': {reason}")]
    SecurityViolation {
        /// Process identifier.
        id: String,
        /// Rejection reason.
        reason: String,
    },

    /// OS failed to spawn the process executable.
    #[error("failed to spawn process '{id}': {source}")]
    SpawnFailed {
        /// Process identifier.
        id: String,
        /// Underlying OS error.
        #[source]
        source: std::io::Error,
    },

    /// Failed to stop or signal the supervised process.
    #[error("failed to stop process '{id}': {reason}")]
    StopFailed {
        /// Process identifier.
        id: String,
        /// Failure details.
        reason: String,
    },
}

impl From<ProcessError> for vorqex_core::VorqexError {
    fn from(err: ProcessError) -> Self {
        Self::Init(err.to_string())
    }
}
