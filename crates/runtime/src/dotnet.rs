//! .NET ecosystem runtime adapter (C#, F#, VB.NET, ASP.NET Core, .NET SDK & runtime).

use std::collections::BTreeMap;
use std::fs;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};

use serde::{Deserialize, Serialize};
use vorqex_runtime_manager::{
    Result as RuntimeResult, RuntimeAdapter, RuntimeDescriptor, RuntimeEcosystem, RuntimeError,
    RuntimeLaunchPlan, find_in_path,
};

/// .NET language / project kind detected in a directory.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum DotNetLanguage {
    /// C# project (`*.csproj`).
    CSharp,
    /// F# project (`*.fsproj`).
    FSharp,
    /// VB.NET project (`*.vbproj`).
    VbNet,
    /// Multi-project solution (`*.sln`).
    Solution,
}

/// Inspected metadata for a .NET project on disk.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct DotNetProjectInfo {
    /// Detected .NET language.
    pub language: DotNetLanguage,
    /// Path to the `.csproj` / `.fsproj` / `.vbproj` / `.sln` file.
    pub project_file: PathBuf,
    /// Whether the project uses `Microsoft.NET.Sdk.Web` (ASP.NET Core).
    pub is_aspnet_core: bool,
    /// Extracted `<TargetFramework>` (e.g., `net8.0`, `net9.0`) if present.
    pub target_framework: Option<String>,
}

/// A single installed .NET runtime reported by `dotnet --list-runtimes`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct DotNetRuntimeEntry {
    /// Runtime name (e.g., `Microsoft.NETCore.App`, `Microsoft.AspNetCore.App`).
    pub name: String,
    /// Installed runtime version (e.g., `8.0.10`).
    pub version: String,
}

/// Inspects `dir` for a C#, F#, VB.NET, or Solution project and parses SDK/TFM metadata.
#[must_use]
pub fn inspect_dotnet_project(dir: &Path) -> Option<DotNetProjectInfo> {
    let entries = fs::read_dir(dir).ok()?;
    let mut candidate: Option<(DotNetLanguage, PathBuf)> = None;

    for entry in entries.flatten() {
        let path = entry.path();
        if !path.is_file() {
            continue;
        }
        let Some(ext) = path.extension().and_then(|e| e.to_str()) else {
            continue;
        };
        let lang = match ext.to_ascii_lowercase().as_str() {
            "csproj" => DotNetLanguage::CSharp,
            "fsproj" => DotNetLanguage::FSharp,
            "vbproj" => DotNetLanguage::VbNet,
            "sln" => DotNetLanguage::Solution,
            _ => continue,
        };
        // Prefer concrete project files over .sln when both exist in the same folder.
        if candidate.is_none() || matches!(candidate, Some((DotNetLanguage::Solution, _))) {
            candidate = Some((lang, path));
        }
    }

    let (language, project_file) = candidate?;
    let content = fs::read_to_string(&project_file).unwrap_or_default();
    let is_aspnet_core = content.contains("Microsoft.NET.Sdk.Web")
        || content.contains("Microsoft.AspNetCore.App");
    let target_framework = extract_xml_tag(&content, "TargetFramework")
        .or_else(|| extract_xml_tag(&content, "TargetFrameworks"));

    Some(DotNetProjectInfo {
        language,
        project_file,
        is_aspnet_core,
        target_framework,
    })
}

/// Parses `dotnet --list-runtimes` output into structured [`DotNetRuntimeEntry`] records.
#[must_use]
pub fn parse_dotnet_runtimes_list(output: &str) -> Vec<DotNetRuntimeEntry> {
    output
        .lines()
        .filter_map(|line| {
            let mut parts = line.split_whitespace();
            let name = parts.next()?.to_owned();
            let version = parts.next()?.to_owned();
            Some(DotNetRuntimeEntry { name, version })
        })
        .collect()
}

/// Queries installed .NET runtimes from the host `dotnet` CLI if installed.
#[must_use]
pub fn list_host_dotnet_runtimes() -> Vec<DotNetRuntimeEntry> {
    let Some(dotnet) = find_in_path("dotnet") else {
        return Vec::new();
    };
    let Ok(out) = Command::new(dotnet)
        .arg("--list-runtimes")
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .output()
    else {
        return Vec::new();
    };
    if !out.status.success() {
        return Vec::new();
    }
    parse_dotnet_runtimes_list(&String::from_utf8_lossy(&out.stdout))
}

fn extract_xml_tag(xml: &str, tag: &str) -> Option<String> {
    let open = format!("<{tag}>");
    let close = format!("</{tag}>");
    let start = xml.find(&open)? + open.len();
    let end = xml[start..].find(&close)? + start;
    let value = xml[start..end].trim();
    if value.is_empty() {
        None
    } else {
        Some(value.to_owned())
    }
}

