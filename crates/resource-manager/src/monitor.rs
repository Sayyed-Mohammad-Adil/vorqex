//! **Lightweight Monitoring Engine** (Master Spec Section 5.6).
//!
//! Zero-daemon, on-demand telemetry sampler backed by a strictly bounded ring buffer
//! (`VecDeque`) so monitoring itself never allocates unbounded memory.

use std::collections::VecDeque;
use std::time::{SystemTime, UNIX_EPOCH};

use serde::{Deserialize, Serialize};
use vorqex_core::SystemProfile;

use crate::pressure::{PressureSample, ResourcePressureManager};

/// Single lightweight telemetry snapshot.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct TelemetrySnapshot {
    /// Capture timestamp (Unix ms).
    pub timestamp_ms: u64,
    /// Current process resident set size in KiB.
    pub process_rss_kb: Option<u64>,
    /// Open file descriptor count on Linux (`/proc/self/fd`).
    pub open_fds: Option<usize>,
    /// 1-minute system load average on Unix (`/proc/loadavg`).
    pub load_avg_1m: Option<f64>,
    /// Current host pressure evaluation.
    pub pressure: PressureSample,
}

/// Bounded ring-buffer telemetry monitor.
#[derive(Debug)]
pub struct LightweightMonitor {
    capacity: usize,
    history: VecDeque<TelemetrySnapshot>,
    pressure_mgr: ResourcePressureManager,
}

impl LightweightMonitor {
    /// Creates a new [`LightweightMonitor`] retaining at most `capacity` samples.
    #[must_use]
    pub fn new(capacity: usize) -> Self {
        let cap = capacity.max(1);
        Self {
            capacity: cap,
            history: VecDeque::with_capacity(cap),
            pressure_mgr: ResourcePressureManager::default(),
        }
    }

    /// Captures a fresh on-demand sample and appends it to the bounded ring buffer.
    pub fn sample(&mut self) -> TelemetrySnapshot {
        let profile = SystemProfile::detect();
        let pressure = self.pressure_mgr.probe();
        let timestamp_ms = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map_or(0, |d| u64::try_from(d.as_millis()).unwrap_or(u64::MAX));

        let snap = TelemetrySnapshot {
            timestamp_ms,
            process_rss_kb: profile.process_rss_kb,
            open_fds: count_open_fds(),
            load_avg_1m: read_load_avg_1m(),
            pressure,
        };

        if self.history.len() >= self.capacity {
            self.history.pop_front();
        }
        self.history.push_back(snap.clone());
        snap
    }

    /// Returns all retained snapshots (oldest to newest).
    #[must_use]
    pub fn history(&self) -> &VecDeque<TelemetrySnapshot> {
        &self.history
    }
}

fn count_open_fds() -> Option<usize> {
    std::fs::read_dir("/proc/self/fd").ok().map(Iterator::count)
}

fn read_load_avg_1m() -> Option<f64> {
    let raw = std::fs::read_to_string("/proc/loadavg").ok()?;
    raw.split_whitespace().next()?.parse::<f64>().ok()
}
