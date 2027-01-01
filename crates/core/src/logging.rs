//! Structured logging and tracing initialization for VORQEX binaries.

use tracing_subscriber::EnvFilter;

use crate::error::{Result, VorqexError};

/// Output format for structured logs.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum LogFormat {
    /// Human-readable compact terminal output.
    Compact,
    /// Structured JSON lines for log aggregators.
    Pretty,
}

/// Initializes the global `tracing` subscriber using `VORQEX_LOG` or `default_level`.
pub fn init_tracing(default_level: &str, format: LogFormat) -> Result<()> {
    let filter = EnvFilter::try_from_env("VORQEX_LOG")
        .or_else(|_| EnvFilter::try_from_default_env())
        .or_else(|_| EnvFilter::try_new(default_level))
        .map_err(|e| VorqexError::Init(format!("invalid log filter '{default_level}': {e}")))?;

    let builder = tracing_subscriber::fmt()
        .with_env_filter(filter)
        .with_target(true);

    let res = match format {
        LogFormat::Compact => builder.compact().try_init(),
        LogFormat::Pretty => builder.pretty().try_init(),
    };

    res.map_err(|e| VorqexError::Init(e.to_string()))
}
