//! Error types for the VORQEX Runtime Manager.

use std::path::PathBuf;

/// Result alias using [`RuntimeError`].
pub type Result<T> = std::result::Result<T, RuntimeError>;

/// Errors returned by runtime registration, discovery, probing, and execution.
#[derive(Debug, thiserror::Error)]
pub enum RuntimeError {
    /// Requested runtime ID is not registered in the [`crate::RuntimeRegistry`].
    #[error("runtime '{0}' is not registered")]
    UnknownRuntime(String),

    /// A runtime with the same ID was already registered.
    #[error("runtime '{0}' is already registered")]
    AlreadyRegistered(String),

    /// Automatic runtime detection found no matching runtime for the project directory.
    #[error("could not auto-detect a supported runtime in {0}")]
    AutoDetectFailed(PathBuf),

    /// Runtime adapter is registered, but its host toolchain/binary is not installed.
    #[error("runtime '{runtime}' is not installed ({install_hint})")]
    NotInstalled {
        /// Canonical runtime identifier.
        runtime: String,
        /// Actionable installation hint.
        install_hint: String,
    },

    /// Failed to construct a valid launch plan for the target application.
    #[error("failed to prepare launch for runtime '{runtime}': {reason}")]
    LaunchPlanFailed {
        /// Canonical runtime identifier.
        runtime: String,
        /// Failure details.
        reason: String,
    },

    /// Underlying process engine execution error.
    #[error("process execution failed: {0}")]
    Process(#[from] vorqex_process_engine::ProcessError),

    /// Internal lock poisoned.
    #[error("internal runtime registry lock poisoned")]
    LockPoisoned,
}
