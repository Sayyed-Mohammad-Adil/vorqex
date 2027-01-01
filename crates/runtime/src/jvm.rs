//! JVM ecosystem runtime adapter (Java, Kotlin, Scala, Groovy, Clojure).

use std::collections::BTreeMap;
use std::fs;
use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};
use vorqex_runtime_manager::{
    Result as RuntimeResult, RuntimeAdapter, RuntimeAvailability, RuntimeDescriptor,
    RuntimeEcosystem, RuntimeError, RuntimeLaunchPlan, find_in_path, probe_version,
};

/// JVM programming language detected in a project directory.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum JvmLanguage {
    /// Java.
    Java,
    /// Kotlin.
    Kotlin,
    /// Scala.
    Scala,
    /// Groovy.
    Groovy,
    /// Clojure.
    Clojure,
}

/// JVM build tool or artifact format detected in a project directory.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum JvmBuildTool {
    /// Apache Maven (`pom.xml`).
    Maven,
    /// Gradle (`build.gradle` / `build.gradle.kts`).
    Gradle,
    /// Scala sbt (`build.sbt`).
    Sbt,
    /// Clojure Leiningen (`project.clj`).
    Leiningen,
    /// Clojure CLI tools (`deps.edn`).
    ClojureDeps,
    /// Pre-packaged standalone JAR (`*.jar`).
    StandaloneJar,
}

/// Inspected JVM project metadata.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct JvmProjectInfo {
    /// Primary detected JVM language.
    pub language: JvmLanguage,
    /// Build tool or packaging format.
    pub build_tool: JvmBuildTool,
    /// Manifest or JAR path that triggered detection.
    pub manifest_file: PathBuf,
}

/// Inspects `dir` for Java, Kotlin, Scala, Groovy, or Clojure manifests or standalone JARs.
#[must_use]
pub fn inspect_jvm_project(dir: &Path) -> Option<JvmProjectInfo> {
    let sbt = dir.join("build.sbt");
    if sbt.is_file() {
        return Some(JvmProjectInfo {
            language: JvmLanguage::Scala,
            build_tool: JvmBuildTool::Sbt,
            manifest_file: sbt,
        });
    }

    let deps_edn = dir.join("deps.edn");
    if deps_edn.is_file() {
        return Some(JvmProjectInfo {
            language: JvmLanguage::Clojure,
            build_tool: JvmBuildTool::ClojureDeps,
            manifest_file: deps_edn,
        });
    }

    let project_clj = dir.join("project.clj");
    if project_clj.is_file() {
        return Some(JvmProjectInfo {
            language: JvmLanguage::Clojure,
            build_tool: JvmBuildTool::Leiningen,
            manifest_file: project_clj,
        });
    }

    let gradle_kts = dir.join("build.gradle.kts");
    if gradle_kts.is_file() {
        return Some(JvmProjectInfo {
            language: JvmLanguage::Kotlin,
            build_tool: JvmBuildTool::Gradle,
            manifest_file: gradle_kts,
        });
    }

    let gradle = dir.join("build.gradle");
    if gradle.is_file() {
        let content = fs::read_to_string(&gradle).unwrap_or_default();
        let language = if content.contains("kotlin") {
            JvmLanguage::Kotlin
        } else if content.contains("groovy") {
            JvmLanguage::Groovy
        } else if content.contains("scala") {
            JvmLanguage::Scala
        } else {
            JvmLanguage::Java
        };
        return Some(JvmProjectInfo {
            language,
            build_tool: JvmBuildTool::Gradle,
            manifest_file: gradle,
        });
    }

    let pom = dir.join("pom.xml");
    if pom.is_file() {
        let content = fs::read_to_string(&pom).unwrap_or_default();
        let language = if content.contains("kotlin-maven-plugin") {
            JvmLanguage::Kotlin
        } else if content.contains("scala-maven-plugin") {
            JvmLanguage::Scala
        } else if content.contains("gmavenplus") || content.contains("groovy") {
            JvmLanguage::Groovy
        } else {
            JvmLanguage::Java
        };
        return Some(JvmProjectInfo {
            language,
            build_tool: JvmBuildTool::Maven,
            manifest_file: pom,
        });
    }

    // Fallback: standalone runnable .jar in directory
    if let Ok(entries) = fs::read_dir(dir) {
        for entry in entries.flatten() {
            let path = entry.path();
            if path.is_file()
                && path
                    .extension()
                    .is_some_and(|e| e.eq_ignore_ascii_case("jar"))
            {
                return Some(JvmProjectInfo {
                    language: JvmLanguage::Java,
                    build_tool: JvmBuildTool::StandaloneJar,
                    manifest_file: path,
                });
            }
        }
    }

    None
}

