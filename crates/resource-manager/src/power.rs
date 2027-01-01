//! **Power Management** (Master Spec Section 5.10).
//!
//! Detects AC mains vs battery power on laptops/edge devices and adjusts polling
//! intervals and Tokio worker ceilings so idle CPU consumption stays near zero.

use serde::{Deserialize, Serialize};

/// Host power supply state.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum PowerSource {
    /// Connected to mains / AC power.
    Ac,
    /// Running on battery power.
    Battery,
    /// Power source could not be determined (VM, container, or desktop without ACPI sensor).
    Unknown,
}

/// Adaptive power profile.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum PowerProfile {
    /// Full throughput, short monitoring intervals.
    Performance,
    /// Balanced responsiveness and low idle wakeups.
    Balanced,
    /// Aggressive idle backoff and capped worker threads for battery/edge nodes.
    PowerSaver,
}

/// Power policy recommendations computed by [`PowerManager`].
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct PowerRecommendation {
    /// Detected power source.
    pub source: PowerSource,
    /// Selected power profile.
    pub profile: PowerProfile,
    /// Recommended monitoring poll interval in milliseconds.
    pub monitor_interval_ms: u64,
    /// Recommended maximum background worker threads.
    pub max_background_workers: usize,
}

/// Cross-platform power management engine.
pub struct PowerManager;

impl PowerManager {
    /// Probes the host power supply and returns a [`PowerRecommendation`].
    #[must_use]
    pub fn recommend(cpu_cores: usize) -> PowerRecommendation {
        let source = detect_power_source();
        Self::recommend_for_source(source, cpu_cores)
    }

    /// Computes a [`PowerRecommendation`] for an explicit [`PowerSource`].
    #[must_use]
    pub fn recommend_for_source(source: PowerSource, cpu_cores: usize) -> PowerRecommendation {
        let cores = cpu_cores.max(1);
        match source {
            PowerSource::Battery => PowerRecommendation {
                source,
                profile: PowerProfile::PowerSaver,
                monitor_interval_ms: 15_000,
                max_background_workers: 1,
            },
            PowerSource::Ac => PowerRecommendation {
                source,
                profile: PowerProfile::Balanced,
                monitor_interval_ms: 5_000,
                max_background_workers: cores.min(4),
            },
            PowerSource::Unknown => PowerRecommendation {
                source,
                profile: PowerProfile::Balanced,
                monitor_interval_ms: 10_000,
                max_background_workers: cores.min(2),
            },
        }
    }
}

fn detect_power_source() -> PowerSource {
    let Ok(entries) = std::fs::read_dir("/sys/class/power_supply") else {
        return PowerSource::Unknown;
    };
    let mut saw_battery = false;
    for entry in entries.flatten() {
        let path = entry.path();
        let kind = std::fs::read_to_string(path.join("type"))
            .unwrap_or_default()
            .trim()
            .to_ascii_lowercase();
        if kind == "mains" {
            let online = std::fs::read_to_string(path.join("online"))
                .unwrap_or_default()
                .trim()
                .to_owned();
            if online == "1" {
                return PowerSource::Ac;
            }
        } else if kind == "battery" {
            saw_battery = true;
            let status = std::fs::read_to_string(path.join("status"))
                .unwrap_or_default()
                .trim()
                .to_ascii_lowercase();
            if status == "discharging" {
                return PowerSource::Battery;
            }
        }
    }
    if saw_battery {
        PowerSource::Ac
    } else {
        PowerSource::Unknown
    }
}
