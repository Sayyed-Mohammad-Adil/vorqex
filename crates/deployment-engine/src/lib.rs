//! **VORQEX Deployment Engine** (`vorqex-deployment-engine`).
//!
//! Orchestrates multi-replica application rollouts, just-in-time encrypted secret injection
//! from [`SecretVault`], scaling, revision history persistence, and one-step rollback.

use std::collections::BTreeMap;
use std::path::PathBuf;
use std::sync::Arc;
use std::time::{SystemTime, UNIX_EPOCH};

use serde::{Deserialize, Serialize};
use tokio::sync::RwLock;
use tracing::info;
use vorqex_core::{EventBus, PlatformEvent};
use vorqex_database::{ApplicationRecord, DeploymentRecord, MetadataStore};
use vorqex_process_engine::{ProcessEngine, ProcessSpec, RestartPolicy};
use vorqex_security::{IsolationProfile, SecretVault};

/// Result alias using [`DeploymentError`].
pub type Result<T> = std::result::Result<T, DeploymentError>;

/// Errors returned by deployment, scaling, and rollback operations.
#[derive(Debug, thiserror::Error)]
pub enum DeploymentError {
    /// Invalid deployment specification.
    #[error("invalid deployment spec: {0}")]
    InvalidSpec(String),

    /// Application was not found.
    #[error("application '{0}' not found")]
    NotFound(String),

    /// No previous revision exists for rollback.
    #[error("no previous revision available to roll back '{0}'")]
    NoPreviousRevision(String),

    /// Secret resolution failed.
    #[error("secret injection failed for key '{key}': {reason}")]
    SecretInjection {
        /// Secret vault key name.
        key: String,
        /// Error details.
        reason: String,
    },

    /// Process launch failed during rollout.
    #[error("rollout process error: {0}")]
    Process(#[from] vorqex_process_engine::ProcessError),
}

/// Application deployment specification.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct DeploymentSpec {
    /// Unique application name (ASCII alphanumeric, `-`, `_`).
    pub app_name: String,
    /// Release version label (e.g., `"1.0.0"`).
    pub version: String,
    /// Runtime identifier (`"native"`, `"rust"`, `"nodejs"`, etc.).
    pub runtime: String,
    /// Executable command.
    pub program: String,
    /// Command arguments.
    pub args: Vec<String>,
    /// Optional working directory.
    pub working_dir: Option<PathBuf>,
    /// Desired replica count (`>= 1`).
    pub replicas: u32,
    /// Plaintext non-secret environment variables.
    pub env: BTreeMap<String, String>,
    /// Secret bindings (`ENV_VAR_NAME -> SecretVault key name`) resolved only in memory at launch.
    pub secret_env: BTreeMap<String, String>,
    /// Restart policy for supervised replicas.
    pub restart_policy: RestartPolicy,
    /// Security isolation profile.
    pub isolation: IsolationProfile,
}

impl DeploymentSpec {
    /// Validates deployment specification invariants.
    pub fn validate(&self) -> Result<()> {
        if self.app_name.trim().is_empty()
            || self
                .app_name
                .chars()
                .any(|c| !(c.is_ascii_alphanumeric() || c == '-' || c == '_'))
        {
            return Err(DeploymentError::InvalidSpec(
                "app_name must be non-empty ASCII alphanumeric, '-' or '_'".to_owned(),
            ));
        }
        if self.version.trim().is_empty() {
            return Err(DeploymentError::InvalidSpec(
                "version must not be empty".to_owned(),
            ));
        }
        if self.program.trim().is_empty() {
            return Err(DeploymentError::InvalidSpec(
                "program must not be empty".to_owned(),
            ));
        }
        if self.replicas == 0 {
            return Err(DeploymentError::InvalidSpec(
                "replicas must be at least 1".to_owned(),
            ));
        }
        Ok(())
    }
}

/// Recorded deployment revision for an application.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct DeploymentRevision {
    /// Monotonic revision number (`1, 2, 3, ...`).
    pub revision: u32,
    /// Original deployment specification (never contains plaintext secrets).
    pub spec: DeploymentSpec,
    /// Active process IDs belonging to this revision.
    pub instance_ids: Vec<String>,
    /// Deployment status (`active`, `superseded`, `rolled_back`).
    pub status: String,
    /// Deployment timestamp (Unix ms).
    pub deployed_at_ms: u64,
}

/// Coordinates application deployments, secret injection, scaling, and rollbacks.
pub struct DeploymentEngine {
    processes: Arc<ProcessEngine>,
    vault: Option<Arc<SecretVault>>,
    store: Option<Arc<dyn MetadataStore>>,
    events: EventBus,
    revisions: RwLock<BTreeMap<String, Vec<DeploymentRevision>>>,
}

impl DeploymentEngine {
    /// Creates a new [`DeploymentEngine`].
    #[must_use]
    pub fn new(
        processes: Arc<ProcessEngine>,
        vault: Option<Arc<SecretVault>>,
        store: Option<Arc<dyn MetadataStore>>,
        events: EventBus,
    ) -> Self {
        Self {
            processes,
            vault,
            store,
            events,
            revisions: RwLock::new(BTreeMap::new()),
        }
    }

