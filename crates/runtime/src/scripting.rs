//! Scripting ecosystem runtime adapters:
//! JavaScript/TypeScript (Node.js, Deno, Bun), Python (CPython/PyPy), PHP, Ruby,
//! Lua, Perl, R, Julia, Haskell, and OCaml.

use std::collections::BTreeMap;
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::Arc;

use vorqex_runtime_manager::{
    Result as RuntimeResult, RuntimeAdapter, RuntimeAvailability, RuntimeDescriptor,
    RuntimeEcosystem, RuntimeError, RuntimeLaunchPlan, RuntimeRegistry, find_in_path,
    probe_version,
};

struct ScriptingSpec {
    id: &'static str,
    display_name: &'static str,
    markers: &'static [&'static str],
    default_entrypoints: &'static [&'static str],
    probe_binaries: &'static [&'static str],
    version_args: &'static [&'static str],
    launch_prefix: &'static [&'static str],
    install_hint: &'static str,
}

const SCRIPTING_SPECS: &[ScriptingSpec] = &[
    ScriptingSpec {
        id: "nodejs",
        display_name: "Node.js (JavaScript / TypeScript)",
        markers: &["package.json"],
        default_entrypoints: &["index.js", "server.js", "src/index.js", "dist/index.js"],
        probe_binaries: &["node"],
        version_args: &["--version"],
        launch_prefix: &[],
        install_hint: "install Node.js via https://nodejs.org",
    },
    ScriptingSpec {
        id: "deno",
        display_name: "Deno (TypeScript / JavaScript)",
        markers: &["deno.json", "deno.jsonc"],
        default_entrypoints: &["main.ts", "mod.ts", "index.ts", "main.js"],
        probe_binaries: &["deno"],
        version_args: &["--version"],
        launch_prefix: &["run"],
        install_hint: "install Deno via https://deno.com",
    },
    ScriptingSpec {
        id: "bun",
        display_name: "Bun (TypeScript / JavaScript)",
        markers: &["bun.lockb", "bunfig.toml"],
        default_entrypoints: &["index.ts", "src/index.ts", "index.js"],
        probe_binaries: &["bun"],
        version_args: &["--version"],
        launch_prefix: &["run"],
        install_hint: "install Bun via https://bun.sh",
    },
    ScriptingSpec {
        id: "python",
        display_name: "Python (CPython / PyPy)",
        markers: &["pyproject.toml", "requirements.txt", "setup.py", "Pipfile"],
        default_entrypoints: &["main.py", "app.py", "src/main.py", "manage.py"],
        probe_binaries: &["python3", "python", "pypy3"],
        version_args: &["--version"],
        launch_prefix: &[],
        install_hint: "install Python 3 via https://www.python.org/downloads",
    },
    ScriptingSpec {
        id: "php",
        display_name: "PHP",
        markers: &["composer.json"],
        default_entrypoints: &["index.php", "public/index.php", "app.php"],
        probe_binaries: &["php"],
        version_args: &["--version"],
        launch_prefix: &[],
        install_hint: "install PHP via https://www.php.net/downloads",
    },
    ScriptingSpec {
        id: "ruby",
        display_name: "Ruby",
        markers: &["Gemfile"],
        default_entrypoints: &["app.rb", "main.rb", "config.ru"],
        probe_binaries: &["ruby"],
        version_args: &["--version"],
        launch_prefix: &[],
        install_hint: "install Ruby via https://www.ruby-lang.org",
    },
    ScriptingSpec {
        id: "lua",
        display_name: "Lua / LuaJIT",
        markers: &[".luacheckrc"],
        default_entrypoints: &["main.lua", "init.lua", "app.lua"],
        probe_binaries: &["lua", "luajit"],
        version_args: &["-v"],
        launch_prefix: &[],
        install_hint: "install Lua via https://www.lua.org",
    },
    ScriptingSpec {
        id: "perl",
        display_name: "Perl",
        markers: &["cpanfile"],
        default_entrypoints: &["main.pl", "app.pl"],
        probe_binaries: &["perl"],
        version_args: &["-v"],
        launch_prefix: &[],
        install_hint: "install Perl via https://www.perl.org",
    },
    ScriptingSpec {
        id: "r",
        display_name: "R (Rscript)",
        markers: &["DESCRIPTION"],
        default_entrypoints: &["main.R", "app.R"],
        probe_binaries: &["Rscript"],
        version_args: &["--version"],
        launch_prefix: &[],
        install_hint: "install R via https://www.r-project.org",
    },
    ScriptingSpec {
        id: "julia",
        display_name: "Julia",
        markers: &["Project.toml"],
        default_entrypoints: &["main.jl", "src/main.jl"],
        probe_binaries: &["julia"],
        version_args: &["--version"],
        launch_prefix: &[],
        install_hint: "install Julia via https://julialang.org/downloads",
    },
    ScriptingSpec {
        id: "haskell",
        display_name: "Haskell (GHC / runghc)",
        markers: &["stack.yaml", "cabal.project"],
        default_entrypoints: &["Main.hs", "app/Main.hs"],
        probe_binaries: &["runghc", "ghc"],
        version_args: &["--version"],
        launch_prefix: &[],
        install_hint: "install Haskell via https://www.haskell.org/ghcup",
    },
    ScriptingSpec {
        id: "ocaml",
        display_name: "OCaml",
        markers: &["dune-project"],
        default_entrypoints: &["main.ml", "bin/main.ml"],
        probe_binaries: &["ocaml"],
        version_args: &["-version"],
        launch_prefix: &[],
        install_hint: "install OCaml via https://ocaml.org/install",
    },
];

