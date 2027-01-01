//! **VORQEX Runtime Manager** (`vorqex-runtime-manager`).
//!
//! Provides the Universal Execution API, Lazy Runtime Loader, [`RuntimeRegistry`],
//! common [`RuntimeAdapter`] trait, and cross-platform `PATH`/version probing.

pub mod adapter;
pub mod error;
pub mod probe;
pub mod registry;

use std::path::Path;
use std::sync::Arc;
use std::time::{SystemTime, UNIX_EPOCH};

use tracing::info;
use vorqex_core::engine::{BoxFuture, LifecycleComponent};
use vorqex_core::{EventBus, PlatformEvent};
use vorqex_database::{MetadataStore, RuntimeConfigRecord};
use vorqex_process_engine::{ProcessEngine, ProcessInfo, ProcessSpec, RestartPolicy};
use vorqex_security::IsolationProfile;

pub use adapter::{
    NativeBinaryAdapter, RuntimeAdapter, RuntimeAvailability, RuntimeDescriptor, RuntimeEcosystem,
    RuntimeLaunchPlan,
};
pub use error::{Result, RuntimeError};
pub use probe::{find_in_path, probe_version};
pub use registry::{RuntimeRegistry, RuntimeSummary};

/// Request parameters for executing an application through the Universal Execution API.
#[derive(Debug, Clone)]
pub struct AppExecutionRequest<'a> {
    /// Unique process ID.
    pub app_id: &'a str,
    /// Human-readable application name.
    pub name: &'a str,
    /// Explicit runtime ID or `"auto"` for automatic project detection.
    pub runtime: &'a str,
    /// Project working directory.
    pub project_dir: &'a Path,
    /// Optional entrypoint file/binary.
    pub entrypoint: Option<&'a str>,
    /// Application arguments.
    pub args: &'a [String],
    /// Crash recovery restart policy.
    pub restart_policy: RestartPolicy,
    /// Security isolation profile.
    pub isolation: IsolationProfile,
}

/// Coordinates runtime adapters, lazy availability probing, metadata persistence, and execution.
pub struct RuntimeManager {
    registry: RuntimeRegistry,
    processes: Arc<ProcessEngine>,
    events: EventBus,
    store: Option<Arc<dyn MetadataStore>>,
}

impl RuntimeManager {
    /// Creates a [`RuntimeManager`] preloaded with the built-in [`NativeBinaryAdapter`].
    #[must_use]
    pub fn with_builtins(
        processes: Arc<ProcessEngine>,
        events: EventBus,
        store: Option<Arc<dyn MetadataStore>>,
    ) -> Self {
        let registry = RuntimeRegistry::new();
        let _ = registry.register(Arc::new(NativeBinaryAdapter::new()));
        Self {
            registry,
            processes,
            events,
            store,
        }
    }

    /// Returns the underlying lazy [`RuntimeRegistry`].
    #[must_use]
    pub const fn registry(&self) -> &RuntimeRegistry {
        &self.registry
    }

    /// Registers an additional language/ecosystem [`RuntimeAdapter`].
    pub fn register_adapter(&self, adapter: Arc<dyn RuntimeAdapter>) -> Result<()> {
        self.registry.register(adapter)
    }

    /// Probes a runtime lazily and persists its detected version into [`MetadataStore`] if active.
    pub fn check_and_record(&self, runtime_id: &str) -> Result<RuntimeAvailability> {
        let avail = self.registry.check_availability(runtime_id)?;
        if let RuntimeAvailability::Installed { ref version, .. } = avail
            && let Some(ref store) = self.store
        {
            let now_ms = i64::try_from(
                SystemTime::now()
                    .duration_since(UNIX_EPOCH)
                    .map_or(0, |d| d.as_millis()),
            )
            .unwrap_or(i64::MAX);
            let _ = store.upsert_runtime_config(&RuntimeConfigRecord {
                id: format!("rt-{runtime_id}"),
                runtime_name: runtime_id.to_owned(),
                version: version.clone().unwrap_or_else(|| "unknown".to_owned()),
                adapter_config_json: "{}".to_owned(),
                updated_at_ms: now_ms,
            });
        }
        Ok(avail)
    }

    /// Universal Execution API: resolves runtime (`"auto"` or explicit), checks lazy availability,
    /// prepares launch plan, and starts supervised execution via [`ProcessEngine`].
    pub async fn execute_app(&self, req: AppExecutionRequest<'_>) -> Result<ProcessInfo> {
        let runtime_id = if req.runtime.eq_ignore_ascii_case("auto") {
            let detected = self.registry.detect_project_runtimes(req.project_dir)?;
            detected
                .first()
                .map(|d| d.id.clone())
                .ok_or_else(|| RuntimeError::AutoDetectFailed(req.project_dir.to_path_buf()))?
        } else {
            req.runtime.to_owned()
        };

        let adapter = self.registry.get(&runtime_id)?;
        match self.check_and_record(&runtime_id)? {
            RuntimeAvailability::Installed { .. } => {}
            RuntimeAvailability::NotInstalled { install_hint } => {
                return Err(RuntimeError::NotInstalled {
                    runtime: runtime_id,
                    install_hint,
                });
            }
            RuntimeAvailability::Unavailable { reason } => {
                return Err(RuntimeError::LaunchPlanFailed {
                    runtime: runtime_id,
                    reason,
                });
            }
        }

        let plan = adapter.prepare_launch(req.project_dir, req.entrypoint, req.args)?;
        let mut proc_spec = ProcessSpec::new(req.app_id, req.name, plan.program)
            .with_args(plan.args)
            .with_restart_policy(req.restart_policy);
        proc_spec.working_dir = Some(plan.working_dir);
        proc_spec.env = plan.env;
        proc_spec.isolation = req.isolation;

        let info = self.processes.start_process(proc_spec).await?;

        let payload = serde_json::json!({
            "app_id": req.app_id,
            "runtime": runtime_id,
            "state": info.state,
        })
        .to_string();
        self.events.publish(
            "runtime-manager",
            PlatformEvent::Custom {
                topic: "runtime.launched".to_owned(),
                payload,
            },
        );

        info!(app_id = req.app_id, runtime = %runtime_id, "application launched via RuntimeManager");
        Ok(info)
    }
}

impl LifecycleComponent for RuntimeManager {
    fn name(&self) -> &'static str {
        "runtime-manager"
    }

    fn start(&self) -> BoxFuture<'_, vorqex_core::Result<()>> {
        Box::pin(async move {
            let count = self.registry.list(false).map_or(0, |l| l.len());
            info!(registered_runtimes = count, "runtime manager started (lazy mode)");
            Ok(())
        })
    }

    fn stop(&self) -> BoxFuture<'_, vorqex_core::Result<()>> {
        Box::pin(async move {
            info!("runtime manager stopped");
            Ok(())
        })
    }
}