    /// Deploys a new revision of `spec`, injecting secrets from [`SecretVault`] in memory,
    /// starting new replicas, and stopping previous revision instances cleanly.
    pub async fn deploy(&self, spec: DeploymentSpec) -> Result<DeploymentRevision> {
        spec.validate()?;

        let resolved_env = self.resolve_env(&spec)?;
        let mut map = self.revisions.write().await;
        let history = map.entry(spec.app_name.clone()).or_default();
        let next_rev = u32::try_from(history.len()).unwrap_or(0) + 1;

        let mut new_instance_ids: Vec<String> = Vec::with_capacity(spec.replicas as usize);
        for idx in 1..=spec.replicas {
            let proc_id = format!("{}-r{next_rev}-{idx}", spec.app_name);
            let mut proc_spec = ProcessSpec::new(proc_id.clone(), spec.app_name.clone(), spec.program.clone())
                .with_args(spec.args.clone())
                .with_restart_policy(spec.restart_policy.clone());
            proc_spec.working_dir.clone_from(&spec.working_dir);
            proc_spec.env.clone_from(&resolved_env);
            proc_spec.inherit_env = false;
            proc_spec.isolation = spec.isolation.clone();

            if let Err(err) = self.processes.start_process(proc_spec).await {
                // Clean up partially started replicas from the failed rollout
                for started_id in &new_instance_ids {
                    let _ = self.processes.remove_process(started_id).await;
                }
                return Err(DeploymentError::Process(err));
            }
            new_instance_ids.push(proc_id);
        }

        // Stop superseded active revision instances
        if let Some(prev) = history.last_mut()
            && prev.status == "active"
        {
            for old_id in &prev.instance_ids {
                let _ = self.processes.remove_process(old_id).await;
            }
            "superseded".clone_into(&mut prev.status);
        }

        let deployed_at_ms = now_ms();
        let rev = DeploymentRevision {
            revision: next_rev,
            spec: spec.clone(),
            instance_ids: new_instance_ids,
            status: "active".to_owned(),
            deployed_at_ms,
        };
        history.push(rev.clone());
        drop(map);

        self.persist_metadata(&spec, &rev);
        self.emit("deployment.succeeded", &spec.app_name, &spec.version, next_rev);
        info!(
            app = %spec.app_name,
            version = %spec.version,
            revision = next_rev,
            replicas = spec.replicas,
            "application deployed"
        );
        Ok(rev)
    }

    /// Scales the active deployment of `app_name` to `target_replicas`.
    pub async fn scale(&self, app_name: &str, target_replicas: u32) -> Result<DeploymentRevision> {
        let active_spec = {
            let map = self.revisions.read().await;
            let history = map
                .get(app_name)
                .ok_or_else(|| DeploymentError::NotFound(app_name.to_owned()))?;
            let mut spec = history
                .last()
                .ok_or_else(|| DeploymentError::NotFound(app_name.to_owned()))?
                .spec
                .clone();
            spec.replicas = target_replicas;
            spec
        };
        self.deploy(active_spec).await
    }

    /// Rolls back `app_name` to the immediately preceding revision.
    pub async fn rollback(&self, app_name: &str) -> Result<DeploymentRevision> {
        let prev_spec = {
            let map = self.revisions.read().await;
            let history = map
                .get(app_name)
                .ok_or_else(|| DeploymentError::NotFound(app_name.to_owned()))?;
            if history.len() < 2 {
                return Err(DeploymentError::NoPreviousRevision(app_name.to_owned()));
            }
            history[history.len() - 2].spec.clone()
        };

        let rev = self.deploy(prev_spec).await?;
        self.emit("deployment.rolled_back", app_name, &rev.spec.version, rev.revision);
        Ok(rev)
    }

    /// Returns the revision history for `app_name`.
    pub async fn history(&self, app_name: &str) -> Result<Vec<DeploymentRevision>> {
        self.revisions
            .read()
            .await
            .get(app_name)
            .cloned()
            .ok_or_else(|| DeploymentError::NotFound(app_name.to_owned()))
    }

    fn resolve_env(&self, spec: &DeploymentSpec) -> Result<BTreeMap<String, String>> {
        let mut env = spec.env.clone();
        if !spec.secret_env.is_empty() {
            let vault = self.vault.as_ref().ok_or_else(|| DeploymentError::SecretInjection {
                key: "*".to_owned(),
                reason: "no SecretVault configured on DeploymentEngine".to_owned(),
            })?;
            for (env_name, secret_key) in &spec.secret_env {
                let bytes = vault
                    .get_secret(secret_key)
                    .map_err(|e| DeploymentError::SecretInjection {
                        key: secret_key.clone(),
                        reason: e.to_string(),
                    })?;
                let val = String::from_utf8(bytes).map_err(|e| DeploymentError::SecretInjection {
                    key: secret_key.clone(),
                    reason: format!("secret is not valid UTF-8: {e}"),
                })?;
                env.insert(env_name.clone(), val);
            }
        }
        Ok(env)
    }

