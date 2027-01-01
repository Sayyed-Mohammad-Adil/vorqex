//! [`RuntimeAdapter`] implementations for Native ecosystems (Rust, Go, C/C++, Assembly, Objective-C).

use std::collections::BTreeMap;
use std::path::Path;
use std::sync::Arc;

use vorqex_runtime_manager::{
    Result as RuntimeResult, RuntimeAdapter, RuntimeAvailability, RuntimeDescriptor,
    RuntimeEcosystem, RuntimeError, RuntimeLaunchPlan, RuntimeRegistry, find_in_path,
    probe_version,
};

/// Rust (`cargo` / `rustc`) runtime adapter.
pub struct RustRuntimeAdapter {
    descriptor: RuntimeDescriptor,
}

impl Default for RustRuntimeAdapter {
    fn default() -> Self {
        Self::new()
    }
}

impl RustRuntimeAdapter {
    /// Creates a new [`RustRuntimeAdapter`].
    #[must_use]
    pub fn new() -> Self {
        Self {
            descriptor: RuntimeDescriptor {
                id: "rust".to_owned(),
                display_name: "Rust (Cargo / rustc)".to_owned(),
                ecosystem: RuntimeEcosystem::Native,
                markers: vec!["Cargo.toml".to_owned()],
                probe_binaries: vec!["cargo".to_owned(), "rustc".to_owned()],
                install_hint: "install Rust via https://rustup.rs".to_owned(),
            },
        }
    }
}

impl RuntimeAdapter for RustRuntimeAdapter {
    fn descriptor(&self) -> &RuntimeDescriptor {
        &self.descriptor
    }

    fn prepare_launch(
        &self,
        project_dir: &Path,
        entrypoint: Option<&str>,
        args: &[String],
    ) -> RuntimeResult<RuntimeLaunchPlan> {
        if let Some(bin) = entrypoint {
            let path = project_dir.join(bin);
            return Ok(RuntimeLaunchPlan {
                program: path.to_string_lossy().into_owned(),
                args: args.to_vec(),
                env: BTreeMap::new(),
                working_dir: project_dir.to_path_buf(),
            });
        }
        let cargo = find_in_path("cargo").ok_or_else(|| RuntimeError::NotInstalled {
            runtime: "rust".to_owned(),
            install_hint: self.descriptor.install_hint.clone(),
        })?;
        let mut full_args = vec!["run".to_owned(), "--release".to_owned()];
        if !args.is_empty() {
            full_args.push("--".to_owned());
            full_args.extend(args.iter().cloned());
        }
        Ok(RuntimeLaunchPlan {
            program: cargo.to_string_lossy().into_owned(),
            args: full_args,
            env: BTreeMap::new(),
            working_dir: project_dir.to_path_buf(),
        })
    }
}

/// Go toolchain runtime adapter.
pub struct GoRuntimeAdapter {
    descriptor: RuntimeDescriptor,
}

impl Default for GoRuntimeAdapter {
    fn default() -> Self {
        Self::new()
    }
}

impl GoRuntimeAdapter {
    /// Creates a new [`GoRuntimeAdapter`].
    #[must_use]
    pub fn new() -> Self {
        Self {
            descriptor: RuntimeDescriptor {
                id: "go".to_owned(),
                display_name: "Go Toolchain".to_owned(),
                ecosystem: RuntimeEcosystem::Native,
                markers: vec!["go.mod".to_owned()],
                probe_binaries: vec!["go".to_owned()],
                install_hint: "install Go via https://go.dev/dl".to_owned(),
            },
        }
    }
}

impl RuntimeAdapter for GoRuntimeAdapter {
    fn descriptor(&self) -> &RuntimeDescriptor {
        &self.descriptor
    }

    fn probe_availability(&self) -> RuntimeAvailability {
        if let Some(path) = find_in_path("go") {
            let version = probe_version(&path, &["version"]);
            RuntimeAvailability::Installed {
                binary_path: path,
                version,
            }
        } else {
            RuntimeAvailability::NotInstalled {
                install_hint: self.descriptor.install_hint.clone(),
            }
        }
    }

    fn prepare_launch(
        &self,
        project_dir: &Path,
        entrypoint: Option<&str>,
        args: &[String],
    ) -> RuntimeResult<RuntimeLaunchPlan> {
        let go_bin = find_in_path("go").ok_or_else(|| RuntimeError::NotInstalled {
            runtime: "go".to_owned(),
            install_hint: self.descriptor.install_hint.clone(),
        })?;
        let target = entrypoint.unwrap_or(".");
        let mut full_args = vec!["run".to_owned(), target.to_owned()];
        full_args.extend(args.iter().cloned());
        Ok(RuntimeLaunchPlan {
            program: go_bin.to_string_lossy().into_owned(),
            args: full_args,
            env: BTreeMap::new(),
            working_dir: project_dir.to_path_buf(),
        })
    }
}

/// C / C++ (GCC / Clang) runtime adapter.
pub struct CCppRuntimeAdapter {
    descriptor: RuntimeDescriptor,
}

impl Default for CCppRuntimeAdapter {
    fn default() -> Self {
        Self::new()
    }
}

