//! WebAssembly & WASI execution runtime adapter (`vorqex_runtime::wasm`).

use std::collections::BTreeMap;
use std::fs;
use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};
use vorqex_runtime_manager::{
    Result as RuntimeResult, RuntimeAdapter, RuntimeDescriptor, RuntimeEcosystem, RuntimeError,
    RuntimeLaunchPlan, find_in_path,
};

/// Verified WebAssembly binary module metadata.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct WasmModuleInfo {
    /// Path to the `.wasm` file.
    pub path: PathBuf,
    /// WebAssembly binary format version (standard = 1).
    pub wasm_version: u32,
    /// File size in bytes.
    pub size_bytes: u64,
}

/// Validates that `path` is a structurally valid WebAssembly binary (`\0asm` magic + version 1).
pub fn validate_wasm_module(path: &Path) -> RuntimeResult<WasmModuleInfo> {
    let bytes = fs::read(path).map_err(|e| RuntimeError::LaunchPlanFailed {
        runtime: "wasm".to_owned(),
        reason: format!("failed to read {}: {e}", path.display()),
    })?;

    if bytes.len() < 8 || !bytes.starts_with(b"\0asm") {
        return Err(RuntimeError::LaunchPlanFailed {
            runtime: "wasm".to_owned(),
            reason: format!(
                "{} is not a valid WebAssembly binary (missing \\0asm magic header)",
                path.display()
            ),
        });
    }

    let wasm_version = u32::from_le_bytes([bytes[4], bytes[5], bytes[6], bytes[7]]);
    if wasm_version != 1 {
        return Err(RuntimeError::LaunchPlanFailed {
            runtime: "wasm".to_owned(),
            reason: format!("unsupported WebAssembly version {wasm_version} (expected 1)"),
        });
    }

    Ok(WasmModuleInfo {
        path: path.to_path_buf(),
        wasm_version,
        size_bytes: u64::try_from(bytes.len()).unwrap_or(u64::MAX),
    })
}

/// WebAssembly / WASI [`RuntimeAdapter`] supporting `wasmtime`, `wasmer`, `wazero`, and `wasm3`.
pub struct WasmRuntimeAdapter {
    descriptor: RuntimeDescriptor,
}

impl Default for WasmRuntimeAdapter {
    fn default() -> Self {
        Self::new()
    }
}

impl WasmRuntimeAdapter {
    /// Creates a new [`WasmRuntimeAdapter`].
    #[must_use]
    pub fn new() -> Self {
        Self {
            descriptor: RuntimeDescriptor {
                id: "wasm".to_owned(),
                display_name: "WebAssembly / WASI (wasmtime / wasmer / wazero)".to_owned(),
                ecosystem: RuntimeEcosystem::Wasm,
                markers: Vec::new(),
                probe_binaries: vec![
                    "wasmtime".to_owned(),
                    "wasmer".to_owned(),
                    "wazero".to_owned(),
                    "wasm3".to_owned(),
                ],
                install_hint: "install wasmtime (https://wasmtime.dev) or wasmer (https://wasmer.io)"
                    .to_owned(),
            },
        }
    }

    /// Validates the `.wasm` module and builds a sandboxed WASI launch plan for `engine_bin`.
    pub fn build_launch_plan(
        &self,
        engine_name: &str,
        engine_bin: &str,
        project_dir: &Path,
        entrypoint: Option<&str>,
        args: &[String],
    ) -> RuntimeResult<RuntimeLaunchPlan> {
        let wasm_path = if let Some(entry) = entrypoint {
            let p = Path::new(entry);
            if p.is_absolute() {
                p.to_path_buf()
            } else {
                project_dir.join(p)
            }
        } else {
            find_wasm_in_dir(project_dir).ok_or_else(|| RuntimeError::LaunchPlanFailed {
                runtime: "wasm".to_owned(),
                reason: format!("no .wasm module found in {}", project_dir.display()),
            })?
        };

        // Pre-validate WebAssembly header before building the launch plan
        let _ = validate_wasm_module(&wasm_path)?;
        let wasm_str = wasm_path.to_string_lossy().into_owned();

        let mut full_args = match engine_name {
            "wasmtime" => vec!["run".to_owned(), "--dir=.".to_owned(), wasm_str],
            "wasmer" => {
                let mut v = vec!["run".to_owned(), "--dir=.".to_owned(), wasm_str];
                if !args.is_empty() {
                    v.push("--".to_owned());
                }
                v
            }
            "wazero" => vec!["run".to_owned(), "-mount=.:/".to_owned(), wasm_str],
            _ => vec![wasm_str],
        };
        full_args.extend(args.iter().cloned());

        Ok(RuntimeLaunchPlan {
            program: engine_bin.to_owned(),
            args: full_args,
            env: BTreeMap::new(),
            working_dir: project_dir.to_path_buf(),
        })
    }
}

impl RuntimeAdapter for WasmRuntimeAdapter {
    fn descriptor(&self) -> &RuntimeDescriptor {
        &self.descriptor
    }

    fn detect_project(&self, project_dir: &Path) -> bool {
        find_wasm_in_dir(project_dir).is_some()
    }

    fn prepare_launch(
        &self,
        project_dir: &Path,
        entrypoint: Option<&str>,
        args: &[String],
    ) -> RuntimeResult<RuntimeLaunchPlan> {
        for engine in &self.descriptor.probe_binaries {
            if let Some(path) = find_in_path(engine) {
                return self.build_launch_plan(
                    engine,
                    &path.to_string_lossy(),
                    project_dir,
                    entrypoint,
                    args,
                );
            }
        }
        Err(RuntimeError::NotInstalled {
            runtime: "wasm".to_owned(),
            install_hint: self.descriptor.install_hint.clone(),
        })
    }
}

fn find_wasm_in_dir(dir: &Path) -> Option<PathBuf> {
    let entries = fs::read_dir(dir).ok()?;
    for entry in entries.flatten() {
        let path = entry.path();
        if path.is_file()
            && path
                .extension()
                .is_some_and(|e| e.eq_ignore_ascii_case("wasm"))
        {
            return Some(path);
        }
    }
    None
}
