//! Specialized platform adapters for Linux, Windows, macOS, BSD, and Android.

use std::fs;
use std::path::{Path, PathBuf};

use crate::diagnostics::{
    SecurityPosture, parse_meminfo_mb, parse_proc_status_euid, read_self_rss_kb,
};
use crate::os::{
    CapabilityStatus, HardwareSnapshot, OsAdapter, OsCapability, OsCapabilityMatrix, OsFamily,
};

fn logical_cpu_cores() -> usize {
    std::thread::available_parallelism().map_or(1, std::num::NonZeroUsize::get)
}

/// Native Linux platform adapter (namespaces, cgroups v2, seccomp, systemd, `AppArmor`/`SELinux`).
#[derive(Debug, Default, Clone, Copy)]
pub struct LinuxAdapter;

impl OsAdapter for LinuxAdapter {
    fn os_family(&self) -> OsFamily {
        OsFamily::Linux
    }

    fn adapter_name(&self) -> &'static str {
        "linux-native"
    }

    fn service_manager_name(&self) -> Option<&'static str> {
        if Path::new("/run/systemd/system").exists() {
            Some("systemd")
        } else {
            None
        }
    }

    fn default_data_dir(&self) -> PathBuf {
        std::env::var_os("XDG_DATA_HOME").map_or_else(
            || PathBuf::from(".vorqex"),
            |base| PathBuf::from(base).join("vorqex"),
        )
    }

    fn capabilities(&self) -> OsCapabilityMatrix {
        let mut m = OsCapabilityMatrix::new(OsFamily::Linux);
        let security = self.probe_security();

        m.set(
            OsCapability::Namespaces,
            if security.user_namespaces_available {
                CapabilityStatus::Supported
            } else {
                CapabilityStatus::Unavailable("unprivileged user namespaces disabled".to_owned())
            },
        );
        m.set(
            OsCapability::CgroupsV2,
            if security.cgroups_v2_available {
                CapabilityStatus::Supported
            } else {
                CapabilityStatus::Unavailable("cgroups v2 unified hierarchy not mounted".to_owned())
            },
        );
        m.set(
            OsCapability::Seccomp,
            if Path::new("/proc/self/status").exists() {
                CapabilityStatus::Supported
            } else {
                CapabilityStatus::Unavailable("/proc not mounted".to_owned())
            },
        );
        m.set(
            OsCapability::Systemd,
            if Path::new("/run/systemd/system").exists() {
                CapabilityStatus::Supported
            } else {
                CapabilityStatus::Unavailable("systemd runtime not active".to_owned())
            },
        );
        m.set(
            OsCapability::AppArmorOrSelinux,
            if Path::new("/sys/kernel/security/apparmor").exists()
                || Path::new("/sys/fs/selinux").exists()
            {
                CapabilityStatus::Supported
            } else {
                CapabilityStatus::Unavailable("neither AppArmor nor SELinux detected".to_owned())
            },
        );
        m.set(OsCapability::RootlessExecution, CapabilityStatus::Supported);
        m.set(
            OsCapability::NativeProcessSignals,
            CapabilityStatus::Supported,
        );
        m.set(
            OsCapability::HardwareMemoryProbe,
            if Path::new("/proc/meminfo").exists() {
                CapabilityStatus::Supported
            } else {
                CapabilityStatus::Unavailable("/proc/meminfo unreadable".to_owned())
            },
        );
        m
    }

    fn probe_hardware(&self) -> HardwareSnapshot {
        let (total_ram_mb, available_ram_mb) =
            fs::read_to_string("/proc/meminfo").map_or((None, None), |s| parse_meminfo_mb(&s));
        HardwareSnapshot {
            cpu_cores: logical_cpu_cores(),
            total_ram_mb,
            available_ram_mb,
            process_rss_kb: read_self_rss_kb(),
        }
    }

    fn probe_security(&self) -> SecurityPosture {
        let effective_uid = fs::read_to_string("/proc/self/status")
            .ok()
            .and_then(|s| parse_proc_status_euid(&s));
        let rootless = effective_uid != Some(0);
        let cgroups_v2_available = Path::new("/sys/fs/cgroup/cgroup.controllers").exists();
        let user_namespaces_available =
            match fs::read_to_string("/proc/sys/kernel/unprivileged_userns_clone") {
                Ok(val) => val.trim() == "1",
                Err(_) => Path::new("/proc/self/ns/user").exists(),
            };

        SecurityPosture {
            rootless,
            effective_uid,
            cgroups_v2_available,
            user_namespaces_available,
        }
    }
}

/// Native Microsoft Windows platform adapter (Job Objects, Windows Services, Hyper-V isolation).
#[derive(Debug, Default, Clone, Copy)]
pub struct WindowsAdapter;

