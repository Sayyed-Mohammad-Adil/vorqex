//! Container specifications, mounts, backend selection, and runtime state snapshots.

use std::collections::BTreeMap;
use std::path::PathBuf;

use serde::{Deserialize, Serialize};
use vorqex_process_engine::RestartPolicy;
use vorqex_security::IsolationProfile;

use crate::error::{ContainerError, Result};

/// Host bind mount attached to a container.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct BindMount {
    /// Host source path.
    pub source: PathBuf,
    /// Absolute mount destination inside the container (e.g., `"/data"`).
    pub destination: String,
    /// Whether the mount is read-only.
    pub read_only: bool,
}

/// Execution backend selected for running a container on the active OS.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ContainerBackend {
    /// Native OCI runtime (`crun` / `runc`) with Linux namespaces & cgroups v2.
    NativeOci,
    /// Rootless process-isolated container backed by `ProcessEngine` + OCI bundle.
    ProcessIsolated,
    /// Windows Job Object / native Windows container isolation.
    WindowsJob,
    /// macOS App Sandbox / VM-backed isolation.
    MacOsVm,
    /// `FreeBSD` Jails isolation.
    FreeBsdJail,
}

/// Complete specification for creating and running a VORQEX container.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ContainerSpec {
    /// Unique container ID (ASCII alphanumeric, `-`, `_`).
    pub id: String,
    /// Human-readable container name.
    pub name: String,
    /// Image reference (e.g., `"alpine:3.20"`, `"local/app:v1"`).
    pub image: String,
    /// Entrypoint executable command.
    pub command: String,
    /// Arguments passed to `command`.
    pub args: Vec<String>,
    /// Explicit environment variables.
    pub env: BTreeMap<String, String>,
    /// Working directory inside the container.
    pub working_dir: String,
    /// Optional bind mounts.
    pub mounts: Vec<BindMount>,
    /// Optional memory limit in MiB.
    pub memory_limit_mb: Option<u64>,
    /// Optional CPU limit in millicores (`1000` = 1 core).
    pub cpu_quota_millicores: Option<u32>,
    /// Run rootless by default (`true`).
    pub rootless: bool,
    /// Mount rootfs read-only by default (`true`).
    pub read_only_rootfs: bool,
    /// Isolate container network namespace where supported.
    pub network_isolated: bool,
    /// Crash recovery restart policy.
    pub restart_policy: RestartPolicy,
    /// Cross-platform security isolation profile.
    pub isolation: IsolationProfile,
}

impl ContainerSpec {
    /// Creates a new rootless, read-only-rootfs [`ContainerSpec`].
    #[must_use]
    pub fn new(
        id: impl Into<String>,
        name: impl Into<String>,
        image: impl Into<String>,
        command: impl Into<String>,
    ) -> Self {
        Self {
            id: id.into(),
            name: name.into(),
            image: image.into(),
            command: command.into(),
            args: Vec::new(),
            env: BTreeMap::new(),
            working_dir: "/".to_owned(),
            mounts: Vec::new(),
            memory_limit_mb: Some(256),
            cpu_quota_millicores: Some(1_000),
            rootless: true,
            read_only_rootfs: true,
            network_isolated: false,
            restart_policy: RestartPolicy::Never,
            isolation: IsolationProfile::strict_rootless(),
        }
    }

    /// Appends command arguments.
    #[must_use]
    pub fn with_args<I, S>(mut self, args: I) -> Self
    where
        I: IntoIterator<Item = S>,
        S: Into<String>,
    {
        self.args = args.into_iter().map(Into::into).collect();
        self
    }

    /// Validates container specification and mount security boundaries.
    pub fn validate(&self) -> Result<()> {
        if self.id.trim().is_empty()
            || self
                .id
                .chars()
                .any(|c| !(c.is_ascii_alphanumeric() || c == '-' || c == '_'))
        {
            return Err(ContainerError::InvalidSpec(
                "container id must be non-empty ASCII alphanumeric, '-' or '_'".to_owned(),
            ));
        }
        if self.name.trim().is_empty() {
            return Err(ContainerError::InvalidSpec(
                "container name must not be empty".to_owned(),
            ));
        }
        if self.image.trim().is_empty() {
            return Err(ContainerError::InvalidSpec(
                "container image reference must not be empty".to_owned(),
            ));
        }
        if self.command.trim().is_empty() {
            return Err(ContainerError::InvalidSpec(
                "container command must not be empty".to_owned(),
            ));
        }
        if self.memory_limit_mb == Some(0) {
            return Err(ContainerError::InvalidSpec(
                "memory_limit_mb must be at least 1 MiB".to_owned(),
            ));
        }
        for mount in &self.mounts {
            if !mount.destination.starts_with('/') || mount.destination.contains("..") {
                return Err(ContainerError::InvalidSpec(format!(
                    "unsafe mount destination '{}': must be absolute without '..'",
                    mount.destination
                )));
            }
        }
        Ok(())
    }
}

/// Live container lifecycle state.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "status", rename_all = "snake_case")]
pub enum ContainerState {
    /// OCI bundle created on disk; not yet started.
    Created,
    /// Container workload is running.
    Running {
        /// OS PID of container init process.
        pid: u32,
        /// Start timestamp (Unix ms).
        started_at_ms: u64,
    },
    /// Container stopped cleanly.
    Stopped {
        /// Exit code if available.
        exit_code: Option<i32>,
    },
    /// Container failed.
    Failed {
        /// Failure details.
        reason: String,
    },
}

/// Live snapshot of a managed container.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ContainerInfo {
    /// Container ID.
    pub id: String,
    /// Container name.
    pub name: String,
    /// Image reference.
    pub image: String,
    /// Live state.
    pub state: ContainerState,
    /// Execution backend selected for this host OS.
    pub backend: ContainerBackend,
    /// On-disk OCI bundle directory.
    pub bundle_dir: PathBuf,
    /// OCI runtime spec version.
    pub oci_version: String,
    /// Whether rootless execution is enabled.
    pub rootless: bool,
    /// Live resident set size (`VmRSS`) in KiB if running.
    pub rss_kb: Option<u64>,
}
