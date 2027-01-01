//! **VORQEX Native Execution Engine** (`vorqex-native-engine`).
//!
//! Performs cross-platform native binary inspection (ELF, PE, Mach-O, WASM detection,
//! shebang scripts), supply-chain runtime verification (SHA-256 pinning & Ed25519
//! signatures), supervised execution via [`ProcessEngine`], and bounded one-shot execution.

pub mod error;
pub mod inspector;

use std::collections::BTreeMap;
use std::fs;
use std::path::{Path, PathBuf};
use std::process::Stdio;
use std::sync::Arc;
use std::time::Duration;

use serde::{Deserialize, Serialize};
use tokio::process::Command;
use tracing::info;
use vorqex_core::{CpuArch, EventBus, OsFamily, PlatformEvent};
use vorqex_process_engine::{ProcessEngine, ProcessInfo, ProcessSpec, RestartPolicy};
use vorqex_security::{IsolationProfile, SignedArtifact, verify_signed_artifact};

pub use error::{NativeExecError, Result};
pub use inspector::{BinaryFormat, BinaryMetadata, detect_format_and_arch, inspect_binary};

/// Pre-execution verification rules applied before launching a native binary.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct VerificationPolicy {
    /// Reject binaries whose format or architecture does not match the host OS/CPU.
    pub require_host_compatibility: bool,
    /// Require the Unix executable permission bit (`+x`).
    pub require_executable_bit: bool,
    /// Optional expected lowercase hex SHA-256 digest.
    pub expected_sha256: Option<String>,
    /// Optional Ed25519 attestation + base64 public key that must verify before execution.
    pub signed_attestation: Option<(SignedArtifact, String)>,
}

impl Default for VerificationPolicy {
    fn default() -> Self {
        Self {
            require_host_compatibility: true,
            require_executable_bit: true,
            expected_sha256: None,
            signed_attestation: None,
        }
    }
}

/// Specification for executing a verified native binary.
#[derive(Debug, Clone)]
pub struct NativeExecSpec {
    /// Unique process ID.
    pub id: String,
    /// Human-readable application name.
    pub name: String,
    /// Path to the native executable binary or script.
    pub binary_path: PathBuf,
    /// Command-line arguments.
    pub args: Vec<String>,
    /// Optional working directory.
    pub working_dir: Option<PathBuf>,
    /// Explicit environment variables.
    pub env: BTreeMap<String, String>,
    /// Whether to inherit host environment (`false` by default).
    pub inherit_env: bool,
    /// Crash recovery restart policy (used for supervised execution).
    pub restart_policy: RestartPolicy,
    /// Cross-platform isolation profile.
    pub isolation: IsolationProfile,
    /// Pre-execution verification policy.
    pub verification: VerificationPolicy,
}

impl NativeExecSpec {
    /// Creates a new [`NativeExecSpec`] with strict rootless isolation and default verification.
    #[must_use]
    pub fn new(
        id: impl Into<String>,
        name: impl Into<String>,
        binary_path: impl Into<PathBuf>,
    ) -> Self {
        Self {
            id: id.into(),
            name: name.into(),
            binary_path: binary_path.into(),
            args: Vec::new(),
            working_dir: None,
            env: BTreeMap::new(),
            inherit_env: false,
            restart_policy: RestartPolicy::Never,
            isolation: IsolationProfile::strict_rootless(),
            verification: VerificationPolicy::default(),
        }
    }
}

/// Output captured from a bounded one-shot native execution (`run_once`).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct NativeRunResult {
    /// Exit code if terminated normally.
    pub exit_code: Option<i32>,
    /// Captured UTF-8 stdout.
    pub stdout: String,
    /// Captured UTF-8 stderr.
    pub stderr: String,
    /// Verified binary metadata.
    pub binary: BinaryMetadata,
}

/// Native execution engine coordinating binary verification and supervised execution.
pub struct NativeExecutionEngine {
    processes: Arc<ProcessEngine>,
    host_os: OsFamily,
    host_arch: CpuArch,
    events: EventBus,
}

impl NativeExecutionEngine {
    /// Creates a new [`NativeExecutionEngine`] bound to `processes` and host OS/arch.
    #[must_use]
    pub fn new(
        processes: Arc<ProcessEngine>,
        host_os: OsFamily,
        host_arch: CpuArch,
        events: EventBus,
    ) -> Self {
        Self {
            processes,
            host_os,
            host_arch,
            events,
        }
    }

