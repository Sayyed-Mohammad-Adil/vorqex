//! Multi-ecosystem build planning and deterministic SHA-256 project fingerprinting.

use std::collections::BTreeMap;
use std::fs;
use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};
use vorqex_security::sha256_hex;

use crate::error::{BuildError, Result};

/// Build system ecosystem detected in a project directory.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum BuildEcosystem {
    /// Rust (`Cargo.toml`).
    Rust,
    /// Go (`go.mod`).
    Go,
    /// .NET (`*.csproj` / `*.fsproj` / `*.vbproj` / `*.sln`).
    DotNet,
    /// JVM Maven (`pom.xml`).
    JvmMaven,
    /// JVM Gradle (`build.gradle` / `build.gradle.kts`).
    JvmGradle,
    /// Node.js / TypeScript (`package.json`).
    NodeJs,
    /// Python (`pyproject.toml` / `requirements.txt`).
    Python,
    /// C/C++ `CMake` (`CMakeLists.txt`).
    CMake,
    /// Native GNU Make (`Makefile`).
    Make,
}

/// A single executable step inside a [`BuildPlan`].
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct BuildStep {
    /// Human-readable step label.
    pub name: String,
    /// Tool executable name (resolved on `PATH` at execution time).
    pub program: String,
    /// Command-line arguments.
    pub args: Vec<String>,
    /// Optional environment overrides.
    pub env: BTreeMap<String, String>,
    /// Actionable install hint if `program` is missing.
    pub install_hint: String,
}

/// Deterministic, reproducible build plan for a project directory.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct BuildPlan {
    /// Detected build ecosystem.
    pub ecosystem: BuildEcosystem,
    /// Canonical project root directory.
    pub project_dir: PathBuf,
    /// Dependency resolution steps (skipped or adjusted when `offline = true`).
    pub dependency_steps: Vec<BuildStep>,
    /// Compilation / packaging steps.
    pub build_steps: Vec<BuildStep>,
    /// Relative directories where compiled artifacts are expected.
    pub artifact_dirs: Vec<PathBuf>,
    /// Deterministic SHA-256 fingerprint of project source files and manifests.
    pub fingerprint: String,
}

