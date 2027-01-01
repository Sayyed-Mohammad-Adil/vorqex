//! Integration tests for Phase 9: .NET Runtime Adapter.

use std::fs;
use std::path::PathBuf;

use vorqex_runtime::{
    DotNetLanguage, DotNetRuntimeAdapter, inspect_dotnet_project, register_ecosystem_adapters,
};
use vorqex_runtime_manager::{RuntimeAdapter, RuntimeRegistry};

fn temp_dir(name: &str) -> PathBuf {
    std::env::temp_dir().join(format!("vorqex_dotnet_{name}_{}", std::process::id()))
}

#[test]
fn inspects_csharp_aspnet_core_fsharp_and_vbnet_projects() {
    // 1. ASP.NET Core C# project
    let web_dir = temp_dir("aspnet");
    let _ = fs::remove_dir_all(&web_dir);
    fs::create_dir_all(&web_dir).expect("mkdir");
    fs::write(
        web_dir.join("WebApi.csproj"),
        r#"<Project Sdk="Microsoft.NET.Sdk.Web">
  <PropertyGroup>
    <TargetFramework>net8.0</TargetFramework>
  </PropertyGroup>
</Project>"#,
    )
    .expect("write csproj");

    let info = inspect_dotnet_project(&web_dir).expect("detect csproj");
    assert_eq!(info.language, DotNetLanguage::CSharp);
    assert!(info.is_aspnet_core);
    assert_eq!(info.target_framework.as_deref(), Some("net8.0"));

    // Verify launch plan for ASP.NET Core SDK project and for prebuilt .dll
    let adapter = DotNetRuntimeAdapter::new();
    assert!(adapter.detect_project(&web_dir));

    let sdk_plan = adapter
        .build_launch_plan("dotnet", &web_dir, None, &["--urls".to_owned(), "http://0.0.0.0:8080".to_owned()])
        .expect("sdk launch plan");
    assert_eq!(sdk_plan.program, "dotnet");
    assert!(sdk_plan.args.contains(&"run".to_owned()));
    assert_eq!(
        sdk_plan.env.get("ASPNETCORE_ENVIRONMENT").map(String::as_str),
        Some("Production")
    );

    let dll_plan = adapter
        .build_launch_plan("dotnet", &web_dir, Some("bin/Release/net8.0/WebApi.dll"), &[])
        .expect("dll launch plan");
    assert_eq!(dll_plan.args.len(), 1);
    assert!(dll_plan.args[0].ends_with("WebApi.dll"));

    // 2. F# project
    let fs_dir = temp_dir("fsharp");
    let _ = fs::remove_dir_all(&fs_dir);
    fs::create_dir_all(&fs_dir).expect("mkdir");
    fs::write(
        fs_dir.join("Worker.fsproj"),
        r#"<Project Sdk="Microsoft.NET.Sdk"><PropertyGroup><TargetFramework>net9.0</TargetFramework></PropertyGroup></Project>"#,
    )
    .expect("write fsproj");
    let fs_info = inspect_dotnet_project(&fs_dir).expect("detect fsproj");
    assert_eq!(fs_info.language, DotNetLanguage::FSharp);
    assert!(!fs_info.is_aspnet_core);
    assert_eq!(fs_info.target_framework.as_deref(), Some("net9.0"));

    // 3. VB.NET project
    let vb_dir = temp_dir("vbnet");
    let _ = fs::remove_dir_all(&vb_dir);
    fs::create_dir_all(&vb_dir).expect("mkdir");
    fs::write(
        vb_dir.join("Legacy.vbproj"),
        r#"<Project Sdk="Microsoft.NET.Sdk"><PropertyGroup><TargetFramework>net8.0</TargetFramework></PropertyGroup></Project>"#,
    )
    .expect("write vbproj");
    let vb_info = inspect_dotnet_project(&vb_dir).expect("detect vbproj");
    assert_eq!(vb_info.language, DotNetLanguage::VbNet);

    // 4. Lazy registration & auto-detection via RuntimeRegistry
    let registry = RuntimeRegistry::new();
    register_ecosystem_adapters(&registry);
    let detected = registry
        .detect_project_runtimes(&web_dir)
        .expect("auto-detect dotnet");
    assert_eq!(detected.len(), 1);
    assert_eq!(detected[0].id, "dotnet");

    let _ = fs::remove_dir_all(&web_dir);
    let _ = fs::remove_dir_all(&fs_dir);
    let _ = fs::remove_dir_all(&vb_dir);
}
