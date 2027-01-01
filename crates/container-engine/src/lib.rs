//! **VORQEX Container Engine** (`vorqex-container-engine`).
//!
//! Independent, rootless-by-default, OCI Runtime Spec v1.2 compatible cross-platform
//! container engine backed by [`ProcessEngine`] supervision and [`OsCapabilityMatrix`]
//! capability enforcement.

pub mod error;
pub mod oci;
pub mod spec;

use std::collections::BTreeMap;
use std::fs;
use std::path::PathBuf;
use std::sync::Arc;

use tokio::sync::RwLock;
use tracing::info;
use vorqex_core::engine::{BoxFuture, LifecycleComponent};
use vorqex_core::{EventBus, OperatingMode, OsCapability, OsCapabilityMatrix, OsFamily, PlatformEvent};
use vorqex_process_engine::{LogLine, ProcessEngine, ProcessSpec, ProcessState};

pub use error::{ContainerError, Result};
pub use oci::{
    OCI_RUNTIME_SPEC_VERSION, OciCapabilities, OciCpuResources, OciIdMapping, OciLinuxSpec,
    OciMemoryResources, OciMount, OciNamespace, OciProcess, OciResources, OciRoot, OciSeccomp,
    OciSpec, OciUser, build_oci_spec, write_oci_bundle,
};
pub use spec::{BindMount, ContainerBackend, ContainerInfo, ContainerSpec, ContainerState};

struct ManagedContainer {
    spec: ContainerSpec,
    oci: OciSpec,
    backend: ContainerBackend,
    bundle_dir: PathBuf,
    process_id: String,
    started_once: bool,
}

/// Independent OCI-compatible container engine.
pub struct ContainerEngine {
    state_dir: PathBuf,
    max_containers: usize,
    host_uid: u32,
    os_capabilities: OsCapabilityMatrix,
    processes: Arc<ProcessEngine>,
    events: EventBus,
    containers: RwLock<BTreeMap<String, ManagedContainer>>,
}

impl ContainerEngine {
    /// Creates a new [`ContainerEngine`] sized for `mode`.
    #[must_use]
    pub fn for_mode(
        mode: OperatingMode,
        state_dir: impl Into<PathBuf>,
        host_uid: u32,
        os_capabilities: OsCapabilityMatrix,
        processes: Arc<ProcessEngine>,
        events: EventBus,
    ) -> Self {
        Self {
            state_dir: state_dir.into(),
            max_containers: default_max_containers(mode),
            host_uid,
            os_capabilities,
            processes,
            events,
            containers: RwLock::new(BTreeMap::new()),
        }
    }

    /// Selects the appropriate [`ContainerBackend`] for this host's [`OsCapabilityMatrix`].
    #[must_use]
    pub fn select_backend(&self) -> ContainerBackend {
        match self.os_capabilities.os {
            OsFamily::Windows if self.os_capabilities.is_supported(OsCapability::WindowsJobObjects) => {
                ContainerBackend::WindowsJob
            }
            OsFamily::MacOs if self.os_capabilities.is_supported(OsCapability::MacOsAppSandbox) => {
                ContainerBackend::MacOsVm
            }
            OsFamily::FreeBsd if self.os_capabilities.is_supported(OsCapability::FreeBsdJails) => {
                ContainerBackend::FreeBsdJail
            }
            _ => ContainerBackend::ProcessIsolated,
        }
    }

    /// Validates `spec` against host capabilities and writes its OCI v1.2 bundle on disk.
    pub async fn create(&self, spec: ContainerSpec) -> Result<ContainerInfo> {
        spec.validate()?;
        spec.isolation
            .validate_for_host(&self.os_capabilities)
            .map_err(|e| ContainerError::SecurityViolation {
                id: spec.id.clone(),
                reason: e.to_string(),
            })?;

        let mut map = self.containers.write().await;
        if map.contains_key(&spec.id) {
            return Err(ContainerError::AlreadyExists(spec.id));
        }
        if map.len() >= self.max_containers {
            return Err(ContainerError::CapacityExceeded(self.max_containers));
        }

        let bundle_dir = self.state_dir.join("containers").join(&spec.id);
        let oci = build_oci_spec(&spec, self.host_uid);
        write_oci_bundle(&bundle_dir, &oci)?;

        let backend = self.select_backend();
        let process_id = format!("ctr-{}", spec.id);
        let id = spec.id.clone();

        let managed = ManagedContainer {
            spec,
            oci,
            backend,
            bundle_dir,
            process_id,
            started_once: false,
        };
        let info = self.snapshot_entry(&managed).await;
        map.insert(id.clone(), managed);

        self.emit_event("container.created", &id, &info.state);
        info!(container_id = %id, backend = ?backend, "OCI container bundle created");
        Ok(info)
    }

    /// Starts a previously created container under [`ProcessEngine`] supervision.
    pub async fn start(&self, id: &str) -> Result<ContainerInfo> {
        let mut map = self.containers.write().await;
        let entry = map
            .get_mut(id)
            .ok_or_else(|| ContainerError::NotFound(id.to_owned()))?;

        if entry.started_once {
            let current = self.snapshot_entry(entry).await;
            if matches!(current.state, ContainerState::Running { .. }) {
                return Err(ContainerError::InvalidState {
                    id: id.to_owned(),
                    reason: "container is already running".to_owned(),
                });
            }
            let _ = self.processes.remove_process(&entry.process_id).await;
        }

        let mut proc_spec = ProcessSpec::new(
            entry.process_id.clone(),
            entry.spec.name.clone(),
            entry.spec.command.clone(),
        )
        .with_args(entry.spec.args.clone())
        .with_restart_policy(entry.spec.restart_policy.clone());
        proc_spec.working_dir = Some(entry.bundle_dir.join(&entry.oci.root.path));
        proc_spec.env = entry.spec.env.clone();
        proc_spec.inherit_env = false;
        proc_spec.isolation = entry.spec.isolation.clone();

        self.processes.start_process(proc_spec).await?;
        entry.started_once = true;

        let info = self.snapshot_entry(entry).await;
        self.emit_event("container.started", id, &info.state);
        Ok(info)
    }

