//! Unified error types for the VORQEX AI Infrastructure & Security Engine.

use thiserror::Error;

/// Errors returned by `vorqex-ai-engine`.
#[derive(Debug, Error)]
pub enum AiError {
    /// Filesystem I/O failure.
    #[error("AI engine I/O error at {path}: {reason}")]
    Io {
        /// Target file path.
        path: String,
        /// Underlying error description.
        reason: String,
    },

    /// Requested entity (model, backend, service, agent) was not found.
    #[error("AI entity not found: {0}")]
    NotFound(String),

    /// Policy, license, privacy, or authorization denial.
    #[error("AI policy denied: {0}")]
    PolicyDenied(String),

    /// Model checksum or publisher signature verification failed.
    #[error("AI model integrity verification failed: {0}")]
    IntegrityFailure(String),

    /// Configured RAM or VRAM budget would be exceeded.
    #[error("AI resource budget exceeded: requested {requested_mb} MiB > budget {budget_mb} MiB")]
    ResourceBudgetExceeded {
        /// Total requested memory in MiB.
        requested_mb: u64,
        /// Configured hard memory budget in MiB.
        budget_mb: u64,
    },

    /// Backend cannot run the requested model format, quantization, or hardware.
    #[error("backend '{backend}' incompatible: {reason}")]
    IncompatibleBackend {
        /// Backend identifier.
        backend: String,
        /// Reason for incompatibility.
        reason: String,
    },

    /// Bounded request queue is full (backpressure).
    #[error("AI task queue full (capacity {0})")]
    QueueFull(usize),

    /// Internal lock poisoned.
    #[error("AI engine internal lock poisoned")]
    LockPoisoned,
}

/// Convenience result alias.
pub type Result<T> = std::result::Result<T, AiError>;