/// Universal [`RuntimeAdapter`] for the .NET ecosystem (C#, F#, VB.NET, ASP.NET Core).
pub struct DotNetRuntimeAdapter {
    descriptor: RuntimeDescriptor,
}

impl Default for DotNetRuntimeAdapter {
    fn default() -> Self {
        Self::new()
    }
}

impl DotNetRuntimeAdapter {
    /// Creates a new [`DotNetRuntimeAdapter`].
    #[must_use]
    pub fn new() -> Self {
        Self {
            descriptor: RuntimeDescriptor {
                id: "dotnet".to_owned(),
                display_name: ".NET (C# / F# / VB.NET / ASP.NET Core)".to_owned(),
                ecosystem: RuntimeEcosystem::DotNet,
                markers: vec![
                    "global.json".to_owned(),
                    "Directory.Build.props".to_owned(),
                ],
                probe_binaries: vec!["dotnet".to_owned()],
                install_hint: "install .NET SDK/Runtime via https://dot.net/download".to_owned(),
            },
        }
    }

    /// Builds a launch plan using an explicit `dotnet_binary` path (useful for deterministic testing).
    pub fn build_launch_plan(
        &self,
        dotnet_binary: &str,
        project_dir: &Path,
        entrypoint: Option<&str>,
        args: &[String],
    ) -> RuntimeResult<RuntimeLaunchPlan> {
        let project_info = inspect_dotnet_project(project_dir);
        let mut env = BTreeMap::new();
        env.insert("DOTNET_CLI_TELEMETRY_OPTOUT".to_owned(), "1".to_owned());

        if project_info.as_ref().is_some_and(|p| p.is_aspnet_core) {
            env.insert("ASPNETCORE_ENVIRONMENT".to_owned(), "Production".to_owned());
        }

        // Runtime-only production execution for pre-built .dll assemblies
        if let Some(entry) = entrypoint
            && Path::new(entry)
                .extension()
                .is_some_and(|e| e.eq_ignore_ascii_case("dll"))
        {
            let dll_path = if Path::new(entry).is_absolute() {
                PathBuf::from(entry)
            } else {
                project_dir.join(entry)
            };
            let mut full_args = vec![dll_path.to_string_lossy().into_owned()];
            full_args.extend(args.iter().cloned());
            return Ok(RuntimeLaunchPlan {
                program: dotnet_binary.to_owned(),
                args: full_args,
                env,
                working_dir: project_dir.to_path_buf(),
            });
        }

        // SDK-based execution for .csproj / .fsproj / .vbproj
        let proj = project_info.ok_or_else(|| RuntimeError::LaunchPlanFailed {
            runtime: "dotnet".to_owned(),
            reason: format!(
                "no .csproj, .fsproj, .vbproj, .sln, or .dll entrypoint found in {}",
                project_dir.display()
            ),
        })?;

        let mut full_args = vec![
            "run".to_owned(),
            "--project".to_owned(),
            proj.project_file.to_string_lossy().into_owned(),
            "--configuration".to_owned(),
            "Release".to_owned(),
        ];
        if !args.is_empty() {
            full_args.push("--".to_owned());
            full_args.extend(args.iter().cloned());
        }

        Ok(RuntimeLaunchPlan {
            program: dotnet_binary.to_owned(),
            args: full_args,
            env,
            working_dir: project_dir.to_path_buf(),
        })
    }
}

impl RuntimeAdapter for DotNetRuntimeAdapter {
    fn descriptor(&self) -> &RuntimeDescriptor {
        &self.descriptor
    }

    fn detect_project(&self, project_dir: &Path) -> bool {
        inspect_dotnet_project(project_dir).is_some()
            || self
                .descriptor
                .markers
                .iter()
                .any(|m| project_dir.join(m).exists())
    }

    fn prepare_launch(
        &self,
        project_dir: &Path,
        entrypoint: Option<&str>,
        args: &[String],
    ) -> RuntimeResult<RuntimeLaunchPlan> {
        let dotnet_bin = find_in_path("dotnet").ok_or_else(|| RuntimeError::NotInstalled {
            runtime: "dotnet".to_owned(),
            install_hint: self.descriptor.install_hint.clone(),
        })?;
        self.build_launch_plan(&dotnet_bin.to_string_lossy(), project_dir, entrypoint, args)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_dotnet_list_runtimes_output() {
        let sample = "\
Microsoft.AspNetCore.App 8.0.10 [/usr/share/dotnet/shared/Microsoft.AspNetCore.App]
Microsoft.NETCore.App 8.0.10 [/usr/share/dotnet/shared/Microsoft.NETCore.App]
";
        let runtimes = parse_dotnet_runtimes_list(sample);
        assert_eq!(runtimes.len(), 2);
        assert_eq!(runtimes[0].name, "Microsoft.AspNetCore.App");
        assert_eq!(runtimes[0].version, "8.0.10");
    }
}