impl OsAdapter for WindowsAdapter {
    fn os_family(&self) -> OsFamily {
        OsFamily::Windows
    }

    fn adapter_name(&self) -> &'static str {
        "windows-native"
    }

    fn service_manager_name(&self) -> Option<&'static str> {
        Some("windows-scm")
    }

    fn default_data_dir(&self) -> PathBuf {
        std::env::var_os("LOCALAPPDATA").map_or_else(
            || PathBuf::from(".vorqex"),
            |base| PathBuf::from(base).join("vorqex"),
        )
    }

    fn capabilities(&self) -> OsCapabilityMatrix {
        let mut m = OsCapabilityMatrix::new(OsFamily::Windows);
        m.set(OsCapability::WindowsJobObjects, CapabilityStatus::Supported);
        m.set(OsCapability::WindowsServices, CapabilityStatus::Supported);
        m.set(
            OsCapability::HyperVIsolation,
            CapabilityStatus::Unavailable("Hyper-V probe requires Windows runtime".to_owned()),
        );
        m.set(OsCapability::RootlessExecution, CapabilityStatus::Supported);
        m.set(
            OsCapability::NativeProcessSignals,
            CapabilityStatus::Supported,
        );
        m.set(
            OsCapability::HardwareMemoryProbe,
            CapabilityStatus::Unavailable("Win32 GlobalMemoryStatusEx bound in Phase 5".to_owned()),
        );
        m
    }

    fn probe_hardware(&self) -> HardwareSnapshot {
        HardwareSnapshot {
            cpu_cores: logical_cpu_cores(),
            total_ram_mb: None,
            available_ram_mb: None,
            process_rss_kb: None,
        }
    }

    fn probe_security(&self) -> SecurityPosture {
        SecurityPosture {
            rootless: true,
            effective_uid: None,
            cgroups_v2_available: false,
            user_namespaces_available: false,
        }
    }
}

/// Native Apple macOS platform adapter (`launchd`, App Sandbox, Intel & Apple Silicon).
#[derive(Debug, Default, Clone, Copy)]
pub struct MacOsAdapter;

impl OsAdapter for MacOsAdapter {
    fn os_family(&self) -> OsFamily {
        OsFamily::MacOs
    }

    fn adapter_name(&self) -> &'static str {
        "macos-native"
    }

    fn service_manager_name(&self) -> Option<&'static str> {
        Some("launchd")
    }

    fn default_data_dir(&self) -> PathBuf {
        std::env::var_os("HOME").map_or_else(
            || PathBuf::from(".vorqex"),
            |home| {
                PathBuf::from(home)
                    .join("Library")
                    .join("Application Support")
                    .join("vorqex")
            },
        )
    }

    fn capabilities(&self) -> OsCapabilityMatrix {
        let mut m = OsCapabilityMatrix::new(OsFamily::MacOs);
        m.set(OsCapability::Launchd, CapabilityStatus::Supported);
        m.set(OsCapability::MacOsAppSandbox, CapabilityStatus::Supported);
        m.set(OsCapability::RootlessExecution, CapabilityStatus::Supported);
        m.set(
            OsCapability::NativeProcessSignals,
            CapabilityStatus::Supported,
        );
        m.set(
            OsCapability::HardwareMemoryProbe,
            CapabilityStatus::Unavailable("sysctl hw.memsize bound in Phase 5".to_owned()),
        );
        m
    }

    fn probe_hardware(&self) -> HardwareSnapshot {
        HardwareSnapshot {
            cpu_cores: logical_cpu_cores(),
            total_ram_mb: None,
            available_ram_mb: None,
            process_rss_kb: None,
        }
    }

    fn probe_security(&self) -> SecurityPosture {
        SecurityPosture {
            rootless: true,
            effective_uid: None,
            cgroups_v2_available: false,
            user_namespaces_available: false,
        }
    }
}

/// BSD operating system variant.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum BsdVariant {
    /// `FreeBSD` (supports Jails).
    FreeBsd,
    /// `OpenBSD`.
    OpenBsd,
    /// `NetBSD`.
    NetBsd,
}

/// Native BSD platform adapter (`FreeBSD`, `OpenBSD`, `NetBSD`).
#[derive(Debug, Clone, Copy)]
pub struct BsdAdapter {
    variant: BsdVariant,
}

impl BsdAdapter {
    /// Creates a BSD adapter for the specified variant.
    #[must_use]
    pub const fn new(variant: BsdVariant) -> Self {
        Self { variant }
    }
}

