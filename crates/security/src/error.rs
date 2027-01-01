//! Error types for the VORQEX Security Engine.

use std::path::PathBuf;

/// Result alias using [`SecurityError`].
pub type Result<T> = std::result::Result<T, SecurityError>;

/// Errors returned by authentication, authorization, cryptography, TLS, and isolation checks.
#[derive(Debug, thiserror::Error)]
pub enum SecurityError {
    /// Invalid credentials or password verification failure.
    #[error("authentication failed: {0}")]
    AuthenticationFailed(String),

    /// Token is malformed, tampered, or expired.
    #[error("invalid or expired token: {0}")]
    InvalidToken(String),

    /// Caller lacks required RBAC permission.
    #[error("access denied for '{actor}' on '{resource}:{action}'")]
    AccessDenied {
        /// Identity attempting the action.
        actor: String,
        /// Target resource.
        resource: String,
        /// Requested action.
        action: String,
    },

    /// Cryptographic encryption, decryption, or key derivation error.
    #[error("cryptographic error: {0}")]
    Crypto(String),

    /// Requested secret was not found in the vault.
    #[error("secret '{0}' not found")]
    SecretNotFound(String),

    /// Bounded vault capacity exceeded.
    #[error("secret vault capacity exceeded (max {0})")]
    VaultCapacityExceeded(usize),

    /// Invalid TLS or mTLS configuration.
    #[error("invalid TLS configuration: {0}")]
    InvalidTlsConfig(String),

    /// Artifact digest or Ed25519 signature verification failed.
    #[error("supply-chain verification failed: {0}")]
    VerificationFailed(String),

    /// Isolation profile requires an unsupported OS capability or violates rootless policy.
    #[error("isolation policy error: {0}")]
    IsolationViolation(String),

    /// Missing required filesystem path (e.g., TLS certificate or key).
    #[error("required security file missing at {0}")]
    MissingFile(PathBuf),

    /// Internal lock poisoned.
    #[error("internal security lock poisoned")]
    LockPoisoned,
}

impl From<SecurityError> for vorqex_core::VorqexError {
    fn from(err: SecurityError) -> Self {
        Self::Init(err.to_string())
    }
}
