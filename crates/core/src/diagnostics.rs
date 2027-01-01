//! Host hardware, Linux isolation readiness, and project runtime diagnostics.
//!
//! Uses direct `/proc` and `/sys` filesystem reads on Linux so diagnostics add
//! zero heavyweight dependencies and minimal memory overhead.

use std::fs;
use std::path::Path;

use serde::{Deserialize, Serialize};

use crate::mode::OperatingMode;

/// Security and isolation readiness snapshot of the host environment.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SecurityPosture {
    /// Whether the current process is running rootless (effective UID != 0).
    pub rootless: bool,
    /// Effective user ID if readable on this platform.
    pub effective_uid: Option<u32>,
    /// Whether cgroups v2 unified hierarchy is mounted and readable.
    pub cgroups_v2_available: bool,
    /// Whether user namespaces appear available for rootless isolation.
    pub user_namespaces_available: bool,
}

/// Snapshot of host hardware and platform capabilities.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SystemProfile {
    /// Operating system identifier (e.g., `linux`, `macos`, `windows`).
    pub os: String,
    /// CPU architecture (e.g., `x86_64`, `aarch64`).
    pub arch: String,
    /// Number of logical CPU cores available.
    pub cpu_cores: usize,
    /// Total physical RAM in MiB, if detectable.
    pub total_ram_mb: Option<u64>,
    /// Currently available RAM in MiB, if detectable.
    pub available_ram_mb: Option<u64>,
    /// Current process resident set size (`VmRSS`) in KiB, if detectable.
    pub process_rss_kb: Option<u64>,
    /// Recommended VORQEX operating mode based on detected RAM.
    pub recommended_mode: OperatingMode,
    /// Host security and isolation readiness.
    pub security: SecurityPosture,
}

/// A programming language / runtime detected in a project directory.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct DetectedRuntime {
    /// Canonical runtime identifier (e.g., `rust`, `nodejs`, `python`, `go`, `dotnet`, `jvm`).
    pub runtime: String,
    /// Marker file that triggered detection (e.g., `Cargo.toml`).
    pub marker: String,
}

impl SystemProfile {
    /// Probes the local host to construct a [`SystemProfile`].
    #[must_use]
    pub fn detect() -> Self {
        let cpu_cores =
            std::thread::available_parallelism().map_or(1, std::num::NonZeroUsize::get);

        let (total_ram_mb, available_ram_mb) = read_meminfo_mb();
        let process_rss_kb = read_self_rss_kb();
        let recommended_mode =
            total_ram_mb.map_or(OperatingMode::Lite, OperatingMode::recommended_for_ram_mb);
        let security = detect_security_posture();

        Self {
            os: std::env::consts::OS.to_owned(),
            arch: std::env::consts::ARCH.to_owned(),
            cpu_cores,
            total_ram_mb,
            available_ram_mb,
            process_rss_kb,
            recommended_mode,
            security,
        }
    }
}

/// Parses `MemTotal` and `MemAvailable` (in MiB) from Linux `/proc/meminfo` content.
#[must_use]
pub fn parse_meminfo_mb(content: &str) -> (Option<u64>, Option<u64>) {
    let mut total_kb = None;
    let mut avail_kb = None;

    for line in content.lines() {
        if let Some(rest) = line.strip_prefix("MemTotal:") {
            total_kb = parse_kb_field(rest);
        } else if let Some(rest) = line.strip_prefix("MemAvailable:") {
            avail_kb = parse_kb_field(rest);
        }
    }

    (total_kb.map(|kb| kb / 1024), avail_kb.map(|kb| kb / 1024))
}

/// Parses `VmRSS` (in KiB) from Linux `/proc/self/status` content.
#[must_use]
pub fn parse_proc_status_rss_kb(content: &str) -> Option<u64> {
    for line in content.lines() {
        if let Some(rest) = line.strip_prefix("VmRSS:") {
            return parse_kb_field(rest);
        }
    }
    None
}

/// Parses effective UID (second column of `Uid:` line) from Linux `/proc/self/status`.
#[must_use]
pub fn parse_proc_status_euid(content: &str) -> Option<u32> {
    for line in content.lines() {
        if let Some(rest) = line.strip_prefix("Uid:") {
            let mut parts = rest.split_whitespace();
            let _real = parts.next()?;
            let effective = parts.next()?;
            return effective.parse::<u32>().ok();
        }
    }
    None
}

fn parse_kb_field(field: &str) -> Option<u64> {
    field.split_whitespace().next()?.parse::<u64>().ok()
}

fn read_meminfo_mb() -> (Option<u64>, Option<u64>) {
    fs::read_to_string("/proc/meminfo").map_or((None, None), |s| parse_meminfo_mb(&s))
}

