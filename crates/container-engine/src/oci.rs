//! OCI Runtime Specification v1.2 (`config.json`) models and rootless bundle generator.

use std::fs;
use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};

use crate::error::{ContainerError, Result};
use crate::spec::ContainerSpec;

/// OCI Runtime Specification version emitted by VORQEX.
pub const OCI_RUNTIME_SPEC_VERSION: &str = "1.2.0";

/// OCI Runtime Specification root (`config.json`).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct OciSpec {
    /// OCI spec version (`"1.2.0"`).
    pub oci_version: String,
    /// Container hostname.
    pub hostname: String,
    /// Container root filesystem configuration.
    pub root: OciRoot,
    /// Container entrypoint process configuration.
    pub process: OciProcess,
    /// Filesystem mounts.
    pub mounts: Vec<OciMount>,
    /// Linux-specific namespaces, cgroups v2 limits, seccomp, and rootless UID mappings.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub linux: Option<OciLinuxSpec>,
}

/// OCI root filesystem configuration.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct OciRoot {
    /// Relative or absolute rootfs path (typically `"rootfs"`).
    pub path: String,
    /// Whether the rootfs is mounted read-only.
    pub readonly: bool,
}

/// OCI process configuration with least-privilege defaults.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct OciProcess {
    /// Whether to allocate a pseudo-terminal.
    pub terminal: bool,
    /// Container user/group identity.
    pub user: OciUser,
    /// Command and arguments.
    pub args: Vec<String>,
    /// Environment variables (`KEY=VALUE`).
    pub env: Vec<String>,
    /// Working directory inside container.
    pub cwd: String,
    /// Linux capability sets (empty by default for least privilege).
    pub capabilities: OciCapabilities,
    /// Prevents privilege escalation via setuid/setgid binaries (`true` by default).
    pub no_new_privileges: bool,
}

/// OCI UID/GID identity.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct OciUser {
    /// User ID inside container namespace.
    pub uid: u32,
    /// Group ID inside container namespace.
    pub gid: u32,
}

/// OCI Linux capability sets.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct OciCapabilities {
    /// Bounding capability set.
    pub bounding: Vec<String>,
    /// Effective capability set.
    pub effective: Vec<String>,
    /// Inheritable capability set.
    pub inheritable: Vec<String>,
    /// Permitted capability set.
    pub permitted: Vec<String>,
    /// Ambient capability set.
    pub ambient: Vec<String>,
}

/// OCI filesystem mount entry.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct OciMount {
    /// Destination path inside the container.
    pub destination: String,
    /// Mount type (`bind`, `proc`, `tmpfs`, etc.).
    #[serde(rename = "type")]
    pub mount_type: String,
    /// Source host path or virtual filesystem name.
    pub source: String,
    /// Mount options (e.g., `["rbind", "ro"]`).
    pub options: Vec<String>,
}

/// OCI Linux isolation configuration.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct OciLinuxSpec {
    /// Linux namespaces enabled for this container.
    pub namespaces: Vec<OciNamespace>,
    /// Rootless UID mappings.
    pub uid_mappings: Vec<OciIdMapping>,
    /// Rootless GID mappings.
    pub gid_mappings: Vec<OciIdMapping>,
    /// Optional cgroups v2 memory & CPU limits.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub resources: Option<OciResources>,
    /// Optional default-deny seccomp profile metadata.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub seccomp: Option<OciSeccomp>,
}

/// OCI Linux namespace entry.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct OciNamespace {
    /// Namespace type (`pid`, `mount`, `ipc`, `uts`, `user`, `network`).
    #[serde(rename = "type")]
    pub ns_type: String,
}

/// OCI rootless user-namespace ID mapping.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct OciIdMapping {
    /// ID inside the container.
    pub container_id: u32,
    /// ID on the host.
    pub host_id: u32,
    /// Range size.
    pub size: u32,
}

/// OCI cgroups v2 resource limits.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct OciResources {
    /// Memory limit configuration.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub memory: Option<OciMemoryResources>,
    /// CPU CFS quota/period configuration.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub cpu: Option<OciCpuResources>,
}

/// OCI memory limit in bytes.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct OciMemoryResources {
    /// Hard memory limit in bytes.
    pub limit: u64,
}

