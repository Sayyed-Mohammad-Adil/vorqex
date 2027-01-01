//! Common [`RuntimeAdapter`] interface shared across all VORQEX language ecosystems.

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};

use crate::error::{Result, RuntimeError};
use crate::probe::{find_in_path, probe_version};

/// High-level runtime ecosystem classification matching Section 3 of the Master Spec.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum RuntimeEcosystem {
    /// Native compiled languages (C, C++, Assembly, Rust, Go, Objective-C).
    Native,
    /// .NET ecosystem (C#, F#, VB.NET, ASP.NET Core).
    DotNet,
    /// JVM ecosystem (Java, Kotlin, Scala, Groovy, Clojure).
    Jvm,
    /// Scripting languages (JS/TS, Python, PHP, Ruby, Lua, Perl, R, Julia, Haskell, OCaml).
    Scripting,
    /// Additional runtimes (Swift, Dart, Elixir, Erlang).
    Additional,
    /// WebAssembly / WASI.
    Wasm,
    /// User-supplied or plugin-registered custom runtime.
    Custom,
}

/// Availability status returned by lazy on-demand runtime probing.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "status", rename_all = "snake_case")]
pub enum RuntimeAvailability {
    /// Runtime toolchain/binary is installed and ready on this host.
    Installed {
        /// Resolved executable path.
        binary_path: PathBuf,
        /// Detected version string if reported.
        version: Option<String>,
    },
    /// Runtime is not currently installed on this host.
    NotInstalled {
        /// Actionable installation guidance.
        install_hint: String,
    },
    /// Runtime is unsupported or disabled on this host.
    Unavailable {
        /// Explanation.
        reason: String,
    },
}

impl RuntimeAvailability {
    /// Returns `true` if the runtime is installed and ready.
    #[must_use]
    pub const fn is_installed(&self) -> bool {
        matches!(self, Self::Installed { .. })
    }
}

/// Static metadata describing a registered runtime adapter.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct RuntimeDescriptor {
    /// Canonical runtime ID (e.g., `"native"`, `"rust"`, `"nodejs"`, `"dotnet"`, `"jvm"`).
    pub id: String,
    /// Human-readable display name.
    pub display_name: String,
    /// Language ecosystem category.
    pub ecosystem: RuntimeEcosystem,
    /// Project marker files used for `"auto"` language detection.
    pub markers: Vec<String>,
    /// Binary names probed on `PATH` when checking availability.
    pub probe_binaries: Vec<String>,
    /// Installation hint shown when the runtime is not installed.
    pub install_hint: String,
}

/// Concrete execution plan produced by a [`RuntimeAdapter`] for [`vorqex_process_engine::ProcessEngine`].
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RuntimeLaunchPlan {
    /// Executable program to spawn.
    pub program: String,
    /// Arguments passed to `program`.
    pub args: Vec<String>,
    /// Explicit environment variables required by the runtime.
    pub env: BTreeMap<String, String>,
    /// Working directory for execution.
    pub working_dir: PathBuf,
}

/// Common runtime adapter interface implemented by all language ecosystems (Phases 7–12).
pub trait RuntimeAdapter: Send + Sync {
    /// Returns static descriptor metadata for this runtime.
    fn descriptor(&self) -> &RuntimeDescriptor;

    /// Returns `true` if `project_dir` contains markers matching this runtime.
    fn detect_project(&self, project_dir: &Path) -> bool {
        self.descriptor()
            .markers
            .iter()
            .any(|marker| project_dir.join(marker).exists())
    }

    /// Lazily probes whether this runtime is installed on the host.
    fn probe_availability(&self) -> RuntimeAvailability {
        let desc = self.descriptor();
        for bin in &desc.probe_binaries {
            if let Some(path) = find_in_path(bin) {
                let version = probe_version(&path, &["--version"]);
                return RuntimeAvailability::Installed {
                    binary_path: path,
                    version,
                };
            }
        }
        RuntimeAvailability::NotInstalled {
            install_hint: desc.install_hint.clone(),
        }
    }

    /// Builds a [`RuntimeLaunchPlan`] to execute the application in `project_dir`.
    fn prepare_launch(
        &self,
        project_dir: &Path,
        entrypoint: Option<&str>,
        args: &[String],
    ) -> Result<RuntimeLaunchPlan>;
}

/// Built-in adapter for direct native OS executables and scripts (`runtime = "native"`).
pub struct NativeBinaryAdapter {
    descriptor: RuntimeDescriptor,
}

impl Default for NativeBinaryAdapter {
    fn default() -> Self {
        Self::new()
    }
}

impl NativeBinaryAdapter {
    /// Creates the built-in native executable adapter.
    #[must_use]
    pub fn new() -> Self {
        Self {
            descriptor: RuntimeDescriptor {
                id: "native".to_owned(),
                display_name: "Native OS Executable".to_owned(),
                ecosystem: RuntimeEcosystem::Native,
                markers: vec!["Makefile".to_owned()],
                probe_binaries: Vec::new(),
                install_hint: "Built into the host operating system".to_owned(),
            },
        }
    }
}

impl RuntimeAdapter for NativeBinaryAdapter {
    fn descriptor(&self) -> &RuntimeDescriptor {
        &self.descriptor
    }

    fn probe_availability(&self) -> RuntimeAvailability {
        RuntimeAvailability::Installed {
            binary_path: PathBuf::from(std::env::consts::OS),
            version: Some(format!("{}/{}", std::env::consts::OS, std::env::consts::ARCH)),
        }
    }

    fn prepare_launch(
        &self,
        project_dir: &Path,
        entrypoint: Option<&str>,
        args: &[String],
    ) -> Result<RuntimeLaunchPlan> {
        let entry = entrypoint.ok_or_else(|| RuntimeError::LaunchPlanFailed {
            runtime: "native".to_owned(),
            reason: "an explicit binary entrypoint path is required for native runtime".to_owned(),
        })?;

        let candidate = Path::new(entry);
        let program_path = if candidate.is_absolute() {
            candidate.to_path_buf()
        } else {
            project_dir.join(candidate)
        };

        Ok(RuntimeLaunchPlan {
            program: program_path.to_string_lossy().into_owned(),
            args: args.to_vec(),
            env: BTreeMap::new(),
            working_dir: project_dir.to_path_buf(),
        })
    }
}
