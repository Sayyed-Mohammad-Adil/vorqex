//! Cross-platform Universal OS Abstraction Layer (`vorqex_core::os`).
//!
//! Provides an OS-agnostic, capability-driven interface across Linux, Windows,
//! macOS, BSD (`FreeBSD`, `OpenBSD`, `NetBSD`), and Android on `x86_64`, `aarch64`, and `arm`.
//! Unsupported features return explicit [`VorqexError::UnsupportedCapability`] errors.

pub mod adapters;

use std::collections::BTreeMap;
use std::fmt;
use std::path::PathBuf;

use serde::{Deserialize, Serialize};

use crate::diagnostics::SecurityPosture;
use crate::error::{Result, VorqexError};

pub use adapters::{
    AndroidAdapter, BsdAdapter, BsdVariant, LinuxAdapter, MacOsAdapter, WindowsAdapter,
};

/// Operating system families supported by VORQEX.
#[derive(Debug, Clone, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum OsFamily {
    /// Linux distributions (Ubuntu, Debian, Fedora, RHEL, Alpine, Arch, etc.).
    Linux,
    /// Microsoft Windows 10/11 and Windows Server.
    Windows,
    /// Apple macOS (Intel and Apple Silicon).
    MacOs,
    /// `FreeBSD`.
    FreeBsd,
    /// `OpenBSD`.
    OpenBsd,
    /// `NetBSD`.
    NetBsd,
    /// Android (subject to platform sandbox permissions).
    Android,
    /// Any other operating system.
    Other(String),
}

impl OsFamily {
    /// Detects the compile-time target OS family.
    #[must_use]
    pub fn current() -> Self {
        match std::env::consts::OS {
            "linux" => Self::Linux,
            "windows" => Self::Windows,
            "macos" => Self::MacOs,
            "freebsd" => Self::FreeBsd,
            "openbsd" => Self::OpenBsd,
            "netbsd" => Self::NetBsd,
            "android" => Self::Android,
            other => Self::Other(other.to_owned()),
        }
    }

    /// Canonical lowercase identifier.
    #[must_use]
    pub fn as_str(&self) -> &str {
        match self {
            Self::Linux => "linux",
            Self::Windows => "windows",
            Self::MacOs => "macos",
            Self::FreeBsd => "freebsd",
            Self::OpenBsd => "openbsd",
            Self::NetBsd => "netbsd",
            Self::Android => "android",
            Self::Other(s) => s.as_str(),
        }
    }
}

impl fmt::Display for OsFamily {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.as_str())
    }
}

/// CPU architecture families supported by VORQEX.
#[derive(Debug, Clone, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum CpuArch {
    /// 64-bit x86 (`x86_64`).
    X86_64,
    /// 64-bit ARM (`aarch64` / ARM64).
    AArch64,
    /// 32-bit ARM (`arm`).
    Arm,
    /// Any other CPU architecture.
    Other(String),
}

impl CpuArch {
    /// Detects the compile-time target CPU architecture.
    #[must_use]
    pub fn current() -> Self {
        match std::env::consts::ARCH {
            "x86_64" => Self::X86_64,
            "aarch64" => Self::AArch64,
            "arm" => Self::Arm,
            other => Self::Other(other.to_owned()),
        }
    }

    /// Canonical identifier.
    #[must_use]
    pub fn as_str(&self) -> &str {
        match self {
            Self::X86_64 => "x86_64",
            Self::AArch64 => "aarch64",
            Self::Arm => "arm",
            Self::Other(s) => s.as_str(),
        }
    }
}

impl fmt::Display for CpuArch {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.as_str())
    }
}

/// Native OS capabilities tracked across all supported platforms.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum OsCapability {
    /// Linux namespaces (PID, mount, net, user, IPC, UTS).
    Namespaces,
    /// Linux cgroups v2 unified resource controller.
    CgroupsV2,
    /// Linux seccomp-bpf syscall filtering.
    Seccomp,
    /// Linux systemd service manager integration.
    Systemd,
    /// Linux `AppArmor` or `SELinux` mandatory access control.
    AppArmorOrSelinux,
    /// Windows Job Objects for process groups and resource limits.
    WindowsJobObjects,
    /// Windows Services (SCM) integration.
    WindowsServices,
    /// Windows Hyper-V / native Windows container isolation.
    HyperVIsolation,
    /// macOS `launchd` service manager integration.
    Launchd,
    /// macOS App Sandbox / VM-backed container isolation.
    MacOsAppSandbox,
    /// `FreeBSD` Jails isolation.
    FreeBsdJails,
    /// Rootless unprivileged execution support.
    RootlessExecution,
    /// Native OS process signaling and graceful termination.
    NativeProcessSignals,
    /// Host memory and RSS telemetry probing.
    HardwareMemoryProbe,
}

impl OsCapability {
    /// Canonical capability name.
    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Namespaces => "namespaces",
            Self::CgroupsV2 => "cgroups_v2",
            Self::Seccomp => "seccomp",
            Self::Systemd => "systemd",
            Self::AppArmorOrSelinux => "apparmor_or_selinux",
            Self::WindowsJobObjects => "windows_job_objects",
            Self::WindowsServices => "windows_services",
            Self::HyperVIsolation => "hyperv_isolation",
            Self::Launchd => "launchd",
            Self::MacOsAppSandbox => "macos_app_sandbox",
            Self::FreeBsdJails => "freebsd_jails",
            Self::RootlessExecution => "rootless_execution",
            Self::NativeProcessSignals => "native_process_signals",
            Self::HardwareMemoryProbe => "hardware_memory_probe",
        }
    }
}