    /// Inspects a binary on disk without executing it.
    pub fn inspect(&self, path: &Path) -> Result<BinaryMetadata> {
        inspect_binary(path)
    }

    /// Verifies a binary against `policy` and the host OS/CPU before execution.
    pub fn verify_binary(
        &self,
        path: &Path,
        policy: &VerificationPolicy,
    ) -> Result<BinaryMetadata> {
        let meta = inspect_binary(path)?;

        if meta.format == BinaryFormat::WasmModule {
            return Err(NativeExecError::IncompatibleBinary {
                path: path.to_path_buf(),
                reason: "WebAssembly module detected; route to WASM runtime instead of native exec"
                    .to_owned(),
            });
        }

        if policy.require_host_compatibility && !meta.is_compatible_with(&self.host_os, &self.host_arch) {
            return Err(NativeExecError::IncompatibleBinary {
                path: path.to_path_buf(),
                reason: format!(
                    "format {:?} (arch {:?}) is not compatible with host {}/{}",
                    meta.format, meta.detected_arch, self.host_os, self.host_arch
                ),
            });
        }

        if policy.require_executable_bit && !meta.is_executable {
            return Err(NativeExecError::NotExecutable(path.to_path_buf()));
        }

        if let Some(ref expected) = policy.expected_sha256
            && !meta.sha256.eq_ignore_ascii_case(expected)
        {
            return Err(NativeExecError::VerificationFailed {
                path: path.to_path_buf(),
                reason: format!("SHA-256 mismatch (expected {expected}, got {})", meta.sha256),
            });
        }

        if let Some((ref attestation, ref pubkey_b64)) = policy.signed_attestation {
            let payload = fs::read(path).map_err(|e| NativeExecError::io(path, e))?;
            verify_signed_artifact(attestation, &payload, pubkey_b64).map_err(|e| {
                NativeExecError::VerificationFailed {
                    path: path.to_path_buf(),
                    reason: e.to_string(),
                }
            })?;
        }

        Ok(meta)
    }

    /// Verifies and launches a native binary under [`ProcessEngine`] supervision.
    pub async fn execute(&self, spec: NativeExecSpec) -> Result<ProcessInfo> {
        let meta = self.verify_binary(&spec.binary_path, &spec.verification)?;

        let mut proc_spec = ProcessSpec::new(
            spec.id.clone(),
            spec.name.clone(),
            spec.binary_path.to_string_lossy().into_owned(),
        )
        .with_args(spec.args)
        .with_restart_policy(spec.restart_policy);
        proc_spec.working_dir = spec.working_dir;
        proc_spec.env = spec.env;
        proc_spec.inherit_env = spec.inherit_env;
        proc_spec.isolation = spec.isolation;

        let info = self.processes.start_process(proc_spec).await?;

        let payload = serde_json::json!({
            "process_id": info.id,
            "binary": meta.path,
            "format": meta.format,
            "sha256": meta.sha256,
        })
        .to_string();
        self.events.publish(
            "native-engine",
            PlatformEvent::Custom {
                topic: "native.executed".to_owned(),
                payload,
            },
        );

        info!(
            process_id = %info.id,
            format = ?meta.format,
            "native binary verified and started"
        );
        Ok(info)
    }

    /// Verifies and executes a short-lived native binary to completion with a strict timeout.
    pub async fn run_once(
        &self,
        spec: NativeExecSpec,
        timeout: Duration,
    ) -> Result<NativeRunResult> {
        let meta = self.verify_binary(&spec.binary_path, &spec.verification)?;

        let mut cmd = Command::new(&spec.binary_path);
        cmd.args(&spec.args)
            .stdin(Stdio::null())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .kill_on_drop(true);

        if let Some(ref dir) = spec.working_dir {
            cmd.current_dir(dir);
        }
        if !spec.inherit_env {
            cmd.env_clear();
        }
        for (k, v) in &spec.env {
            cmd.env(k, v);
        }

        let output = tokio::time::timeout(timeout, cmd.output())
            .await
            .map_err(|_| {
                NativeExecError::Timeout(u64::try_from(timeout.as_millis()).unwrap_or(u64::MAX))
            })?
            .map_err(|e| NativeExecError::io(&spec.binary_path, e))?;

        Ok(NativeRunResult {
            exit_code: output.status.code(),
            stdout: String::from_utf8_lossy(&output.stdout).into_owned(),
            stderr: String::from_utf8_lossy(&output.stderr).into_owned(),
            binary: meta,
        })
    }
}