/// Inspects `project_dir`, detects its build ecosystem, and computes a deterministic [`BuildPlan`].
#[allow(clippy::too_many_lines)]
pub fn plan_build(project_dir: &Path, offline: bool) -> Result<BuildPlan> {
    if !project_dir.is_dir() {
        return Err(BuildError::UnsupportedProject(project_dir.to_path_buf()));
    }

    let ecosystem = detect_build_ecosystem(project_dir)
        .ok_or_else(|| BuildError::UnsupportedProject(project_dir.to_path_buf()))?;
    let fingerprint = compute_project_fingerprint(project_dir)?;

    let (dependency_steps, build_steps, artifact_dirs) = match ecosystem {
        BuildEcosystem::Rust => {
            let mut build_args = vec!["build".to_owned(), "--release".to_owned()];
            if offline {
                build_args.push("--offline".to_owned());
            }
            (
                Vec::new(),
                vec![BuildStep {
                    name: "cargo-build".to_owned(),
                    program: "cargo".to_owned(),
                    args: build_args,
                    env: BTreeMap::new(),
                    install_hint: "install Rust via https://rustup.rs".to_owned(),
                }],
                vec![PathBuf::from("target/release")],
            )
        }
        BuildEcosystem::Go => (
            Vec::new(),
            vec![BuildStep {
                name: "go-build".to_owned(),
                program: "go".to_owned(),
                args: vec![
                    "build".to_owned(),
                    "-o".to_owned(),
                    "dist/app".to_owned(),
                    "./...".to_owned(),
                ],
                env: BTreeMap::new(),
                install_hint: "install Go via https://go.dev/dl".to_owned(),
            }],
            vec![PathBuf::from("dist")],
        ),
        BuildEcosystem::DotNet => {
            let mut deps = Vec::new();
            if !offline {
                deps.push(BuildStep {
                    name: "dotnet-restore".to_owned(),
                    program: "dotnet".to_owned(),
                    args: vec!["restore".to_owned()],
                    env: BTreeMap::new(),
                    install_hint: "install .NET SDK via https://dot.net/download".to_owned(),
                });
            }
            let mut build_args = vec![
                "publish".to_owned(),
                "-c".to_owned(),
                "Release".to_owned(),
                "-o".to_owned(),
                "dist".to_owned(),
            ];
            if offline {
                build_args.push("--no-restore".to_owned());
            }
            (
                deps,
                vec![BuildStep {
                    name: "dotnet-publish".to_owned(),
                    program: "dotnet".to_owned(),
                    args: build_args,
                    env: BTreeMap::new(),
                    install_hint: "install .NET SDK via https://dot.net/download".to_owned(),
                }],
                vec![PathBuf::from("dist")],
            )
        }
        BuildEcosystem::JvmMaven => {
            let mut args = vec!["package".to_owned(), "-DskipTests".to_owned()];
            if offline {
                args.push("-o".to_owned());
            }
            (
                Vec::new(),
                vec![BuildStep {
                    name: "maven-package".to_owned(),
                    program: "mvn".to_owned(),
                    args,
                    env: BTreeMap::new(),
                    install_hint: "install Apache Maven via https://maven.apache.org".to_owned(),
                }],
                vec![PathBuf::from("target")],
            )
        }
        BuildEcosystem::JvmGradle => {
            let mut args = vec!["build".to_owned(), "-x".to_owned(), "test".to_owned()];
            if offline {
                args.push("--offline".to_owned());
            }
            (
                Vec::new(),
                vec![BuildStep {
                    name: "gradle-build".to_owned(),
                    program: "gradle".to_owned(),
                    args,
                    env: BTreeMap::new(),
                    install_hint: "install Gradle via https://gradle.org".to_owned(),
                }],
                vec![PathBuf::from("build/libs")],
            )
        }
        BuildEcosystem::NodeJs => {
            let mut deps = Vec::new();
            if !offline {
                deps.push(BuildStep {
                    name: "npm-ci".to_owned(),
                    program: "npm".to_owned(),
                    args: vec!["ci".to_owned()],
                    env: BTreeMap::new(),
                    install_hint: "install Node.js/npm via https://nodejs.org".to_owned(),
                });
            }
            (
                deps,
                vec![BuildStep {
                    name: "npm-build".to_owned(),
                    program: "npm".to_owned(),
                    args: vec!["run".to_owned(), "build".to_owned(), "--if-present".to_owned()],
                    env: BTreeMap::new(),
                    install_hint: "install Node.js/npm via https://nodejs.org".to_owned(),
                }],
                vec![PathBuf::from("dist"), PathBuf::from("build")],
            )
        }
        BuildEcosystem::Python => {
            let mut deps = Vec::new();
            if !offline && project_dir.join("requirements.txt").is_file() {
                deps.push(BuildStep {
                    name: "pip-install".to_owned(),
                    program: "python3".to_owned(),
                    args: vec![
                        "-m".to_owned(),
                        "pip".to_owned(),
                        "install".to_owned(),
                        "-r".to_owned(),
                        "requirements.txt".to_owned(),
                    ],
                    env: BTreeMap::new(),
                    install_hint: "install Python 3 via https://www.python.org".to_owned(),
                });
            }
            (deps, Vec::new(), vec![PathBuf::from(".")])
        }
        BuildEcosystem::CMake => (
            vec![BuildStep {
                name: "cmake-configure".to_owned(),
                program: "cmake".to_owned(),
                args: vec!["-B".to_owned(), "build".to_owned(), "-DCMAKE_BUILD_TYPE=Release".to_owned()],
                env: BTreeMap::new(),
                install_hint: "install CMake via https://cmake.org".to_owned(),
            }],
            vec![BuildStep {
                name: "cmake-build".to_owned(),
                program: "cmake".to_owned(),
                args: vec!["--build".to_owned(), "build".to_owned()],
                env: BTreeMap::new(),
                install_hint: "install CMake via https://cmake.org".to_owned(),
            }],
            vec![PathBuf::from("build")],
        ),
        BuildEcosystem::Make => (
            Vec::new(),
            vec![BuildStep {
                name: "make".to_owned(),
                program: "make".to_owned(),
                args: Vec::new(),
                env: BTreeMap::new(),
                install_hint: "install GNU Make via your OS package manager".to_owned(),
            }],
            vec![PathBuf::from(".")],
        ),
    };

    Ok(BuildPlan {
        ecosystem,
        project_dir: project_dir.to_path_buf(),
        dependency_steps,
        build_steps,
        artifact_dirs,
        fingerprint,
    })
}

