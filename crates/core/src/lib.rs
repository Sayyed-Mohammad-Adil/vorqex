//! Core foundation & platform engine crate for the **VORQEX** Universal Runtime & Infrastructure Platform.
//!
//! Provides:
//! - Unified error handling (`VorqexError`)
//! - Adaptive operating modes (`Nano` through `Enterprise`)
//! - Cross-platform Universal OS Abstraction Layer (`os`) with Linux, Windows, macOS, BSD, and Android adapters
//! - Core Platform Engine (`engine`) with bounded Event Bus, versioned State Store, Lifecycle Manager,
//!   bounded Task Manager, and Policy Engine
//! - Validated TOML configuration (`config`), diagnostics (`diagnostics`), and structured tracing (`logging`)

pub mod config;
pub mod diagnostics;
pub mod engine;
pub mod error;
pub mod logging;
pub mod mode;
pub mod os;

pub use config::{ProjectConfig, ResourceLimits, VorqexConfig};
pub use diagnostics::{DetectedRuntime, SecurityPosture, SystemProfile};
pub use engine::{
    ComponentState, CoreEngine, EventBus, EventEnvelope, LifecycleComponent, LifecycleManager,
    PlatformEvent, PolicyContext, PolicyDecision, PolicyEngine, PolicyRule, StateEntry, StateStore,
    TaskManager, TaskRecord, TaskStatus,
};
pub use error::{Result, VorqexError};
pub use logging::{LogFormat, init_tracing};
pub use mode::{ModeCapabilities, OperatingMode};
pub use os::{
    CapabilityStatus, CpuArch, HardwareSnapshot, OsAdapter, OsCapability, OsCapabilityMatrix,
    OsFamily, current_os_adapter,
};

/// Platform name.
pub const PLATFORM_NAME: &str = "VORQEX";

/// Platform tagline.
pub const TAGLINE: &str = "One Platform. Every Runtime. Every Server.";

/// Semantic version of the VORQEX workspace.
pub const VERSION: &str = env!("CARGO_PKG_VERSION");
