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

    /// Requested OS capability is unsupported or unavailable on this host.
    #[error("unsupported capability '{capability}' on {os}: {reason}")]
    UnsupportedCapability {
        /// Active operating system identifier.
        os: String,
        /// Requested capability identifier.
        capability: String,
        /// Human-readable explanation.
        reason: String,
    },

    /// A bounded resource limit (queue, state store, concurrency) was exceeded.
    #[error("capacity limit exceeded for {resource}: max {limit}")]
    CapacityExceeded {
        /// Name of the bounded resource.
        resource: String,
        /// Configured upper bound.
        limit: usize,
    },

    /// An action was denied by the policy engine.
    #[error("policy denied action '{action}': {reason}")]
    PolicyDenied {
        /// Action identifier that was evaluated.
        action: String,
        /// Denial reason returned by the matching policy rule.
        reason: String,
    },

    /// Component lifecycle transition error.
    #[error("lifecycle error in component '{component}': {reason}")]
    Lifecycle {
        /// Component name.
        component: String,
        /// Failure details.
        reason: String,
    },

    /// Background task execution error.
    #[error("task error ({task_id}): {reason}")]
    Task {
        /// Task identifier.
        task_id: String,
        /// Failure details.
        reason: String,
    },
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