/// Universal [`RuntimeAdapter`] for the JVM ecosystem (Java, Kotlin, Scala, Groovy, Clojure).
pub struct JvmRuntimeAdapter {
    descriptor: RuntimeDescriptor,
}

impl Default for JvmRuntimeAdapter {
    fn default() -> Self {
        Self::new()
    }
}

impl JvmRuntimeAdapter {
    /// Creates a new [`JvmRuntimeAdapter`].
    #[must_use]
    pub fn new() -> Self {
        Self {
            descriptor: RuntimeDescriptor {
                id: "jvm".to_owned(),
                display_name: "JVM (Java / Kotlin / Scala / Groovy / Clojure)".to_owned(),
                ecosystem: RuntimeEcosystem::Jvm,
                markers: vec![
                    "pom.xml".to_owned(),
                    "build.gradle".to_owned(),
                    "build.gradle.kts".to_owned(),
                    "build.sbt".to_owned(),
                    "deps.edn".to_owned(),
                    "project.clj".to_owned(),
                ],
                probe_binaries: vec!["java".to_owned()],
                install_hint: "install a JDK/JRE (e.g., Eclipse Temurin) via https://adoptium.net"
                    .to_owned(),
            },
        }
    }

    /// Builds a resource-conscious JVM launch plan using an explicit `java_binary` path.
    pub fn build_launch_plan(
        &self,
        java_binary: &str,
        project_dir: &Path,
        entrypoint: Option<&str>,
        args: &[String],
    ) -> RuntimeResult<RuntimeLaunchPlan> {
        let mut full_args = vec![
            "-XX:+UseContainerSupport".to_owned(),
            "-XX:MaxRAMPercentage=75.0".to_owned(),
        ];

        // 1. Explicit .jar or main class entrypoint
        if let Some(entry) = entrypoint {
            if Path::new(entry)
                .extension()
                .is_some_and(|e| e.eq_ignore_ascii_case("jar"))
            {
                let jar_path = if Path::new(entry).is_absolute() {
                    PathBuf::from(entry)
                } else {
                    project_dir.join(entry)
                };
                full_args.push("-jar".to_owned());
                full_args.push(jar_path.to_string_lossy().into_owned());
            } else {
                full_args.push("-cp".to_owned());
                full_args.push(".".to_owned());
                full_args.push(entry.to_owned());
            }
            full_args.extend(args.iter().cloned());
            return Ok(RuntimeLaunchPlan {
                program: java_binary.to_owned(),
                args: full_args,
                env: BTreeMap::new(),
                working_dir: project_dir.to_path_buf(),
            });
        }

        // 2. Auto-detected standalone .jar in project_dir
        if let Some(info) = inspect_jvm_project(project_dir)
            && info.build_tool == JvmBuildTool::StandaloneJar
        {
            full_args.push("-jar".to_owned());
            full_args.push(info.manifest_file.to_string_lossy().into_owned());
            full_args.extend(args.iter().cloned());
            return Ok(RuntimeLaunchPlan {
                program: java_binary.to_owned(),
                args: full_args,
                env: BTreeMap::new(),
                working_dir: project_dir.to_path_buf(),
            });
        }

        Err(RuntimeError::LaunchPlanFailed {
            runtime: "jvm".to_owned(),
            reason: format!(
                "specify a runnable .jar or main class entrypoint for JVM project in {}",
                project_dir.display()
            ),
        })
    }
}

impl RuntimeAdapter for JvmRuntimeAdapter {
    fn descriptor(&self) -> &RuntimeDescriptor {
        &self.descriptor
    }

    fn detect_project(&self, project_dir: &Path) -> bool {
        inspect_jvm_project(project_dir).is_some()
    }

    fn probe_availability(&self) -> RuntimeAvailability {
        if let Some(path) = find_in_path("java") {
            let version = probe_version(&path, &["-version"]);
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
        let java_bin = find_in_path("java").ok_or_else(|| RuntimeError::NotInstalled {
            runtime: "jvm".to_owned(),
            install_hint: self.descriptor.install_hint.clone(),
        })?;
        self.build_launch_plan(&java_bin.to_string_lossy(), project_dir, entrypoint, args)
    }
}