/// Reads the current process resident set size (`VmRSS`) in KiB on Linux.
#[must_use]
pub fn read_self_rss_kb() -> Option<u64> {
    let status = fs::read_to_string("/proc/self/status").ok()?;
    parse_proc_status_rss_kb(&status)
}

fn detect_security_posture() -> SecurityPosture {
    let effective_uid = fs::read_to_string("/proc/self/status")
        .ok()
        .and_then(|s| parse_proc_status_euid(&s));

    // Default to true when UID cannot be determined on non-Linux hosts so we do not falsely claim root.
    let rootless = effective_uid != Some(0);

    let cgroups_v2_available = Path::new("/sys/fs/cgroup/cgroup.controllers").exists();

    let user_namespaces_available =
        match fs::read_to_string("/proc/sys/kernel/unprivileged_userns_clone") {
            Ok(val) => val.trim() == "1",
            // On modern kernels without the Debian sysctl, check if user namespace exists.
            Err(_) => Path::new("/proc/self/ns/user").exists(),
        };

    SecurityPosture {
        rootless,
        effective_uid,
        cgroups_v2_available,
        user_namespaces_available,
    }
}

/// Detects project runtimes present in `dir` by inspecting well-known ecosystem markers.
#[must_use]
pub fn detect_project_languages(dir: &Path) -> Vec<DetectedRuntime> {
    const MARKERS: &[(&str, &str)] = &[
        ("Cargo.toml", "rust"),
        ("go.mod", "go"),
        ("package.json", "nodejs"),
        ("deno.json", "deno"),
        ("bun.lockb", "bun"),
        ("pyproject.toml", "python"),
        ("requirements.txt", "python"),
        ("pom.xml", "jvm"),
        ("build.gradle", "jvm"),
        ("build.gradle.kts", "jvm"),
        ("composer.json", "php"),
        ("Gemfile", "ruby"),
        ("mix.exs", "elixir"),
        ("Package.swift", "swift"),
        ("pubspec.yaml", "dart"),
        ("CMakeLists.txt", "c-cpp"),
        ("Makefile", "native"),
    ];

    let mut found = Vec::new();
    let mut seen_runtimes = Vec::new();

    for &(marker, runtime) in MARKERS {
        if dir.join(marker).exists() && !seen_runtimes.contains(&runtime) {
            seen_runtimes.push(runtime);
            found.push(DetectedRuntime {
                runtime: runtime.to_owned(),
                marker: marker.to_owned(),
            });
        }
    }

    // Check for .NET project files (*.csproj, *.fsproj, *.vbproj, *.sln)
    if let Ok(entries) = fs::read_dir(dir) {
        for entry in entries.flatten() {
            let file_name = entry.file_name();
            let name = file_name.to_string_lossy();
            if (name.ends_with(".csproj")
                || name.ends_with(".fsproj")
                || name.ends_with(".vbproj")
                || name.ends_with(".sln"))
                && !seen_runtimes.contains(&"dotnet")
            {
                seen_runtimes.push("dotnet");
                found.push(DetectedRuntime {
                    runtime: "dotnet".to_owned(),
                    marker: name.into_owned(),
                });
            }
        }
    }

    found
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_linux_meminfo() {
        let sample = "\
MemTotal:       16384000 kB
MemFree:         2048000 kB
MemAvailable:    8192000 kB
";
        let (total, avail) = parse_meminfo_mb(sample);
        assert_eq!(total, Some(16000));
        assert_eq!(avail, Some(8000));
    }

    #[test]
    fn parses_proc_status_fields() {
        let sample = "\
Name:\tvorqex-agent
Uid:\t1000\t1000\t1000\t1000
VmRSS:\t   12480 kB
";
        assert_eq!(parse_proc_status_rss_kb(sample), Some(12480));
        assert_eq!(parse_proc_status_euid(sample), Some(1000));
    }

    #[test]
    fn detects_project_markers_in_temp_dir() {
        let dir = std::env::temp_dir().join(format!("vorqex_detect_test_{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).expect("create temp dir");
        fs::write(dir.join("Cargo.toml"), "[package]\nname = \"demo\"\n").expect("write Cargo.toml");
        fs::write(dir.join("App.csproj"), "<Project />").expect("write csproj");

        let detected = detect_project_languages(&dir);
        let runtimes: Vec<&str> = detected.iter().map(|d| d.runtime.as_str()).collect();
        assert!(runtimes.contains(&"rust"));
        assert!(runtimes.contains(&"dotnet"));

        let _ = fs::remove_dir_all(&dir);
    }
}
