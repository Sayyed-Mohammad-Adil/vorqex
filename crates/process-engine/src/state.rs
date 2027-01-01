//! Live process runtime state and telemetry snapshots.

use std::fs;
use std::time::{SystemTime, UNIX_EPOCH};

use serde::{Deserialize, Serialize};
use vorqex_core::diagnostics::parse_proc_status_rss_kb;

/// Current lifecycle state of a supervised process.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "status", rename_all = "snake_case")]
pub enum ProcessState {
    /// Process launch is in progress.
    Starting,
    /// Process is actively running with an OS PID.
    Running {
        /// Operating system process ID.
        pid: u32,
        /// Start timestamp in Unix milliseconds.
        started_at_ms: u64,
    },
    /// Process crashed and is waiting for its exponential backoff retry.
    Restarting {
        /// Current restart attempt count.
        attempt: u32,
        /// Backoff delay in milliseconds.
        backoff_ms: u64,
    },
    /// Graceful stop has been requested.
    Stopping,
    /// Process exited cleanly or was stopped on request.
    Stopped {
        /// Last known exit code if available.
        exit_code: Option<i32>,
    },
    /// Process exhausted restarts or failed to spawn.
    Failed {
        /// Last known exit code if available.
        exit_code: Option<i32>,
        /// Failure details.
        reason: String,
    },
}

/// Live snapshot of a supervised process retrieved directly from the execution engine.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ProcessInfo {
    /// Unique process ID.
    pub id: String,
    /// Application/process name.
    pub name: String,
    /// Current runtime state.
    pub state: ProcessState,
    /// Total number of restarts performed by the supervisor.
    pub restart_count: u32,
    /// Live resident set size (`VmRSS`) in KiB if probeable on the active OS.
    pub rss_kb: Option<u64>,
    /// Current uptime in milliseconds if running.
    pub uptime_ms: Option<u64>,
}

/// Probes `VmRSS` in KiB for a live PID on Linux without requiring `unsafe` code.
#[must_use]
pub fn probe_pid_rss_kb(pid: u32) -> Option<u64> {
    let path = format!("/proc/{pid}/status");
    let content = fs::read_to_string(path).ok()?;
    parse_proc_status_rss_kb(&content)
}

/// Returns current Unix timestamp in milliseconds.
#[must_use]
pub fn now_ms() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |d| u64::try_from(d.as_millis()).unwrap_or(u64::MAX))
}
