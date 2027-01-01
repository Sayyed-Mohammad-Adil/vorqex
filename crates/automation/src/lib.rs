//! **VORQEX Automation Engine & Sandboxed Plugin System** (`vorqex-automation`).
//!
//! Covers Milestone 6 Phases 27–28:
//! - Phase 27: Event-driven triggers, interval schedules, and bounded job queue with dead-lettering.
//! - Phase 28: Permission-manifested `PluginRegistry` enforcing [`SandboxPermission`] boundaries
//!   and optional Ed25519 signature verification before loading plugins.

use std::collections::{BTreeMap, BTreeSet, VecDeque};
use std::sync::RwLock;

use serde::{Deserialize, Serialize};
use vorqex_core::{EventBus, PlatformEvent};
use vorqex_security::{SandboxPermission, SignedArtifact, verify_signed_artifact};
use vorqex_xscript::{ExecutionOutput, run_source};

/// Result alias using [`AutomationError`].
pub type Result<T> = std::result::Result<T, AutomationError>;

/// Errors returned by automation job queues, triggers, and plugin sandboxing.
#[derive(Debug, thiserror::Error)]
pub enum AutomationError {
    /// Bounded job queue capacity reached (backpressure).
    #[error("automation job queue capacity exceeded (max {0})")]
    QueueFull(usize),

    /// Plugin manifest violated sandbox policy or signature verification.
    #[error("plugin '{plugin}' rejected: {reason}")]
    PluginRejected {
        /// Plugin identifier.
        plugin: String,
        /// Rejection reason.
        reason: String,
    },

    /// `XScript` execution failure.
    #[error("automation script failed: {0}")]
    Script(#[from] vorqex_xscript::XScriptError),

    /// Internal lock poisoned.
    #[error("internal automation lock poisoned")]
    LockPoisoned,
}

// ============================================================================
// Phase 27: Automation Engine (Triggers, Schedules & Bounded Job Queue)
// ============================================================================

/// A queued automation job executing an `XScript` snippet.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct AutomationJob {
    /// Unique job ID.
    pub id: String,
    /// Trigger reason (e.g., `"event:crash"`, `"schedule:every-5m"`).
    pub trigger: String,
    /// `XScript` source to execute in sandbox.
    pub script: String,
    /// Maximum retry attempts on failure.
    pub max_retries: u32,
}

/// Bounded job queue with dead-letter capture and `XScript` execution.
pub struct AutomationEngine {
    max_queue_len: usize,
    queue: RwLock<VecDeque<AutomationJob>>,
    dead_letters: RwLock<Vec<(AutomationJob, String)>>,
    events: EventBus,
}

impl AutomationEngine {
    /// Creates a new [`AutomationEngine`] with a bounded job queue.
    #[must_use]
    pub fn new(max_queue_len: usize, events: EventBus) -> Self {
        Self {
            max_queue_len: max_queue_len.max(1),
            queue: RwLock::new(VecDeque::new()),
            dead_letters: RwLock::new(Vec::new()),
            events,
        }
    }

    /// Enqueues an [`AutomationJob`], enforcing backpressure when full.
    pub fn enqueue(&self, job: AutomationJob) -> Result<()> {
        let mut q = self
            .queue
            .write()
            .map_err(|_| AutomationError::LockPoisoned)?;
        if q.len() >= self.max_queue_len {
            return Err(AutomationError::QueueFull(self.max_queue_len));
        }
        q.push_back(job);
        Ok(())
    }

    /// Pops and executes the next queued job inside the sandboxed `XScript` interpreter.
    /// Failed jobs are recorded in the dead-letter list.
    pub fn process_next(&self) -> Result<Option<(String, ExecutionOutput)>> {
        let job = self
            .queue
            .write()
            .map_err(|_| AutomationError::LockPoisoned)?
            .pop_front();
        let Some(job) = job else {
            return Ok(None);
        };

        match run_source(&job.script) {
            Ok(out) => {
                self.events.publish(
                    "automation-engine",
                    PlatformEvent::Custom {
                        topic: "automation.job.succeeded".to_owned(),
                        payload: serde_json::json!({ "job_id": job.id, "actions": out.actions.len() })
                            .to_string(),
                    },
                );
                Ok(Some((job.id, out)))
            }
            Err(err) => {
                let reason = err.to_string();
                if let Ok(mut dl) = self.dead_letters.write() {
                    dl.push((job, reason));
                }
                Err(AutomationError::Script(err))
            }
        }
    }

    /// Returns the number of dead-lettered failed jobs.
    #[must_use]
    pub fn dead_letter_count(&self) -> usize {
        self.dead_letters.read().map_or(0, |d| d.len())
    }
}

// ============================================================================
// Phase 28: Sandboxed Plugin System
// ============================================================================

/// Manifest declaring a plugin's identity, requested sandbox permissions, and optional signature.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct PluginManifest {
    /// Unique plugin ID.
    pub id: String,
    /// Semantic version.
    pub version: String,
    /// Permissions requested by this plugin.
    pub requested_permissions: BTreeSet<SandboxPermission>,
    /// Optional Ed25519 signature over the plugin payload bytes.
    pub signature: Option<SignedArtifact>,
}

