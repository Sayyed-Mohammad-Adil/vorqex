//! Adaptive operating modes for ultra-lightweight through enterprise deployments.

use std::fmt;
use std::str::FromStr;

use serde::{Deserialize, Serialize};

use crate::error::VorqexError;

/// Five adaptive operating modes defined by the VORQEX architecture.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum OperatingMode {
    /// Minimal node agent, native process management, essential monitoring (~1 GB RAM class).
    Nano,
    /// Lightweight API, process engine, selected runtime adapters, SQLite metadata (~2 GB RAM class).
    Lite,
    /// Container support, build engine, local deployments, optional Redis/DB (~4 GB RAM class).
    Standard,
    /// Dashboard, multiple runtimes, advanced monitoring, automation (~8–16 GB RAM class).
    Full,
    /// Distributed control plane, multi-node orchestration, HA, cluster monitoring (32 GB+ RAM class).
    Enterprise,
}

/// Feature capabilities enabled by default for an [`OperatingMode`].
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[allow(clippy::struct_excessive_bools)]
pub struct ModeCapabilities {
    /// Native process management and supervision.
    pub process_engine: bool,
    /// Local SQLite metadata store.
    pub local_sqlite: bool,
    /// Independent container engine and image support.
    pub container_engine: bool,
    /// Universal build engine.
    pub build_engine: bool,
    /// Independently deployable web dashboard integration.
    pub dashboard: bool,
    /// `XScript` automation engine.
    pub automation: bool,
    /// Distributed control plane and multi-node orchestration.
    pub distributed_orchestration: bool,
}

impl OperatingMode {
    /// Selects the recommended operating mode based on available host RAM in MiB.
    ///
    /// Thresholds align with the hardware compatibility table in the Master Specification:
    /// - `< 1536 MiB` (~1 GB) -> [`OperatingMode::Nano`]
    /// - `< 3072 MiB` (~2 GB) -> [`OperatingMode::Lite`]
    /// - `< 6144 MiB` (~4 GB) -> [`OperatingMode::Standard`]
    /// - `< 24576 MiB` (~8–16 GB) -> [`OperatingMode::Full`]
    /// - `>= 24576 MiB` (32 GB+) -> [`OperatingMode::Enterprise`]
    #[must_use]
    pub const fn recommended_for_ram_mb(total_ram_mb: u64) -> Self {
        if total_ram_mb < 1536 {
            Self::Nano
        } else if total_ram_mb < 3072 {
            Self::Lite
        } else if total_ram_mb < 6144 {
            Self::Standard
        } else if total_ram_mb < 24576 {
            Self::Full
        } else {
            Self::Enterprise
        }
    }

    /// Computes a conservative default Tokio worker thread count for this mode.
    #[must_use]
    pub fn default_tokio_workers(self, cpu_cores: usize) -> usize {
        let cores = cpu_cores.max(1);
        match self {
            Self::Nano => 1,
            Self::Lite => cores.min(2),
            Self::Standard => cores.min(4),
            Self::Full => cores.min(8),
            Self::Enterprise => cores,
        }
    }

    /// Returns the default bounded channel capacity for internal message passing.
    #[must_use]
    pub const fn default_channel_capacity(self) -> usize {
        match self {
            Self::Nano => 64,
            Self::Lite => 128,
            Self::Standard => 256,
            Self::Full => 512,
            Self::Enterprise => 1024,
        }
    }

    /// Returns the engineering idle RAM target in MiB where defined by specification.
    #[must_use]
    pub const fn target_idle_ram_mb(self) -> Option<u64> {
        match self {
            Self::Nano => Some(30),
            Self::Lite => Some(60),
            Self::Standard | Self::Full | Self::Enterprise => None,
        }
    }

    /// Returns the capability matrix enabled by default in this mode.
    #[must_use]
    pub const fn capabilities(self) -> ModeCapabilities {
        match self {
            Self::Nano => ModeCapabilities {
                process_engine: true,
                local_sqlite: false,
                container_engine: false,
                build_engine: false,
                dashboard: false,
                automation: false,
                distributed_orchestration: false,
            },
            Self::Lite => ModeCapabilities {
                process_engine: true,
                local_sqlite: true,
                container_engine: false,
                build_engine: false,
                dashboard: false,
                automation: false,
                distributed_orchestration: false,
            },
            Self::Standard => ModeCapabilities {
                process_engine: true,
                local_sqlite: true,
                container_engine: true,
                build_engine: true,
                dashboard: false,
                automation: false,
                distributed_orchestration: false,
            },
            Self::Full => ModeCapabilities {
                process_engine: true,
                local_sqlite: true,
                container_engine: true,
                build_engine: true,
                dashboard: true,
                automation: true,
                distributed_orchestration: false,
            },
            Self::Enterprise => ModeCapabilities {
                process_engine: true,
                local_sqlite: true,
                container_engine: true,
                build_engine: true,
                dashboard: true,
                automation: true,
                distributed_orchestration: true,
            },
        }
    }

    /// Returns the lowercase canonical name of the operating mode.
    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Nano => "nano",
            Self::Lite => "lite",
            Self::Standard => "standard",
            Self::Full => "full",
            Self::Enterprise => "enterprise",
        }
    }
}

impl fmt::Display for OperatingMode {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.as_str())
    }
}

impl FromStr for OperatingMode {
    type Err = VorqexError;

    fn from_str(s: &str) -> Result<Self, Self::Err> {
        match s.trim().to_ascii_lowercase().as_str() {
            "nano" => Ok(Self::Nano),
            "lite" => Ok(Self::Lite),
            "standard" => Ok(Self::Standard),
            "full" => Ok(Self::Full),
            "enterprise" => Ok(Self::Enterprise),
            other => Err(VorqexError::InvalidOperatingMode(other.to_owned())),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn selects_mode_for_hardware_classes() {
        assert_eq!(OperatingMode::recommended_for_ram_mb(512), OperatingMode::Nano);
        assert_eq!(OperatingMode::recommended_for_ram_mb(1024), OperatingMode::Nano);
        assert_eq!(OperatingMode::recommended_for_ram_mb(2048), OperatingMode::Lite);
        assert_eq!(OperatingMode::recommended_for_ram_mb(4096), OperatingMode::Standard);
        assert_eq!(OperatingMode::recommended_for_ram_mb(8192), OperatingMode::Full);
        assert_eq!(OperatingMode::recommended_for_ram_mb(16384), OperatingMode::Full);
        assert_eq!(OperatingMode::recommended_for_ram_mb(32768), OperatingMode::Enterprise);
    }

    #[test]
    fn parses_and_displays_modes() {
        for mode in [
            OperatingMode::Nano,
            OperatingMode::Lite,
            OperatingMode::Standard,
            OperatingMode::Full,
            OperatingMode::Enterprise,
        ] {
            let parsed: OperatingMode = mode.to_string().parse().expect("valid mode");
            assert_eq!(parsed, mode);
        }
        assert!("unknown".parse::<OperatingMode>().is_err());
    }

    #[test]
    fn nano_mode_uses_single_worker_and_no_mandatory_db() {
        assert_eq!(OperatingMode::Nano.default_tokio_workers(16), 1);
        assert!(!OperatingMode::Nano.capabilities().local_sqlite);
        assert_eq!(OperatingMode::Nano.target_idle_ram_mb(), Some(30));
    }
}