/// Data-driven [`RuntimeAdapter`] for scripting language ecosystems.
pub struct ScriptingRuntimeAdapter {
    descriptor: RuntimeDescriptor,
    default_entrypoints: Vec<String>,
    version_args: Vec<String>,
    launch_prefix: Vec<String>,
}

impl ScriptingRuntimeAdapter {
    fn from_spec(spec: &ScriptingSpec) -> Self {
        Self {
            descriptor: RuntimeDescriptor {
                id: spec.id.to_owned(),
                display_name: spec.display_name.to_owned(),
                ecosystem: RuntimeEcosystem::Scripting,
                markers: spec.markers.iter().map(|s| (*s).to_owned()).collect(),
                probe_binaries: spec.probe_binaries.iter().map(|s| (*s).to_owned()).collect(),
                install_hint: spec.install_hint.to_owned(),
            },
            default_entrypoints: spec
                .default_entrypoints
                .iter()
                .map(|s| (*s).to_owned())
                .collect(),
            version_args: spec.version_args.iter().map(|s| (*s).to_owned()).collect(),
            launch_prefix: spec.launch_prefix.iter().map(|s| (*s).to_owned()).collect(),
        }
    }

    /// Builds a launch plan using an explicit `interpreter` path (useful for deterministic testing).
    pub fn build_launch_plan(
        &self,
        interpreter: &str,
        project_dir: &Path,
        entrypoint: Option<&str>,
        args: &[String],
    ) -> RuntimeResult<RuntimeLaunchPlan> {
        let resolved_entry = self
            .resolve_entrypoint(project_dir, entrypoint)
            .ok_or_else(|| RuntimeError::LaunchPlanFailed {
                runtime: self.descriptor.id.clone(),
                reason: format!(
                    "could not determine script entrypoint in {} (specify an explicit entrypoint)",
                    project_dir.display()
                ),
            })?;

        let mut env = BTreeMap::new();
        if self.descriptor.id == "python" {
            env.insert("PYTHONUNBUFFERED".to_owned(), "1".to_owned());
        } else if self.descriptor.id == "nodejs" {
            env.insert("NODE_ENV".to_owned(), "production".to_owned());
        }

        let mut full_args = self.launch_prefix.clone();
        full_args.push(resolved_entry.to_string_lossy().into_owned());
        full_args.extend(args.iter().cloned());

        Ok(RuntimeLaunchPlan {
            program: interpreter.to_owned(),
            args: full_args,
            env,
            working_dir: project_dir.to_path_buf(),
        })
    }

    fn resolve_entrypoint(&self, project_dir: &Path, explicit: Option<&str>) -> Option<PathBuf> {
        if let Some(entry) = explicit {
            let p = Path::new(entry);
            return Some(if p.is_absolute() {
                p.to_path_buf()
            } else {
                project_dir.join(p)
            });
        }

        // For Node.js, inspect package.json "main" field if present
        if self.descriptor.id == "nodejs"
            && let Some(main_field) = read_package_json_main(project_dir)
        {
            return Some(project_dir.join(main_field));
        }

        for candidate in &self.default_entrypoints {
            let path = project_dir.join(candidate);
            if path.is_file() {
                return Some(path);
            }
        }
        None
    }
}

impl RuntimeAdapter for ScriptingRuntimeAdapter {
    fn descriptor(&self) -> &RuntimeDescriptor {
        &self.descriptor
    }

    fn probe_availability(&self) -> RuntimeAvailability {
        let ver_args: Vec<&str> = self.version_args.iter().map(String::as_str).collect();
        for bin in &self.descriptor.probe_binaries {
            if let Some(path) = find_in_path(bin) {
                let version = probe_version(&path, &ver_args);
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
        // Python: prefer project-local virtualenv interpreter when present
        if self.descriptor.id == "python"
            && let Some(venv_py) = find_python_venv(project_dir)
        {
            return self.build_launch_plan(
                &venv_py.to_string_lossy(),
                project_dir,
                entrypoint,
                args,
            );
        }

        let interpreter = self
            .descriptor
            .probe_binaries
            .iter()
            .find_map(|bin| find_in_path(bin))
            .ok_or_else(|| RuntimeError::NotInstalled {
                runtime: self.descriptor.id.clone(),
                install_hint: self.descriptor.install_hint.clone(),
            })?;

        self.build_launch_plan(&interpreter.to_string_lossy(), project_dir, entrypoint, args)
    }
}

/// Checks for a project-local Python virtual environment interpreter (`.venv` or `venv`).
#[must_use]
pub fn find_python_venv(project_dir: &Path) -> Option<PathBuf> {
    let rel_paths: &[&str] = if cfg!(windows) {
        &[".venv/Scripts/python.exe", "venv/Scripts/python.exe"]
    } else {
        &[".venv/bin/python", ".venv/bin/python3", "venv/bin/python"]
    };
    for rel in rel_paths {
        let candidate = project_dir.join(rel);
        if candidate.is_file() {
            return Some(candidate);
        }
    }
    None
}

fn read_package_json_main(project_dir: &Path) -> Option<String> {
    let raw = fs::read_to_string(project_dir.join("package.json")).ok()?;
    let val: serde_json::Value = serde_json::from_str(&raw).ok()?;
    val.get("main")?.as_str().map(ToOwned::to_owned)
}

/// Lazily registers all 12 scripting runtime adapters into `registry`.
pub fn register_scripting_adapters(registry: &RuntimeRegistry) {
    for spec in SCRIPTING_SPECS {
        let _ = registry.register(Arc::new(ScriptingRuntimeAdapter::from_spec(spec)));
    }
}