impl CCppRuntimeAdapter {
    /// Creates a new [`CCppRuntimeAdapter`].
    #[must_use]
    pub fn new() -> Self {
        Self {
            descriptor: RuntimeDescriptor {
                id: "c-cpp".to_owned(),
                display_name: "C / C++ (GCC / Clang)".to_owned(),
                ecosystem: RuntimeEcosystem::Native,
                markers: vec!["CMakeLists.txt".to_owned()],
                probe_binaries: vec![
                    "gcc".to_owned(),
                    "clang".to_owned(),
                    "g++".to_owned(),
                    "clang++".to_owned(),
                ],
                install_hint: "install gcc or clang via your OS package manager".to_owned(),
            },
        }
    }
}

impl RuntimeAdapter for CCppRuntimeAdapter {
    fn descriptor(&self) -> &RuntimeDescriptor {
        &self.descriptor
    }

    fn prepare_launch(
        &self,
        project_dir: &Path,
        entrypoint: Option<&str>,
        args: &[String],
    ) -> RuntimeResult<RuntimeLaunchPlan> {
        let bin = entrypoint.ok_or_else(|| RuntimeError::LaunchPlanFailed {
            runtime: "c-cpp".to_owned(),
            reason: "compiled binary entrypoint path required".to_owned(),
        })?;
        Ok(RuntimeLaunchPlan {
            program: project_dir.join(bin).to_string_lossy().into_owned(),
            args: args.to_vec(),
            env: BTreeMap::new(),
            working_dir: project_dir.to_path_buf(),
        })
    }
}

/// Assembly (NASM / GAS) runtime adapter.
pub struct AssemblyRuntimeAdapter {
    descriptor: RuntimeDescriptor,
}

impl Default for AssemblyRuntimeAdapter {
    fn default() -> Self {
        Self::new()
    }
}

impl AssemblyRuntimeAdapter {
    /// Creates a new [`AssemblyRuntimeAdapter`].
    #[must_use]
    pub fn new() -> Self {
        Self {
            descriptor: RuntimeDescriptor {
                id: "assembly".to_owned(),
                display_name: "Assembly (NASM / GAS)".to_owned(),
                ecosystem: RuntimeEcosystem::Native,
                markers: vec![],
                probe_binaries: vec!["nasm".to_owned(), "as".to_owned()],
                install_hint: "install nasm or binutils (gas)".to_owned(),
            },
        }
    }
}

impl RuntimeAdapter for AssemblyRuntimeAdapter {
    fn descriptor(&self) -> &RuntimeDescriptor {
        &self.descriptor
    }

    fn prepare_launch(
        &self,
        project_dir: &Path,
        entrypoint: Option<&str>,
        args: &[String],
    ) -> RuntimeResult<RuntimeLaunchPlan> {
        let bin = entrypoint.ok_or_else(|| RuntimeError::LaunchPlanFailed {
            runtime: "assembly".to_owned(),
            reason: "assembled binary entrypoint path required".to_owned(),
        })?;
        Ok(RuntimeLaunchPlan {
            program: project_dir.join(bin).to_string_lossy().into_owned(),
            args: args.to_vec(),
            env: BTreeMap::new(),
            working_dir: project_dir.to_path_buf(),
        })
    }
}

/// Objective-C (Clang) runtime adapter.
pub struct ObjectiveCRuntimeAdapter {
    descriptor: RuntimeDescriptor,
}

impl Default for ObjectiveCRuntimeAdapter {
    fn default() -> Self {
        Self::new()
    }
}

impl ObjectiveCRuntimeAdapter {
    /// Creates a new [`ObjectiveCRuntimeAdapter`].
    #[must_use]
    pub fn new() -> Self {
        Self {
            descriptor: RuntimeDescriptor {
                id: "objc".to_owned(),
                display_name: "Objective-C (Clang)".to_owned(),
                ecosystem: RuntimeEcosystem::Native,
                markers: vec![],
                probe_binaries: vec!["clang".to_owned()],
                install_hint: "install clang with Objective-C runtime".to_owned(),
            },
        }
    }
}

impl RuntimeAdapter for ObjectiveCRuntimeAdapter {
    fn descriptor(&self) -> &RuntimeDescriptor {
        &self.descriptor
    }

    fn prepare_launch(
        &self,
        project_dir: &Path,
        entrypoint: Option<&str>,
        args: &[String],
    ) -> RuntimeResult<RuntimeLaunchPlan> {
        let bin = entrypoint.ok_or_else(|| RuntimeError::LaunchPlanFailed {
            runtime: "objc".to_owned(),
            reason: "compiled Objective-C binary entrypoint path required".to_owned(),
        })?;
        Ok(RuntimeLaunchPlan {
            program: project_dir.join(bin).to_string_lossy().into_owned(),
            args: args.to_vec(),
            env: BTreeMap::new(),
            working_dir: project_dir.to_path_buf(),
        })
    }
}

/// Registers all native language [`RuntimeAdapter`]s (Rust, Go, C/C++, Assembly, Objective-C)
/// into `registry` lazily.
pub fn register_native_adapters(registry: &RuntimeRegistry) {
    let _ = registry.register(Arc::new(RustRuntimeAdapter::new()));
    let _ = registry.register(Arc::new(GoRuntimeAdapter::new()));
    let _ = registry.register(Arc::new(CCppRuntimeAdapter::new()));
    let _ = registry.register(Arc::new(AssemblyRuntimeAdapter::new()));
    let _ = registry.register(Arc::new(ObjectiveCRuntimeAdapter::new()));
}
