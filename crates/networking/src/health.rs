//! Phase 20: Application Health Engine — Real TCP, HTTP/1.1, and Command Probes with Thresholds.

use std::net::SocketAddr;
use std::process::Stdio;
use std::time::{Duration, Instant};

use serde::{Deserialize, Serialize};
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::net::TcpStream;
use tokio::process::Command;

/// Health probe type executed against a target service instance.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum HealthProbe {
    /// Verifies a TCP connection can be established to `addr`.
    Tcp {
        /// Target TCP socket address.
        addr: SocketAddr,
    },
    /// Sends an HTTP/1.1 `GET <path>` request and checks for `expected_status` (default `200`).
    Http {
        /// Target HTTP socket address.
        addr: SocketAddr,
        /// Request path (e.g., `"/healthz"`).
        path: String,
        /// Expected HTTP status code (e.g., `200`).
        expected_status: u16,
    },
    /// Runs an executable probe command and checks for exit code `0`.
    Command {
        /// Executable path/name.
        program: String,
        /// Arguments.
        args: Vec<String>,
    },
}

/// Threshold and timeout settings for health tracking.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct HealthPolicy {
    /// Maximum timeout per probe attempt.
    pub timeout_ms: u64,
    /// Consecutive successes required to mark a target `Healthy`.
    pub healthy_threshold: u32,
    /// Consecutive failures required to mark a target `Unhealthy`.
    pub unhealthy_threshold: u32,
}

impl Default for HealthPolicy {
    fn default() -> Self {
        Self {
            timeout_ms: 2_000,
            healthy_threshold: 2,
            unhealthy_threshold: 3,
        }
    }
}

/// Result of a single health probe execution.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ProbeOutcome {
    /// Whether this probe succeeded.
    pub passed: bool,
    /// Probe round-trip latency in milliseconds.
    pub latency_ms: u64,
    /// Diagnostic detail or error message.
    pub detail: String,
}

/// Aggregated health state of a monitored target.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum HealthState {
    /// Not enough samples collected yet.
    Unknown,
    /// Target met `healthy_threshold` consecutive passes.
    Healthy,
    /// Target met `unhealthy_threshold` consecutive failures.
    Unhealthy,
}

/// Stateful threshold tracker evaluating consecutive probe outcomes.
#[derive(Debug, Clone)]
pub struct HealthTracker {
    policy: HealthPolicy,
    state: HealthState,
    consecutive_pass: u32,
    consecutive_fail: u32,
}

impl HealthTracker {
    /// Creates a new [`HealthTracker`] starting in [`HealthState::Unknown`].
    #[must_use]
    pub const fn new(policy: HealthPolicy) -> Self {
        Self {
            policy,
            state: HealthState::Unknown,
            consecutive_pass: 0,
            consecutive_fail: 0,
        }
    }

    /// Records a [`ProbeOutcome`] and returns the updated [`HealthState`].
    pub fn record(&mut self, outcome: &ProbeOutcome) -> HealthState {
        if outcome.passed {
            self.consecutive_fail = 0;
            self.consecutive_pass = self.consecutive_pass.saturating_add(1);
            if self.consecutive_pass >= self.policy.healthy_threshold.max(1) {
                self.state = HealthState::Healthy;
            }
        } else {
            self.consecutive_pass = 0;
            self.consecutive_fail = self.consecutive_fail.saturating_add(1);
            if self.consecutive_fail >= self.policy.unhealthy_threshold.max(1) {
                self.state = HealthState::Unhealthy;
            }
        }
        self.state
    }

    /// Returns the current [`HealthState`].
    #[must_use]
    pub const fn state(&self) -> HealthState {
        self.state
    }
}

/// Executes a real asynchronous [`HealthProbe`] with timeout protection.
pub async fn run_probe(probe: &HealthProbe, timeout: Duration) -> ProbeOutcome {
    let started = Instant::now();
    let res = match probe {
        HealthProbe::Tcp { addr } => probe_tcp(*addr, timeout).await,
        HealthProbe::Http {
            addr,
            path,
            expected_status,
        } => probe_http(*addr, path, *expected_status, timeout).await,
        HealthProbe::Command { program, args } => probe_command(program, args, timeout).await,
    };

    let latency_ms = u64::try_from(started.elapsed().as_millis()).unwrap_or(u64::MAX);
    match res {
        Ok(detail) => ProbeOutcome {
            passed: true,
            latency_ms,
            detail,
        },
        Err(detail) => ProbeOutcome {
            passed: false,
            latency_ms,
            detail,
        },
    }
}

async fn probe_tcp(addr: SocketAddr, timeout: Duration) -> Result<String, String> {
    tokio::time::timeout(timeout, TcpStream::connect(addr))
        .await
        .map_err(|_| format!("tcp probe timed out after {}ms", timeout.as_millis()))?
        .map_err(|e| format!("tcp connect failed: {e}"))?;
    Ok(format!("tcp connected to {addr}"))
}

async fn probe_http(
    addr: SocketAddr,
    path: &str,
    expected_status: u16,
    timeout: Duration,
) -> Result<String, String> {
    let req_path = if path.starts_with('/') {
        path.to_owned()
    } else {
        format!("/{path}")
    };

    let work = async {
        let mut stream = TcpStream::connect(addr)
            .await
            .map_err(|e| format!("http connect failed: {e}"))?;
        let req = format!(
            "GET {req_path} HTTP/1.1\r\nHost: {addr}\r\nConnection: close\r\nUser-Agent: vorqex-health\r\n\r\n"
        );
        stream
            .write_all(req.as_bytes())
            .await
            .map_err(|e| format!("http write failed: {e}"))?;

        let mut buf = [0_u8; 512];
        let n = stream
            .read(&mut buf)
            .await
            .map_err(|e| format!("http read failed: {e}"))?;
        let header = String::from_utf8_lossy(&buf[..n]);
        let status_line = header.lines().next().unwrap_or("");
        let code = status_line
            .split_whitespace()
            .nth(1)
            .and_then(|s| s.parse::<u16>().ok())
            .ok_or_else(|| format!("malformed HTTP status line: '{status_line}'"))?;

        if code == expected_status {
            Ok(format!("HTTP {code} OK"))
        } else {
            Err(format!("expected HTTP {expected_status}, got {code}"))
        }
    };

    tokio::time::timeout(timeout, work)
        .await
        .map_err(|_| format!("http probe timed out after {}ms", timeout.as_millis()))?
}

async fn probe_command(
    program: &str,
    args: &[String],
    timeout: Duration,
) -> Result<String, String> {
    let mut cmd = Command::new(program);
    cmd.args(args)
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .kill_on_drop(true);

    let status = tokio::time::timeout(timeout, cmd.status())
        .await
        .map_err(|_| format!("command probe timed out after {}ms", timeout.as_millis()))?
        .map_err(|e| format!("command probe failed to spawn: {e}"))?;

    if status.success() {
        Ok("command exited 0".to_owned())
    } else {
        Err(format!("command exited with {:?}", status.code()))
    }
}
