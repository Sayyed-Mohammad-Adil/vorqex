//! Cross-platform isolation profiles and plugin sandbox permission verification.

use std::collections::BTreeSet;

use serde::{Deserialize, Serialize};
use vorqex_core::{OsCapability, OsCapabilityMatrix};

use crate::error::{Result, SecurityError};

/// Fine-grained sandbox permissions for plugins and isolated workloads.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum SandboxPermission {
    /// Read files inside the workload's workspace directory.
    FsReadWorkspace,
    /// Write files inside the workload's workspace directory.
    FsWriteWorkspace,
    /// Open outbound network connections.
    NetOutbound,
    /// Bind local listening sockets.
    NetListen,
    /// Read environment variables explicitly injected for the workload.
    EnvRead,
    /// Spawn child processes.
    ProcessSpawn,
}

/// Security isolation profile enforced when launching processes, containers, or plugins.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[allow(clippy::struct_excessive_bools)]
pub struct IsolationProfile {
    /// Enforce rootless execution (default: `true`).
    pub rootless: bool,
    /// Drop all elevated OS/Linux capabilities (default: `true`).
    pub drop_all_capabilities: bool,
    /// Require read-only root filesystem where supported.
    pub read_only_rootfs: bool,
    /// Require OS-native namespace / jail / sandbox isolation.
    pub require_os_isolation: bool,
    /// Require seccomp syscall filtering (Linux).
    pub require_seccomp: bool,
    /// Require cgroups v2 / Job Object resource limits.
    pub require_resource_limits: bool,
    /// Explicit permissions granted inside a plugin or workload sandbox.
    pub sandbox_permissions: BTreeSet<SandboxPermission>,
}

impl Default for IsolationProfile {
    fn default() -> Self {
        Self::strict_rootless()
    }
}

impl IsolationProfile {
    /// Default least-privilege rootless isolation profile.
    #[must_use]
    pub fn strict_rootless() -> Self {
        let mut perms = BTreeSet::new();
        perms.insert(SandboxPermission::FsReadWorkspace);
        perms.insert(SandboxPermission::EnvRead);
        Self {
            rootless: true,
            drop_all_capabilities: true,
            read_only_rootfs: true,
            require_os_isolation: false,
            require_seccomp: false,
            require_resource_limits: false,
            sandbox_permissions: perms,
        }
    }

    /// Validates that this profile is satisfiable on the host's [`OsCapabilityMatrix`].
    pub fn validate_for_host(&self, matrix: &OsCapabilityMatrix) -> Result<()> {
        if self.rootless {
            matrix
                .require(OsCapability::RootlessExecution)
                .map_err(|e| SecurityError::IsolationViolation(e.to_string()))?;
        }
        if self.require_seccomp {
            matrix
                .require(OsCapability::Seccomp)
                .map_err(|e| SecurityError::IsolationViolation(e.to_string()))?;
        }
        if self.require_os_isolation {
            let has_native_isolation = matrix.is_supported(OsCapability::Namespaces)
                || matrix.is_supported(OsCapability::WindowsJobObjects)
                || matrix.is_supported(OsCapability::MacOsAppSandbox)
                || matrix.is_supported(OsCapability::FreeBsdJails);
            if !has_native_isolation {
                return Err(SecurityError::IsolationViolation(format!(
                    "no native OS isolation mechanism available on {}",
                    matrix.os
                )));
            }
        }
        if self.require_resource_limits {
            let has_limits = matrix.is_supported(OsCapability::CgroupsV2)
                || matrix.is_supported(OsCapability::WindowsJobObjects);
            if !has_limits {
                return Err(SecurityError::IsolationViolation(format!(
                    "no native resource-limit controller available on {}",
                    matrix.os
                )));
            }
        }
        Ok(())
    }

    /// Checks whether a specific [`SandboxPermission`] is granted by this profile.
    pub fn check_permission(&self, perm: SandboxPermission) -> Result<()> {
        if self.sandbox_permissions.contains(&perm) {
            Ok(())
        } else {
            Err(SecurityError::IsolationViolation(format!(
                "sandbox permission '{perm:?}' is not granted"
            )))
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use vorqex_core::os::{OsAdapter, WindowsAdapter};

    #[test]
    fn validates_isolation_against_os_capability_matrix() {
        let win_matrix = WindowsAdapter.capabilities();

        // Strict rootless profile with OS isolation works on Windows via Job Objects
        let mut ok_profile = IsolationProfile::strict_rootless();
        ok_profile.require_os_isolation = true;
        ok_profile.require_resource_limits = true;
        assert!(ok_profile.validate_for_host(&win_matrix).is_ok());

        // Requiring Linux seccomp on Windows must fail with IsolationViolation
        let mut bad_profile = IsolationProfile::strict_rootless();
        bad_profile.require_seccomp = true;
        assert!(matches!(
            bad_profile.validate_for_host(&win_matrix),
            Err(SecurityError::IsolationViolation(_))
        ));
    }
}