impl OsAdapter for BsdAdapter {
    fn os_family(&self) -> OsFamily {
        match self.variant {
            BsdVariant::FreeBsd => OsFamily::FreeBsd,
            BsdVariant::OpenBsd => OsFamily::OpenBsd,
            BsdVariant::NetBsd => OsFamily::NetBsd,
        }
    }

    fn adapter_name(&self) -> &'static str {
        match self.variant {
            BsdVariant::FreeBsd => "freebsd-native",
            BsdVariant::OpenBsd => "openbsd-native",
            BsdVariant::NetBsd => "netbsd-native",
        }
    }

    fn service_manager_name(&self) -> Option<&'static str> {
        Some("rc.d")
    }

    fn default_data_dir(&self) -> PathBuf {
        PathBuf::from(".vorqex")
    }

    fn capabilities(&self) -> OsCapabilityMatrix {
        let mut m = OsCapabilityMatrix::new(self.os_family());
        if self.variant == BsdVariant::FreeBsd {
            m.set(OsCapability::FreeBsdJails, CapabilityStatus::Supported);
        }
        m.set(OsCapability::RootlessExecution, CapabilityStatus::Supported);
        m.set(
            OsCapability::NativeProcessSignals,
            CapabilityStatus::Supported,
        );
        m
    }

    fn probe_hardware(&self) -> HardwareSnapshot {
        HardwareSnapshot {
            cpu_cores: logical_cpu_cores(),
            total_ram_mb: None,
            available_ram_mb: None,
            process_rss_kb: None,
        }
    }

    fn probe_security(&self) -> SecurityPosture {
        SecurityPosture {
            rootless: true,
            effective_uid: None,
            cgroups_v2_available: false,
            user_namespaces_available: false,
        }
    }
}

/// Android platform adapter (sandbox-compatible process execution under platform restrictions).
#[derive(Debug, Default, Clone, Copy)]
pub struct AndroidAdapter;

impl OsAdapter for AndroidAdapter {
    fn os_family(&self) -> OsFamily {
        OsFamily::Android
    }

    fn adapter_name(&self) -> &'static str {
        "android-sandbox"
    }

    fn service_manager_name(&self) -> Option<&'static str> {
        None
    }

    fn default_data_dir(&self) -> PathBuf {
        PathBuf::from(".vorqex")
    }

    fn capabilities(&self) -> OsCapabilityMatrix {
        let mut m = OsCapabilityMatrix::new(OsFamily::Android);
        m.set(OsCapability::RootlessExecution, CapabilityStatus::Supported);
        m.set(
            OsCapability::NativeProcessSignals,
            CapabilityStatus::Supported,
        );
        m.set(
            OsCapability::Namespaces,
            CapabilityStatus::Unavailable("restricted by Android SELinux app sandbox".to_owned()),
        );
        m
    }

    fn probe_hardware(&self) -> HardwareSnapshot {
        let (total_ram_mb, available_ram_mb) =
            fs::read_to_string("/proc/meminfo").map_or((None, None), |s| parse_meminfo_mb(&s));
        HardwareSnapshot {
            cpu_cores: logical_cpu_cores(),
            total_ram_mb,
            available_ram_mb,
            process_rss_kb: read_self_rss_kb(),
        }
    }

    fn probe_security(&self) -> SecurityPosture {
        SecurityPosture {
            rootless: true,
            effective_uid: None,
            cgroups_v2_available: false,
            user_namespaces_available: false,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::error::VorqexError;

    #[test]
    fn windows_adapter_reports_native_capabilities_and_rejects_linux_namespaces() {
        let adapter = WindowsAdapter;
        let matrix = adapter.capabilities();
        assert!(matrix.is_supported(OsCapability::WindowsJobObjects));
        assert!(matrix.is_supported(OsCapability::WindowsServices));
        let err = matrix
            .require(OsCapability::Namespaces)
            .expect_err("namespaces must be unsupported on Windows");
        assert!(matches!(err, VorqexError::UnsupportedCapability { .. }));
    }

    #[test]
    fn macos_and_bsd_and_android_adapters_expose_accurate_matrices() {
        let mac = MacOsAdapter.capabilities();
        assert!(mac.is_supported(OsCapability::Launchd));
        assert!(mac.require(OsCapability::CgroupsV2).is_err());

        let fbsd = BsdAdapter::new(BsdVariant::FreeBsd).capabilities();
        assert!(fbsd.is_supported(OsCapability::FreeBsdJails));

        let obsd = BsdAdapter::new(BsdVariant::OpenBsd).capabilities();
        assert!(!obsd.is_supported(OsCapability::FreeBsdJails));

        let android = AndroidAdapter.capabilities();
        assert!(android.is_supported(OsCapability::RootlessExecution));
        assert!(android.require(OsCapability::Namespaces).is_err());
    }
}