impl fmt::Display for OsCapability {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.as_str())
    }
}

/// Availability status of a single [`OsCapability`].
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "status", content = "reason", rename_all = "snake_case")]
pub enum CapabilityStatus {
    /// Capability is supported and currently available on this host.
    Supported,
    /// Capability exists for this OS family, but is not available in the current environment.
    Unavailable(String),
    /// Capability does not exist on this OS family.
    UnsupportedOnOs,
}

impl CapabilityStatus {
    /// Returns `true` if the capability is actively supported.
    #[must_use]
    pub const fn is_supported(&self) -> bool {
        matches!(self, Self::Supported)
    }
}

/// Per-OS capability matrix returned by every [`OsAdapter`].
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct OsCapabilityMatrix {
    /// Operating system this matrix describes.
    pub os: OsFamily,
    /// Map of capability to availability status.
    pub entries: BTreeMap<OsCapability, CapabilityStatus>,
}

impl OsCapabilityMatrix {
    /// Creates an empty matrix for the given OS.
    #[must_use]
    pub fn new(os: OsFamily) -> Self {
        Self {
            os,
            entries: BTreeMap::new(),
        }
    }

    /// Inserts or updates a capability status.
    pub fn set(&mut self, cap: OsCapability, status: CapabilityStatus) {
        self.entries.insert(cap, status);
    }

    /// Queries the status of a capability (defaults to [`CapabilityStatus::UnsupportedOnOs`]).
    #[must_use]
    pub fn status(&self, cap: OsCapability) -> CapabilityStatus {
        self.entries
            .get(&cap)
            .cloned()
            .unwrap_or(CapabilityStatus::UnsupportedOnOs)
    }

    /// Returns `true` if the capability is supported on this host.
    #[must_use]
    pub fn is_supported(&self, cap: OsCapability) -> bool {
        self.status(cap).is_supported()
    }

    /// Verifies that `cap` is supported, returning a clear [`VorqexError::UnsupportedCapability`]
    /// if unavailable or unsupported on the active OS.
    pub fn require(&self, cap: OsCapability) -> Result<()> {
        match self.status(cap) {
            CapabilityStatus::Supported => Ok(()),
            CapabilityStatus::Unavailable(reason) => Err(VorqexError::UnsupportedCapability {
                os: self.os.to_string(),
                capability: cap.to_string(),
                reason,
            }),
            CapabilityStatus::UnsupportedOnOs => Err(VorqexError::UnsupportedCapability {
                os: self.os.to_string(),
                capability: cap.to_string(),
                reason: format!("not applicable on {}", self.os),
            }),
        }
    }
}

/// Hardware resource snapshot returned by an [`OsAdapter`].
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct HardwareSnapshot {
    /// Logical CPU core count.
    pub cpu_cores: usize,
    /// Total physical RAM in MiB, if detectable.
    pub total_ram_mb: Option<u64>,
    /// Currently available RAM in MiB, if detectable.
    pub available_ram_mb: Option<u64>,
    /// Current process resident set size (`VmRSS`) in KiB, if detectable.
    pub process_rss_kb: Option<u64>,
}

/// Common OS abstraction contract implemented by Linux, Windows, macOS, BSD, and Android adapters.
pub trait OsAdapter: Send + Sync {
    /// Operating system family handled by this adapter.
    fn os_family(&self) -> OsFamily;

    /// CPU architecture of the host.
    fn cpu_arch(&self) -> CpuArch {
        CpuArch::current()
    }

    /// Human-readable adapter identifier (e.g., `"linux-native"`, `"windows-native"`).
    fn adapter_name(&self) -> &'static str;

    /// Native service manager name if applicable (e.g., `"systemd"`, `"scm"`, `"launchd"`).
    fn service_manager_name(&self) -> Option<&'static str>;

    /// Default per-user rootless data directory for this OS.
    fn default_data_dir(&self) -> PathBuf;

    /// Returns the live capability matrix for this OS.
    fn capabilities(&self) -> OsCapabilityMatrix;

    /// Probes host CPU, memory, and current process RSS.
    fn probe_hardware(&self) -> HardwareSnapshot;

    /// Probes host security and isolation posture.
    fn probe_security(&self) -> SecurityPosture;
}

/// Returns the native [`OsAdapter`] matching the current host operating system.
#[must_use]
pub fn current_os_adapter() -> Box<dyn OsAdapter> {
    match OsFamily::current() {
        OsFamily::Windows => Box::new(WindowsAdapter),
        OsFamily::MacOs => Box::new(MacOsAdapter),
        OsFamily::FreeBsd => Box::new(BsdAdapter::new(BsdVariant::FreeBsd)),
        OsFamily::OpenBsd => Box::new(BsdAdapter::new(BsdVariant::OpenBsd)),
        OsFamily::NetBsd => Box::new(BsdAdapter::new(BsdVariant::NetBsd)),
        OsFamily::Android => Box::new(AndroidAdapter),
        OsFamily::Linux | OsFamily::Other(_) => Box::new(LinuxAdapter),
    }
}