/// Detects the primary [`BuildEcosystem`] in `dir`.
#[must_use]
pub fn detect_build_ecosystem(dir: &Path) -> Option<BuildEcosystem> {
    if dir.join("Cargo.toml").is_file() {
        return Some(BuildEcosystem::Rust);
    }
    if dir.join("go.mod").is_file() {
        return Some(BuildEcosystem::Go);
    }
    if has_dotnet_project(dir) {
        return Some(BuildEcosystem::DotNet);
    }
    if dir.join("pom.xml").is_file() {
        return Some(BuildEcosystem::JvmMaven);
    }
    if dir.join("build.gradle.kts").is_file() || dir.join("build.gradle").is_file() {
        return Some(BuildEcosystem::JvmGradle);
    }
    if dir.join("package.json").is_file() {
        return Some(BuildEcosystem::NodeJs);
    }
    if dir.join("pyproject.toml").is_file() || dir.join("requirements.txt").is_file() {
        return Some(BuildEcosystem::Python);
    }
    if dir.join("CMakeLists.txt").is_file() {
        return Some(BuildEcosystem::CMake);
    }
    if dir.join("Makefile").is_file() {
        return Some(BuildEcosystem::Make);
    }
    None
}

fn has_dotnet_project(dir: &Path) -> bool {
    let Ok(entries) = fs::read_dir(dir) else {
        return false;
    };
    entries.flatten().any(|e| {
        let p = e.path();
        p.is_file()
            && p.extension().and_then(|s| s.to_str()).is_some_and(|ext| {
                matches!(
                    ext.to_ascii_lowercase().as_str(),
                    "csproj" | "fsproj" | "vbproj" | "sln"
                )
            })
    })
}

/// Computes a deterministic SHA-256 fingerprint of all source/manifest files in `dir`,
/// ignoring ephemeral build output directories (`target`, `node_modules`, `.git`, `dist`, `build`, `bin`, `obj`).
pub fn compute_project_fingerprint(dir: &Path) -> Result<String> {
    let mut files = Vec::new();
    collect_source_files(dir, dir, &mut files)?;
    files.sort();

    let mut combined = Vec::new();
    for rel in files {
        combined.extend_from_slice(rel.to_string_lossy().as_bytes());
        combined.push(0);
        let full = dir.join(&rel);
        let data = fs::read(&full).map_err(|e| BuildError::io(&full, e))?;
        combined.extend_from_slice(sha256_hex(&data).as_bytes());
        combined.push(b'\n');
    }

    Ok(sha256_hex(&combined))
}

fn collect_source_files(root: &Path, current: &Path, out: &mut Vec<PathBuf>) -> Result<()> {
    const IGNORED_DIRS: &[&str] = &[
        ".git",
        ".vorqex",
        "target",
        "node_modules",
        "dist",
        "build",
        "bin",
        "obj",
        ".venv",
        "venv",
        "__pycache__",
    ];

    let entries = fs::read_dir(current).map_err(|e| BuildError::io(current, e))?;
    for entry in entries.flatten() {
        let path = entry.path();
        let name = entry.file_name();
        let name_str = name.to_string_lossy();
        if path.is_dir() {
            if !IGNORED_DIRS.contains(&name_str.as_ref()) {
                collect_source_files(root, &path, out)?;
            }
        } else if path.is_file()
            && let Ok(rel) = path.strip_prefix(root)
        {
            out.push(rel.to_path_buf());
        }
    }
    Ok(())
}