    /// Stops a running container cleanly.
    pub async fn stop(&self, id: &str) -> Result<ContainerInfo> {
        let map = self.containers.read().await;
        let entry = map
            .get(id)
            .ok_or_else(|| ContainerError::NotFound(id.to_owned()))?;
        if entry.started_once {
            let _ = self.processes.stop_process(&entry.process_id).await;
        }
        let info = self.snapshot_entry(entry).await;
        self.emit_event("container.stopped", id, &info.state);
        Ok(info)
    }

    /// Stops (if running), deletes the OCI bundle directory, and unregisters the container.
    pub async fn remove(&self, id: &str) -> Result<()> {
        let entry = self
            .containers
            .write()
            .await
            .remove(id)
            .ok_or_else(|| ContainerError::NotFound(id.to_owned()))?;

        if entry.started_once {
            let _ = self.processes.remove_process(&entry.process_id).await;
        }
        if entry.bundle_dir.exists() {
            fs::remove_dir_all(&entry.bundle_dir)
                .map_err(|e| ContainerError::io(&entry.bundle_dir, e))?;
        }
        Ok(())
    }

    /// Inspects live container status.
    pub async fn inspect(&self, id: &str) -> Result<ContainerInfo> {
        let map = self.containers.read().await;
        let entry = map
            .get(id)
            .ok_or_else(|| ContainerError::NotFound(id.to_owned()))?;
        Ok(self.snapshot_entry(entry).await)
    }

    /// Returns the OCI v1.2 runtime specification generated for `id`.
    pub async fn oci_config(&self, id: &str) -> Result<OciSpec> {
        let map = self.containers.read().await;
        let entry = map
            .get(id)
            .ok_or_else(|| ContainerError::NotFound(id.to_owned()))?;
        Ok(entry.oci.clone())
    }

    /// Lists live snapshots for all managed containers.
    pub async fn list(&self) -> Vec<ContainerInfo> {
        let map = self.containers.read().await;
        let mut out = Vec::with_capacity(map.len());
        for entry in map.values() {
            out.push(self.snapshot_entry(entry).await);
        }
        out
    }

    /// Returns the last `tail` captured stdout/stderr log lines for container `id`.
    pub async fn logs(&self, id: &str, tail: usize) -> Result<Vec<LogLine>> {
        let map = self.containers.read().await;
        let entry = map
            .get(id)
            .ok_or_else(|| ContainerError::NotFound(id.to_owned()))?;
        if !entry.started_once {
            return Ok(Vec::new());
        }
        Ok(self.processes.logs(&entry.process_id, tail).await?)
    }

    async fn snapshot_entry(&self, entry: &ManagedContainer) -> ContainerInfo {
        let (state, rss_kb) = if entry.started_once {
            match self.processes.status(&entry.process_id).await {
                Ok(pinfo) => {
                    let cstate = match pinfo.state {
                        ProcessState::Starting | ProcessState::Restarting { .. } => {
                            ContainerState::Created
                        }
                        ProcessState::Running { pid, started_at_ms } => {
                            ContainerState::Running { pid, started_at_ms }
                        }
                        ProcessState::Stopping => ContainerState::Stopped { exit_code: None },
                        ProcessState::Stopped { exit_code } => {
                            ContainerState::Stopped { exit_code }
                        }
                        ProcessState::Failed { reason, .. } => ContainerState::Failed { reason },
                    };
                    (cstate, pinfo.rss_kb)
                }
                Err(_) => (ContainerState::Stopped { exit_code: None }, None),
            }
        } else {
            (ContainerState::Created, None)
        };

        ContainerInfo {
            id: entry.spec.id.clone(),
            name: entry.spec.name.clone(),
            image: entry.spec.image.clone(),
            state,
            backend: entry.backend,
            bundle_dir: entry.bundle_dir.clone(),
            oci_version: entry.oci.oci_version.clone(),
            rootless: entry.spec.rootless,
            rss_kb,
        }
    }

    fn emit_event(&self, topic: &str, id: &str, state: &ContainerState) {
        let payload = serde_json::json!({
            "container_id": id,
            "state": state,
        })
        .to_string();
        self.events.publish(
            "container-engine",
            PlatformEvent::Custom {
                topic: topic.to_owned(),
                payload,
            },
        );
    }
}

impl LifecycleComponent for ContainerEngine {
    fn name(&self) -> &'static str {
        "container-engine"
    }

    fn start(&self) -> BoxFuture<'_, vorqex_core::Result<()>> {
        Box::pin(async move {
            info!(
                max_containers = self.max_containers,
                backend = ?self.select_backend(),
                "container engine started"
            );
            Ok(())
        })
    }

    fn stop(&self) -> BoxFuture<'_, vorqex_core::Result<()>> {
        Box::pin(async move {
            let ids: Vec<String> = self.containers.read().await.keys().cloned().collect();
            for id in ids {
                let _ = self.stop(&id).await;
            }
            info!("container engine stopped all running containers");
            Ok(())
        })
    }
}

const fn default_max_containers(mode: OperatingMode) -> usize {
    match mode {
        OperatingMode::Nano => 4,
        OperatingMode::Lite => 16,
        OperatingMode::Standard => 64,
        OperatingMode::Full => 256,
        OperatingMode::Enterprise => 4_096,
    }
}
