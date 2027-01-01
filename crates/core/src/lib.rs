//! Core foundation crate for the **VORQEX** Universal Runtime & Infrastructure Platform.
//!
//! Provides shared error handling, adaptive operating modes (`Nano` through `Enterprise`),
//! zero-dependency host hardware & security diagnostics, validated TOML configuration,
//! and structured tracing bootstrap.

pub mod config;
pub mod diagnostics;
pub mod error;
pub mod logging;
pub mod mode;

pub use config::{ProjectConfig, ResourceLimits, VorqexConfig};
pub use diagnostics::{DetectedRuntime, SecurityPosture, SystemProfile};
pub use error::{Result, VorqexError};
pub use logging::{LogFormat, init_tracing};
pub use mode::{ModeCapabilities, OperatingMode};

/// Platform name.
pub const PLATFORM_NAME: &str = "VORQEX";

/// Platform tagline.
pub const TAGLINE: &str = "One Platform. Every Runtime. Every Server.";

/// Semantic version of the VORQEX workspace.
pub const VERSION: &str = env!("CARGO_PKG_VERSION");