/// OCI CPU CFS quota/period.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct OciCpuResources {
    /// CFS quota in microseconds per period.
    pub quota: i64,
    /// CFS period in microseconds (standard = 100,000).
    pub period: u64,
}

/// OCI seccomp policy metadata.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct OciSeccomp {
    /// Default action (`SCMP_ACT_ERRNO`).
    pub default_action: String,
    /// Target architectures.
    pub architectures: Vec<String>,
}

/// Generates a rootless-by-default [`OciSpec`] from a [`ContainerSpec`].
#[must_use]
pub fn build_oci_spec(spec: &ContainerSpec, host_uid: u32) -> OciSpec {
    let mut args = vec![spec.command.clone()];
    args.extend(spec.args.iter().cloned());

    let env: Vec<String> = spec
        .env
        .iter()
        .map(|(k, v)| format!("{k}={v}"))
        .collect();

    let mut mounts = vec![OciMount {
        destination: "/proc".to_owned(),
        mount_type: "proc".to_owned(),
        source: "proc".to_owned(),
        options: Vec::new(),
    }];
    for bm in &spec.mounts {
        let mut opts = vec!["rbind".to_owned()];
        opts.push(if bm.read_only { "ro".to_owned() } else { "rw".to_owned() });
        mounts.push(OciMount {
            destination: bm.destination.clone(),
            mount_type: "bind".to_owned(),
            source: bm.source.to_string_lossy().into_owned(),
            options: opts,
        });
    }

    let mut namespaces = vec![
        OciNamespace { ns_type: "pid".to_owned() },
        OciNamespace { ns_type: "mount".to_owned() },
        OciNamespace { ns_type: "ipc".to_owned() },
        OciNamespace { ns_type: "uts".to_owned() },
    ];
    if spec.rootless {
        namespaces.push(OciNamespace { ns_type: "user".to_owned() });
    }
    if spec.network_isolated {
        namespaces.push(OciNamespace { ns_type: "network".to_owned() });
    }

    let resources = if spec.memory_limit_mb.is_some() || spec.cpu_quota_millicores.is_some() {
        Some(OciResources {
            memory: spec.memory_limit_mb.map(|mb| OciMemoryResources {
                limit: mb.saturating_mul(1024 * 1024),
            }),
            cpu: spec.cpu_quota_millicores.map(|mc| OciCpuResources {
                quota: i64::from(mc).saturating_mul(100),
                period: 100_000,
            }),
        })
    } else {
        None
    };

    let seccomp = if spec.isolation.require_seccomp {
        Some(OciSeccomp {
            default_action: "SCMP_ACT_ERRNO".to_owned(),
            architectures: vec!["SCMP_ARCH_X86_64".to_owned(), "SCMP_ARCH_AARCH64".to_owned()],
        })
    } else {
        None
    };

    OciSpec {
        oci_version: OCI_RUNTIME_SPEC_VERSION.to_owned(),
        hostname: spec.name.clone(),
        root: OciRoot {
            path: "rootfs".to_owned(),
            readonly: spec.read_only_rootfs,
        },
        process: OciProcess {
            terminal: false,
            user: OciUser { uid: 0, gid: 0 },
            args,
            env,
            cwd: spec.working_dir.clone(),
            capabilities: OciCapabilities::default(),
            no_new_privileges: true,
        },
        mounts,
        linux: Some(OciLinuxSpec {
            namespaces,
            uid_mappings: vec![OciIdMapping {
                container_id: 0,
                host_id: host_uid,
                size: 1,
            }],
            gid_mappings: vec![OciIdMapping {
                container_id: 0,
                host_id: host_uid,
                size: 1,
            }],
            resources,
            seccomp,
        }),
    }
}

/// Writes an OCI bundle (`config.json` + `rootfs/` directory) to `bundle_dir`.
pub fn write_oci_bundle(bundle_dir: &Path, oci: &OciSpec) -> Result<PathBuf> {
    let rootfs = bundle_dir.join(&oci.root.path);
    fs::create_dir_all(&rootfs).map_err(|e| ContainerError::io(&rootfs, e))?;

    let config_path = bundle_dir.join("config.json");
    let encoded = serde_json::to_string_pretty(oci)?;
    fs::write(&config_path, encoded).map_err(|e| ContainerError::io(&config_path, e))?;
    Ok(config_path)
}