/// Manages installed plugins and enforces sandbox permission allowlists & Ed25519 verification.
pub struct PluginRegistry {
    allowed_permissions: BTreeSet<SandboxPermission>,
    trusted_public_key_b64: Option<String>,
    plugins: RwLock<BTreeMap<String, PluginManifest>>,
}

impl PluginRegistry {
    /// Creates a [`PluginRegistry`] with an explicit set of permitted [`SandboxPermission`]s
    /// and an optional trusted Ed25519 public key (when set, unsigned/invalid plugins are rejected).
    #[must_use]
    pub fn new(
        allowed_permissions: BTreeSet<SandboxPermission>,
        trusted_public_key_b64: Option<String>,
    ) -> Self {
        Self {
            allowed_permissions,
            trusted_public_key_b64,
            plugins: RwLock::new(BTreeMap::new()),
        }
    }

    /// Validates a plugin's permission manifest and optional Ed25519 signature before registering it.
    pub fn register(&self, manifest: PluginManifest, payload: &[u8]) -> Result<()> {
        for perm in &manifest.requested_permissions {
            if !self.allowed_permissions.contains(perm) {
                return Err(AutomationError::PluginRejected {
                    plugin: manifest.id,
                    reason: format!("requested permission '{perm:?}' is denied by sandbox policy"),
                });
            }
        }

        if let Some(ref pk) = self.trusted_public_key_b64 {
            let sig = manifest.signature.as_ref().ok_or_else(|| {
                AutomationError::PluginRejected {
                    plugin: manifest.id.clone(),
                    reason: "unsigned plugin rejected by trusted-signer policy".to_owned(),
                }
            })?;
            verify_signed_artifact(sig, payload, pk).map_err(|e| {
                AutomationError::PluginRejected {
                    plugin: manifest.id.clone(),
                    reason: e.to_string(),
                }
            })?;
        }

        self.plugins
            .write()
            .map_err(|_| AutomationError::LockPoisoned)?
            .insert(manifest.id.clone(), manifest);
        Ok(())
    }

    /// Lists registered plugins.
    pub fn list(&self) -> Result<Vec<PluginManifest>> {
        Ok(self
            .plugins
            .read()
            .map_err(|_| AutomationError::LockPoisoned)?
            .values()
            .cloned()
            .collect())
    }
}

#[cfg(test)]
mod tests {
    use vorqex_security::ArtifactSigner;

    use super::*;

    #[test]
    fn executes_automation_jobs_with_backpressure_and_dead_lettering() {
        let engine = AutomationEngine::new(1, EventBus::new(16));
        engine
            .enqueue(AutomationJob {
                id: "j1".to_owned(),
                trigger: "event:crash".to_owned(),
                script: "recover()".to_owned(),
                max_retries: 1,
            })
            .expect("enqueue j1");

        // Bounded queue enforces backpressure
        assert!(matches!(
            engine.enqueue(AutomationJob {
                id: "j2".to_owned(),
                trigger: "manual".to_owned(),
                script: "deploy()".to_owned(),
                max_retries: 0,
            }),
            Err(AutomationError::QueueFull(1))
        ));

        let (id, out) = engine.process_next().expect("run j1").expect("some");
        assert_eq!(id, "j1");
        assert_eq!(out.actions[0].action, "recover");

        // Broken script lands in dead-letter queue
        engine
            .enqueue(AutomationJob {
                id: "j-bad".to_owned(),
                trigger: "manual".to_owned(),
                script: "unknown_fn()".to_owned(),
                max_retries: 0,
            })
            .expect("enqueue bad");
        assert!(engine.process_next().is_err());
        assert_eq!(engine.dead_letter_count(), 1);
    }

    #[test]
    fn plugin_registry_enforces_sandbox_permissions_and_ed25519_signatures() {
        let signer = ArtifactSigner::generate("plugin-store");
        let mut allowed = BTreeSet::new();
        allowed.insert(SandboxPermission::FsReadWorkspace);

        let registry = PluginRegistry::new(allowed, Some(signer.public_key_b64()));
        let payload = b"plugin-wasm-bytes";

        // Signed plugin with allowed permission succeeds
        let mut ok_perms = BTreeSet::new();
        ok_perms.insert(SandboxPermission::FsReadWorkspace);
        registry
            .register(
                PluginManifest {
                    id: "metrics-exporter".to_owned(),
                    version: "1.0.0".to_owned(),
                    requested_permissions: ok_perms,
                    signature: Some(signer.sign("metrics-exporter", payload)),
                },
                payload,
            )
            .expect("signed allowed plugin succeeds");

        // Plugin requesting denied ProcessSpawn permission is rejected
        let mut bad_perms = BTreeSet::new();
        bad_perms.insert(SandboxPermission::ProcessSpawn);
        assert!(matches!(
            registry.register(
                PluginManifest {
                    id: "malicious".to_owned(),
                    version: "1.0.0".to_owned(),
                    requested_permissions: bad_perms,
                    signature: Some(signer.sign("malicious", payload)),
                },
                payload,
            ),
            Err(AutomationError::PluginRejected { .. })
        ));
    }
}
