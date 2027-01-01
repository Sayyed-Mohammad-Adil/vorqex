//! **VORQEX Resource Optimization Engine** (`vorqex-resource-manager`).
//!
//! Implements Master Spec Section 5 ultra-lightweight resource engines:
//! - [`MemoryManager`] (soft/hard per-mode memory budgets)
//! - [`ResourcePressureManager`] (Linux PSI + cross-OS memory pressure shedding)
//! - [`IntelligentCacheManager`] (byte-bounded LRU + TTL cache that shrinks under pressure)
//! - [`PowerManager`] (AC vs battery adaptive polling and worker ceilings)
//! - [`LightweightMonitor`] (zero-daemon bounded ring-buffer telemetry)

pub mod cache;
pub mod memory;
pub mod monitor;
pub mod power;
pub mod pressure;

use serde::{Deserialize, Serialize};
use vorqex_core::{OperatingMode, SystemProfile};

pub use cache::IntelligentCacheManager;
pub use memory::{MemoryBudget, MemoryError, MemoryManager};
pub use monitor::{LightweightMonitor, TelemetrySnapshot};
pub use power::{PowerManager, PowerProfile, PowerRecommendation, PowerSource};
pub use pressure::{
    PressureSample, ResourcePressureLevel, ResourcePressureManager, SheddingAction,
    parse_psi_some_avg10,
};

/// Comprehensive host optimization report produced by [`ResourceOptimizationEngine`].
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct OptimizationReport {
    /// Recommended operating mode for host hardware.
    pub operating_mode: OperatingMode,
    /// Active soft/hard memory budget for the core agent.
    pub memory_budget: MemoryBudget,
    /// Live telemetry snapshot (RSS, open FDs, load average, pressure).
    pub telemetry: TelemetrySnapshot,
    /// Power management recommendation.
    pub power: PowerRecommendation,
    /// Recommended Tokio worker threads for minimal idle overhead.
    pub recommended_tokio_workers: usize,
    /// Actionable optimization notes.
    pub advisories: Vec<String>,
}

/// Unified facade coordinating all Section 5 resource optimization engines.
pub struct ResourceOptimizationEngine {
    monitor: LightweightMonitor,
    /// Active memory budget tracker.
    pub memory: MemoryManager,
    /// Active pressure-aware cache.
    pub cache: IntelligentCacheManager,
}

impl ResourceOptimizationEngine {
    /// Initializes an optimization engine tuned for `mode`.
    #[must_use]
    pub fn for_mode(mode: OperatingMode) -> Self {
        let cache_bytes = match mode {
            OperatingMode::Nano => 256 * 1024,
            OperatingMode::Lite => 1024 * 1024,
            OperatingMode::Standard => 4 * 1024 * 1024,
            OperatingMode::Full => 16 * 1024 * 1024,
            OperatingMode::Enterprise => 64 * 1024 * 1024,
        };
        Self {
            monitor: LightweightMonitor::new(64),
            memory: MemoryManager::for_mode(mode),
            cache: IntelligentCacheManager::new(cache_bytes),
        }
    }

    /// Runs a live optimization pass: samples telemetry, shrinks cache on pressure, and reports advisories.
    pub fn run_pass(&mut self) -> OptimizationReport {
        let profile = SystemProfile::detect();
        let telemetry = self.monitor.sample();
        self.cache.shrink_for_pressure(telemetry.pressure.level);
        let power = PowerManager::recommend(profile.cpu_cores);

        let recommended_tokio_workers = match profile.recommended_mode {
            OperatingMode::Nano => 1,
            OperatingMode::Lite => 2.min(power.max_background_workers.max(1)),
            _ => power.max_background_workers.max(1),
        };

        let mut advisories = Vec::new();
        if telemetry.pressure.level >= ResourcePressureLevel::High {
            advisories.push(format!(
                "Host memory pressure is {:?} ({:.1}% used): trigger cache trim and idle AI model unload.",
                telemetry.pressure.level, telemetry.pressure.memory_used_pct
            ));
        }
        if power.source == PowerSource::Battery {
            advisories.push(
                "Battery power detected: switched to PowerSaver profile (15s monitor interval, 1 background worker)."
                    .to_owned(),
            );
        }
        if advisories.is_empty() {
            advisories.push(
                "Host operating within lightweight resource targets; idle CPU/RAM overhead minimal."
                    .to_owned(),
            );
        }

        OptimizationReport {
            operating_mode: profile.recommended_mode,
            memory_budget: self.memory.budget(),
            telemetry,
            power,
            recommended_tokio_workers,
            advisories,
        }
    }
}

#[cfg(test)]
mod tests {
    use std::time::Duration;

    use super::*;

    #[test]
    fn memory_manager_enforces_nano_hard_ceiling() {
        let mut mm = MemoryManager::for_mode(OperatingMode::Nano);
        assert_eq!(mm.budget().hard_limit_kb, 30 * 1024);
        mm.reserve("core", 10 * 1024).expect("within budget");
        mm.reserve("process-engine", 12 * 1024).expect("over soft, under hard");
        assert!(mm.over_soft_limit());
        assert!(mm.reserve("oversized", 10 * 1024).is_err());
        mm.release("process-engine");
        assert!(!mm.over_soft_limit());
    }

    #[test]
    fn pressure_manager_parses_psi_and_sheds_cache_memory() {
        let psi = "some avg10=24.50 avg60=12.00 avg300=5.00 total=12345\nfull avg10=1.00\n";
        assert_eq!(parse_psi_some_avg10(psi), Some(24.5));

        let mgr = ResourcePressureManager::default();
        let high = mgr.evaluate(88.0, Some(24.5), None);
        assert_eq!(high.level, ResourcePressureLevel::High);
        assert!(high.actions.contains(&SheddingAction::UnloadIdleModels));

        let mut cache = IntelligentCacheManager::new(2048);
        assert!(cache.put("a", vec![1u8; 600], Duration::from_secs(60)));
        assert!(cache.put("b", vec![2u8; 600], Duration::from_secs(60)));
        assert!(cache.put("c", vec![3u8; 600], Duration::from_secs(60)));
        assert!(cache.current_bytes() > 1500);

        cache.shrink_for_pressure(ResourcePressureLevel::High);
        assert!(cache.current_bytes() <= (2048 * 2) / 5);

        cache.shrink_for_pressure(ResourcePressureLevel::Critical);
        assert_eq!(cache.current_bytes(), 0);
        assert_eq!(cache.len(), 0);
    }

    #[test]
    fn power_manager_and_optimization_engine_report_cleanly() {
        let bat = PowerManager::recommend_for_source(PowerSource::Battery, 8);
        assert_eq!(bat.profile, PowerProfile::PowerSaver);
        assert_eq!(bat.max_background_workers, 1);

        let mut engine = ResourceOptimizationEngine::for_mode(OperatingMode::Nano);
        let report = engine.run_pass();
        assert!(report.recommended_tokio_workers >= 1);
        assert_ne!(report.advisories.len(), 0);
    }
}
