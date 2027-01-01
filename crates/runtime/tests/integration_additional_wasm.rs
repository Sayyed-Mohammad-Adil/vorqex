//! Integration & security tests for Phase 12: Additional Runtimes (Swift, Dart, Elixir, Erlang) & WASM/WASI.

use std::fs;
use std::path::PathBuf;

use vorqex_runtime::{
    WasmRuntimeAdapter, register_ecosystem_adapters, validate_wasm_module,
};
use vorqex_runtime_manager::{RuntimeError, RuntimeRegistry};

fn temp_dir(name: &str) -> PathBuf {
    std::env::temp_dir().join(format!("vorqex_add_{name}_{}", std::process::id()))
}

#[test]
fn detects_swift_dart_elixir_erlang_and_validates_wasm_modules() {
    let registry = RuntimeRegistry::new();
    register_ecosystem_adapters(&registry);

    // 19 ecosystem adapters: dotnet(1) + jvm(1) + scripting(12) + additional(4) + wasm(1)
    let all = registry.list(false).expect("list without probing");
    assert_eq!(all.len(), 19);
    assert!(all.iter().all(|s| s.availability.is_none()));

    for (marker, expected_id) in [
        ("Package.swift", "swift"),
        ("pubspec.yaml", "dart"),
        ("mix.exs", "elixir"),
        ("rebar.config", "erlang"),
    ] {
        let dir = temp_dir(expected_id);
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).expect("mkdir");
        fs::write(dir.join(marker), "stub").expect("write marker");

        let detected = registry.detect_project_runtimes(&dir).expect("detect");
        assert!(
            detected.iter().any(|d| d.id == expected_id),
            "expected {expected_id} for {marker}, got: {detected:?}"
        );
        let _ = fs::remove_dir_all(&dir);
    }

    // Valid WebAssembly module detection & WASI launch plan
    let wasm_dir = temp_dir("wasm");
    let _ = fs::remove_dir_all(&wasm_dir);
    fs::create_dir_all(&wasm_dir).expect("mkdir");
    let wasm_file = wasm_dir.join("app.wasm");
    fs::write(&wasm_file, b"\0asm\x01\x00\x00\x00").expect("write wasm");

    let info = validate_wasm_module(&wasm_file).expect("valid wasm v1");
    assert_eq!(info.wasm_version, 1);

    let detected_wasm = registry.detect_project_runtimes(&wasm_dir).expect("detect");
    assert!(detected_wasm.iter().any(|d| d.id == "wasm"));

    let wasm_adapter = WasmRuntimeAdapter::new();
    let plan = wasm_adapter
        .build_launch_plan("wasmtime", "/usr/bin/wasmtime", &wasm_dir, None, &["--serve".to_owned()])
        .expect("wasmtime launch plan");
    assert_eq!(plan.program, "/usr/bin/wasmtime");
    assert!(plan.args.contains(&"--dir=.".to_owned()));
    assert!(plan.args.iter().any(|a| a.ends_with("app.wasm")));

    // Security check: corrupted / non-WASM file must be rejected before launch
    let bad_wasm = wasm_dir.join("corrupt.wasm");
    fs::write(&bad_wasm, b"NOT_WASM_BYTES").expect("write corrupt");
    let err = wasm_adapter
        .build_launch_plan("wasmtime", "wasmtime", &wasm_dir, Some("corrupt.wasm"), &[])
        .expect_err("corrupt wasm must fail validation");
    assert!(matches!(err, RuntimeError::LaunchPlanFailed { .. }));

    let _ = fs::remove_dir_all(&wasm_dir);
}
