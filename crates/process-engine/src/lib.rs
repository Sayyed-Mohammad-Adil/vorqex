//! **VORQEX Process Engine** (`vorqex-process-engine`).
//!
//! Independent, cross-platform process manager and crash-recovery supervisor with
//! bounded log ring buffers, environment isolation by default, live RSS telemetry,
//! and [`CoreEngine`](vorqex_core::CoreEngine) lifecycle integration.

pub mod error;
pub mod logs;
pub mod spec;
pub mod state;
pub mod supervisor;

use std::collections::BTreeMap;

use tokio::sync::{RwLock, oneshot};
use tracing::info;
use vorqex_core::engine::{BoxFuture, LifecycleComponent};
use vorqex_core::{EventBus, OperatingMode, OsCapabilityMatrix};

pub use error::{ProcessError, Result};
pub use logs::{LogLine, LogRingBuffer, LogStream};
pub use spec::{DEFAULT_MAX_LOG_LINES, MAX_ALLOWED_LOG_LINES, ProcessSpec, RestartPolicy};
pub use state::{ProcessInfo, ProcessState};
use supervisor::{ManagedProcess, SupervisorCommand, spawn_supervised};

/// Managed process execution and supervision engine.
pub struct ProcessEngine {
    max_processes: usize,
    os_capabilities: OsCapabilityMatrix,
    events: EventBus,
    processes: RwLock<BTreeMap<String, ManagedProcess>>,
}

impl ProcessEngine {
    /// Creates a new [`ProcessEngine`] sized appropriately for `mode`.
    #[must_use]
    pub fn for_mode(
        mode: OperatingMode,
        os_capabilities: OsCapabilityMatrix,
        events: EventBus,
    ) -> Self {
        Self::new(default_max_processes(mode), os_capabilities, events)
    }

    /// Creates a new [`ProcessEngine`] with an explicit process cap.
    #[must_use]
    pub fn new(
        max_processes: usize,
        os_capabilities: OsCapabilityMatrix,
        events: EventBus,
    ) -> Self {
        Self {
            max_processes: max_processes.max(1),
            os_capabilities,
            events,
            processes: RwLock::new(BTreeMap::new()),
        }
    }

    /// Returns the configured maximum supervised process limit.
    #[must_use]
    pub const fn max_processes(&self) -> usize {
        self.max_processes
    }

    /// Validates, isolates, spawns, and supervises a new process.
    pub async fn start_process(&self, spec: ProcessSpec) -> Result<ProcessInfo> {
        spec.validate()?;
        spec.isolation
            .validate_for_host(&self.os_capabilities)
            .map_err(|e| ProcessError::SecurityViolation {
                id: spec.id.clone(),
                reason: e.to_string(),
            })?;

        let mut map = self.processes.write().await;
        if map.contains_key(&spec.id) {
            return Err(ProcessError::AlreadyExists(spec.id));
        }
        if map.len() >= self.max_processes {
            return Err(ProcessError::CapacityExceeded(self.max_processes));
        }

        let id = spec.id.clone();
        let managed = spawn_supervised(spec, self.events.clone())?;
        let info = managed.snapshot();
        map.insert(id, managed);
        Ok(info)
    }

    /// Gracefully stops a supervised process by ID.
    pub async fn stop_process(&self, id: &str) -> Result<ProcessInfo> {
        let cmd_tx = {
            let map = self.processes.read().await;
            let proc = map
                .get(id)
                .ok_or_else(|| ProcessError::NotFound(id.to_owned()))?;
            proc.cmd_tx.clone()
        };

        let (ack_tx, ack_rx) = oneshot::channel();
        if cmd_tx.send(SupervisorCommand::Stop(ack_tx)).await.is_ok() {
            let _ = ack_rx.await;
        }

        self.status(id).await
    }

    /// Restarts a supervised process by ID.
    pub async fn restart_process(&self, id: &str) -> Result<ProcessInfo> {
        let cmd_tx = {
            let map = self.processes.read().await;
            let proc = map
                .get(id)
                .ok_or_else(|| ProcessError::NotFound(id.to_owned()))?;
            proc.cmd_tx.clone()
        };

        let (ack_tx, ack_rx) = oneshot::channel();
        cmd_tx
            .send(SupervisorCommand::Restart(ack_tx))
            .await
            .map_err(|_| ProcessError::StopFailed {
                id: id.to_owned(),
                reason: "supervisor task is no longer running".to_owned(),
            })?;
        ack_rx.await.map_err(|_| ProcessError::StopFailed {
            id: id.to_owned(),
            reason: "supervisor dropped restart response".to_owned(),
        })??;

        self.status(id).await
    }

    /// Stops (if running) and removes a process from the engine registry.
    pub async fn remove_process(&self, id: &str) -> Result<()> {
        let _ = self.stop_process(id).await?;
        self.processes.write().await.remove(id);
        Ok(())
    }

    /// Returns the live status snapshot of a process.
    pub async fn status(&self, id: &str) -> Result<ProcessInfo> {
        let map = self.processes.read().await;
        map.get(id)
            .map(ManagedProcess::snapshot)
            .ok_or_else(|| ProcessError::NotFound(id.to_owned()))
    }

    /// Lists live status snapshots for all registered processes.
    pub async fn list(&self) -> Vec<ProcessInfo> {
        self.processes
            .read()
            .await
            .values()
            .map(ManagedProcess::snapshot)
            .collect()
    }

    /// Returns the last `tail` captured log lines for a process.
    pub async fn logs(&self, id: &str, tail: usize) -> Result<Vec<LogLine>> {
        let map = self.processes.read().await;
        let proc = map
            .get(id)
            .ok_or_else(|| ProcessError::NotFound(id.to_owned()))?;
        Ok(proc.logs.tail(tail))
    }

    /// Stops all currently supervised processes cleanly.
    pub async fn stop_all(&self) {
        let senders: Vec<tokio::sync::mpsc::Sender<SupervisorCommand>> = self
            .processes
            .read()
            .await
            .values()
            .map(|p| p.cmd_tx.clone())
            .collect();

        for tx in senders {
            let (ack_tx, ack_rx) = oneshot::channel();
            if tx.send(SupervisorCommand::Stop(ack_tx)).await.is_ok() {
                let _ = ack_rx.await;
            }
        }
    }
}

impl LifecycleComponent for ProcessEngine {
    fn name(&self) -> &'static str {
        "process-engine"
    }

    fn start(&self) -> BoxFuture<'_, vorqex_core::Result<()>> {
        Box::pin(async move {
            info!(max_processes = self.max_processes, "process engine started");
            Ok(())
        })
    }

    fn stop(&self) -> BoxFuture<'_, vorqex_core::Result<()>> {
        Box::pin(async move {
            self.stop_all().await;
            info!("process engine stopped all supervised processes");
            Ok(())
        })
    }
}

const fn default_max_processes(mode: OperatingMode) -> usize {
    match mode {
        OperatingMode::Nano => 16,
        OperatingMode::Lite => 64,
        OperatingMode::Standard => 256,
        OperatingMode::Full => 1_024,
        OperatingMode::Enterprise => 8_192,
    }
}