    fn persist_metadata(&self, spec: &DeploymentSpec, rev: &DeploymentRevision) {
        let Some(ref store) = self.store else {
            return;
        };
        let ts = i64::try_from(rev.deployed_at_ms).unwrap_or(i64::MAX);
        let app_id = format!("app-{}", spec.app_name);
        let _ = store.upsert_application(&ApplicationRecord {
            id: app_id.clone(),
            name: spec.app_name.clone(),
            runtime: spec.runtime.clone(),
            desired_instances: spec.replicas,
            config_json: serde_json::json!({
                "version": spec.version,
                "revision": rev.revision,
            })
            .to_string(),
            created_at_ms: ts,
        });
        let _ = store.record_deployment(&DeploymentRecord {
            id: format!("dep-{}-r{}", spec.app_name, rev.revision),
            application_id: app_id,
            server_id: None,
            version: spec.version.clone(),
            status: rev.status.clone(),
            deployed_at_ms: ts,
        });
    }

    fn emit(&self, topic: &str, app: &str, version: &str, revision: u32) {
        self.events.publish(
            "deployment-engine",
            PlatformEvent::Custom {
                topic: topic.to_owned(),
                payload: serde_json::json!({
                    "app": app,
                    "version": version,
                    "revision": revision,
                })
                .to_string(),
            },
        );
    }
}

fn now_ms() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |d| u64::try_from(d.as_millis()).unwrap_or(u64::MAX))
}

#[cfg(test)]
mod tests {
    use std::time::Duration;

    use vorqex_core::{OperatingMode, current_os_adapter};
    use vorqex_database::SqliteStore;
    use vorqex_process_engine::LogStream;
    use vorqex_security::MasterKey;

    use super::*;

    #[tokio::test]
    async fn deploys_injects_secrets_scales_and_rolls_back() {
        let adapter = current_os_adapter();
        let events = EventBus::new(32);
        let procs = Arc::new(ProcessEngine::for_mode(
            OperatingMode::Standard,
            adapter.capabilities(),
            events.clone(),
        ));
        let vault = Arc::new(SecretVault::new(MasterKey::generate("deploy-k1"), 32));
        vault
            .put_secret("DB_PASS", b"s3cr3t-injected")
            .expect("store secret");
        let store: Arc<dyn MetadataStore> =
            Arc::new(SqliteStore::open_in_memory().expect("sqlite"));

        let engine = DeploymentEngine::new(
            Arc::clone(&procs),
            Some(vault),
            Some(Arc::clone(&store)),
            events,
        );

        let (prog, args_v1) = if cfg!(windows) {
            ("cmd".to_owned(), vec!["/C".to_owned(), "echo v1=%APP_SECRET%".to_owned()])
        } else {
            ("/bin/sh".to_owned(), vec!["-c".to_owned(), "echo v1=$APP_SECRET".to_owned()])
        };

        let mut secret_env = BTreeMap::new();
        secret_env.insert("APP_SECRET".to_owned(), "DB_PASS".to_owned());

        let spec_v1 = DeploymentSpec {
            app_name: "orders".to_owned(),
            version: "1.0.0".to_owned(),
            runtime: "native".to_owned(),
            program: prog.clone(),
            args: args_v1,
            working_dir: None,
            replicas: 1,
            env: BTreeMap::new(),
            secret_env: secret_env.clone(),
            restart_policy: RestartPolicy::Never,
            isolation: IsolationProfile::strict_rootless(),
        };

        let r1 = engine.deploy(spec_v1).await.expect("deploy v1");
        assert_eq!(r1.revision, 1);
        tokio::time::sleep(Duration::from_millis(150)).await;
        let logs = procs.logs(&r1.instance_ids[0], 10).await.expect("logs");
        assert!(
            logs.iter()
                .any(|l| l.stream == LogStream::Stdout && l.line.contains("v1=s3cr3t-injected")),
            "expected secret injected in stdout, got: {logs:?}"
        );

        // Deploy v2 with 2 replicas, then roll back to v1
        let spec_v2 = DeploymentSpec {
            app_name: "orders".to_owned(),
            version: "2.0.0".to_owned(),
            runtime: "native".to_owned(),
            program: prog,
            args: if cfg!(windows) {
                vec!["/C".to_owned(), "echo v2".to_owned()]
            } else {
                vec!["-c".to_owned(), "echo v2".to_owned()]
            },
            working_dir: None,
            replicas: 2,
            env: BTreeMap::new(),
            secret_env,
            restart_policy: RestartPolicy::Never,
            isolation: IsolationProfile::strict_rootless(),
        };
        let r2 = engine.deploy(spec_v2).await.expect("deploy v2");
        assert_eq!(r2.revision, 2);
        assert_eq!(r2.instance_ids.len(), 2);

        let r3 = engine.rollback("orders").await.expect("rollback to v1");
        assert_eq!(r3.revision, 3);
        assert_eq!(r3.spec.version, "1.0.0");

        let db_deps = store
            .list_deployments("app-orders", 10)
            .expect("list db deployments");
        assert_eq!(db_deps.len(), 3);
        procs.stop_all().await;
    }
}
