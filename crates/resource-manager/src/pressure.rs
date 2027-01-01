//! **Resource Pressure Manager** (Master Spec Section 5.9).
//!
//! Probes live host memory utilization and Linux PSI (`/proc/pressure/memory`, `/proc/pressure/cpu`)
//! with cross-platform fallback, classifying pressure into four levels and emitting
//! deterministic load-shedding actions.

use serde::{Deserialize, Serialize};
use vorqex_core::SystemProfile;

/// Host resource pressure classification.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ResourcePressureLevel {
    /// Ample free RAM and low contention (`< 70%` used).
    Normal,
    /// Moderate utilization (`70%..85%` used) — trim idle caches.
    Elevated,
    /// High pressure (`85%..93%` used) — unload idle AI models & throttle background tasks.
    High,
    /// Critical pressure (`>= 93%` used) — pause non-critical workers & aggressive eviction.
    Critical,
}

/// Ordered mitigation action emitted by [`ResourcePressureManager`].
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum SheddingAction {
    /// Shrink bounded caches to reclaim memory immediately.
    TrimCaches,
    /// Unload idle AI models from RAM/VRAM.
    UnloadIdleModels,
    /// Reduce background task concurrency.
    ThrottleBackgroundTasks,
    /// Pause non-critical workers to protect OS stability.
    PauseNonCriticalWorkers,
}

/// Point-in-time host pressure sample.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct PressureSample {
    /// Memory utilization percentage (`0.0..=100.0`).
    pub memory_used_pct: f64,
    /// Linux PSI memory `some avg10` percentage if supported by kernel.
    pub psi_memory_avg10: Option<f64>,
    /// Linux PSI CPU `some avg10` percentage if supported by kernel.
    pub psi_cpu_avg10: Option<f64>,
    /// Classified pressure level.
    pub level: ResourcePressureLevel,
    /// Recommended shedding actions for this level.
    pub actions: Vec<SheddingAction>,
}

/// Evaluates host resource pressure and recommends graceful degradation steps.
#[derive(Debug, Clone)]
pub struct ResourcePressureManager {
    elevated: f64,
    high: f64,
    critical: f64,
}

impl Default for ResourcePressureManager {
    fn default() -> Self {
        Self {
            elevated: 70.0,
            high: 85.0,
            critical: 93.0,
        }
    }
}

impl ResourcePressureManager {
    /// Probes the current host and evaluates pressure.
    #[must_use]
    pub fn probe(&self) -> PressureSample {
        let profile = SystemProfile::detect();
        let memory_used_pct = match (profile.total_ram_mb, profile.available_ram_mb) {
            (Some(total), Some(avail)) if total > 0 => {
                let used = total.saturating_sub(avail);
                #[allow(clippy::cast_precision_loss)]
                let pct = (used as f64 / total as f64) * 100.0;
                pct.clamp(0.0, 100.0)
            }
            _ => 0.0,
        };
        let psi_memory_avg10 = read_psi_some_avg10("/proc/pressure/memory");
        let psi_cpu_avg10 = read_psi_some_avg10("/proc/pressure/cpu");
        self.evaluate(memory_used_pct, psi_memory_avg10, psi_cpu_avg10)
    }

    /// Classifies an explicit memory/PSI reading into a [`PressureSample`].
    #[must_use]
    pub fn evaluate(
        &self,
        memory_used_pct: f64,
        psi_memory_avg10: Option<f64>,
        psi_cpu_avg10: Option<f64>,
    ) -> PressureSample {
        let psi_mem = psi_memory_avg10.unwrap_or(0.0);
        let level = if memory_used_pct >= self.critical || psi_mem >= 50.0 {
            ResourcePressureLevel::Critical
        } else if memory_used_pct >= self.high || psi_mem >= 20.0 {
            ResourcePressureLevel::High
        } else if memory_used_pct >= self.elevated || psi_mem >= 5.0 {
            ResourcePressureLevel::Elevated
        } else {
            ResourcePressureLevel::Normal
        };

        let actions = match level {
            ResourcePressureLevel::Normal => Vec::new(),
            ResourcePressureLevel::Elevated => vec![SheddingAction::TrimCaches],
            ResourcePressureLevel::High => vec![
                SheddingAction::TrimCaches,
                SheddingAction::UnloadIdleModels,
                SheddingAction::ThrottleBackgroundTasks,
            ],
            ResourcePressureLevel::Critical => vec![
                SheddingAction::TrimCaches,
                SheddingAction::UnloadIdleModels,
                SheddingAction::ThrottleBackgroundTasks,
                SheddingAction::PauseNonCriticalWorkers,
            ],
        };

        PressureSample {
            memory_used_pct,
            psi_memory_avg10,
            psi_cpu_avg10,
            level,
            actions,
        }
    }
}

/// Parses Linux PSI `some avg10=X.XX` line when `/proc/pressure/*` is available.
fn read_psi_some_avg10(path: &str) -> Option<f64> {
    let content = std::fs::read_to_string(path).ok()?;
    parse_psi_some_avg10(&content)
}

/// Pure parser for Linux PSI format (`some avg10=1.23 avg60=...`).
#[must_use]
pub fn parse_psi_some_avg10(content: &str) -> Option<f64> {
    let line = content.lines().find(|l| l.starts_with("some "))?;
    for tok in line.split_whitespace() {
        if let Some(val) = tok.strip_prefix("avg10=") {
            return val.parse::<f64>().ok();
        }
    }
    None
}
