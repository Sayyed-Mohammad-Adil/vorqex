//! Additional runtime adapters: Swift, Dart, Elixir, and Erlang.

use std::collections::BTreeMap;
use std::path::Path;
use std::sync::Arc;

use vorqex_runtime_manager::{
    Result as RuntimeResult, RuntimeAdapter, RuntimeAvailability, RuntimeDescriptor,
    RuntimeEcosystem, RuntimeError, RuntimeLaunchPlan, RuntimeRegistry, find_in_path,
    probe_version,
};

struct AdditionalSpec {
    id: &'static str,
    display_name: &'static str,
    markers: &'static [&'static str],
    probe_binaries: &'static [&'static str],
    version_args: &'static [&'static str],
    default_args: &'static [&'static str],
    install_hint: &'static str,
}

const ADDITIONAL_SPECS: &[AdditionalSpec] = &[
    AdditionalSpec {
        id: "swift",
        display_name: "Swift",
        markers: &["Package.swift"],
        probe_binaries: &["swift"],
        version_args: &["--version"],
        default_args: &["run", "-c", "release"],
        install_hint: "install Swift via https://www.swift.org/download",
    },
    AdditionalSpec {
        id: "dart",
        display_name: "Dart",
        markers: &["pubspec.yaml"],
        probe_binaries: &["dart"],
        version_args: &["--version"],
        default_args: &["run"],
        install_hint: "install Dart SDK via https://dart.dev/get-dart",
    },
    AdditionalSpec {
        id: "elixir",
        display_name: "Elixir (BEAM / Mix)",
        markers: &["mix.exs"],
        probe_binaries: &["mix", "elixir"],
        version_args: &["--version"],
        default_args: &["run", "--no-halt"],
        install_hint: "install Elixir via https://elixir-lang.org/install.html",
    },
    AdditionalSpec {
        id: "erlang",
        display_name: "Erlang / OTP (BEAM)",
        markers: &["rebar.config", "erlang.mk"],
        probe_binaries: &["escript", "erl"],
        version_args: &["-eval", "io:format(\"~s~n\", [erlang:system_info(otp_release)]), halt().", "-noshell"],
        default_args: &[],
        install_hint: "install Erlang/OTP via https://www.erlang.org/downloads",
    },
];

/// Data-driven [`RuntimeAdapter`] for Swift, Dart, Elixir, and Erlang.
pub struct AdditionalRuntimeAdapter {
    descriptor: RuntimeDescriptor,
    version_args: Vec<String>,
    default_args: Vec<String>,
}

impl AdditionalRuntimeAdapter {
    fn from_spec(spec: &AdditionalSpec) -> Self {
        Self {
            descriptor: RuntimeDescriptor {
                id: spec.id.to_owned(),
                display_name: spec.display_name.to_owned(),
                ecosystem: RuntimeEcosystem::Additional,
                markers: spec.markers.iter().map(|s| (*s).to_owned()).collect(),
                probe_binaries: spec.probe_binaries.iter().map(|s| (*s).to_owned()).collect(),
                install_hint: spec.install_hint.to_owned(),
            },
            version_args: spec.version_args.iter().map(|s| (*s).to_owned()).collect(),
            default_args: spec.default_args.iter().map(|s| (*s).to_owned()).collect(),
        }
    }

    /// Builds a launch plan using an explicit `binary` path (useful for deterministic testing).
    pub fn build_launch_plan(
        &self,
        binary: &str,
        project_dir: &Path,
        entrypoint: Option<&str>,
        args: &[String],
    ) -> RuntimeResult<RuntimeLaunchPlan> {
        let mut full_args = self.default_args.clone();
        if let Some(entry) = entrypoint {
            full_args.push(entry.to_owned());
        } else if self.descriptor.id == "erlang" {
            return Err(RuntimeError::LaunchPlanFailed {
                runtime: "erlang".to_owned(),
                reason: "an escript entrypoint or release binary is required for Erlang".to_owned(),
            });
        }
        full_args.extend(args.iter().cloned());

        Ok(RuntimeLaunchPlan {
            program: binary.to_owned(),
            args: full_args,
            env: BTreeMap::new(),
            working_dir: project_dir.to_path_buf(),
        })
    }
}

impl RuntimeAdapter for AdditionalRuntimeAdapter {
    fn descriptor(&self) -> &RuntimeDescriptor {
        &self.descriptor
    }

    fn probe_availability(&self) -> RuntimeAvailability {
        let ver_args: Vec<&str> = self.version_args.iter().map(String::as_str).collect();
        for bin in &self.descriptor.probe_binaries {
            if let Some(path) = find_in_path(bin) {
                let version = if *bin == "escript" {
                    find_in_path("erl").and_then(|erl| probe_version(&erl, &ver_args))
                } else {
                    probe_version(&path, &ver_args)
                };
                // Guard against OpenStack's `python-swiftclient` binary also named `swift` on Linux.
                if *bin == "swift"
                    && !version
                        .as_deref()
                        .is_some_and(|v| v.to_ascii_lowercase().contains("swift version"))
                {
                    continue;
                }
                return RuntimeAvailability::Installed {
                    binary_path: path,
                    version,
                };
            }
        }
        RuntimeAvailability::NotInstalled {
            install_hint: self.descriptor.install_hint.clone(),
        }
    }

    fn prepare_launch(
        &self,
        project_dir: &Path,
        entrypoint: Option<&str>,
        args: &[String],
    ) -> RuntimeResult<RuntimeLaunchPlan> {
        let bin = self
            .descriptor
            .probe_binaries
            .iter()
            .find_map(|b| find_in_path(b))
            .ok_or_else(|| RuntimeError::NotInstalled {
                runtime: self.descriptor.id.clone(),
                install_hint: self.descriptor.install_hint.clone(),
            })?;
        self.build_launch_plan(&bin.to_string_lossy(), project_dir, entrypoint, args)
    }
}

/// Lazily registers Swift, Dart, Elixir, and Erlang adapters into `registry`.
pub fn register_additional_adapters(registry: &RuntimeRegistry) {
    for spec in ADDITIONAL_SPECS {
        let _ = registry.register(Arc::new(AdditionalRuntimeAdapter::from_spec(spec)));
    }
}
