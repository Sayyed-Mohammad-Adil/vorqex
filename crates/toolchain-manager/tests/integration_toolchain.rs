//! End-to-end integration tests for Phase 8: Native Toolchain Manager.

use std::fs;
use std::sync::Arc;
use std::time::Duration;

use vorqex_core::{CpuArch, EventBus, OperatingMode, OsFamily, current_os_adapter};
use vorqex_native_engine::{NativeExecSpec, NativeExecutionEngine, VerificationPolicy};
use vorqex_process_engine::ProcessEngine;
use vorqex_runtime_manager::RuntimeRegistry;
use vorqex_toolchain_manager::{
    CompileRequest, NativeLanguage, NativeToolchainManager, ToolchainError,
    register_native_adapters,
};

#[tokio::test]
async fn compiles_real_rust_source_verifies_sha256_and_executes_via_native_engine() {
    let manager = NativeToolchainManager;
    let rust_info = manager.discover(NativeLanguage::Rust);
    assert!(rust_info.available, "rustc must be available in test host");

    let dir = std::env::temp_dir().join(format!("vorqex_tc_rust_{}", std::process::id()));
    let _ = fs::remove_dir_all(&dir);
    fs::create_dir_all(&dir).expect("mkdir");

    let src = dir.join("hello.rs");
    let out = dir.join(if cfg!(windows) { "hello.exe" } else { "hello" });
    fs::write(&src, "fn main() { println!(\"vorqex-native-compiled-ok\"); }\n")
        .expect("write hello.rs");

    let artifact = manager
        .compile(&CompileRequest {
            language: NativeLanguage::Rust,
            source_path: src,
            output_path: out.clone(),
            extra_flags: vec!["-O".to_owned()],
            timeout: Duration::from_secs(30),
        })
        .await
        .expect("compile rust source");

    assert_eq!(artifact.language, NativeLanguage::Rust);
    assert!(artifact.size_bytes > 0);
    assert_eq!(artifact.sha256.len(), 64);

    // End-to-end verification + execution via Phase 6 NativeExecutionEngine + Phase 5 ProcessEngine
    let adapter = current_os_adapter();
    let events = EventBus::new(16);
    let procs = Arc::new(ProcessEngine::for_mode(
        OperatingMode::Nano,
        adapter.capabilities(),
        events.clone(),
    ));
    let native = NativeExecutionEngine::new(procs, OsFamily::current(), CpuArch::current(), events);

    let mut exec_spec = NativeExecSpec::new("tc-run-1", "hello", &artifact.output_path);
    exec_spec.verification = VerificationPolicy {
        require_host_compatibility: true,
        require_executable_bit: true,
        expected_sha256: Some(artifact.sha256.clone()),
        signed_attestation: None,
    };

    let run = native
        .run_once(exec_spec, Duration::from_secs(5))
        .await
        .expect("execute compiled binary");
    assert_eq!(run.exit_code, Some(0));
    assert_eq!(run.stdout.trim(), "vorqex-native-compiled-ok");

    let _ = fs::remove_dir_all(&dir);
}

#[tokio::test]
async fn reports_compile_failure_and_registers_all_native_runtime_adapters() {
    let manager = NativeToolchainManager;
    let all = manager.discover_all();
    assert_eq!(all.len(), 6);

    // Invalid source path must return InvalidSource
    let err = manager
        .compile(&CompileRequest {
            language: NativeLanguage::Rust,
            source_path: std::path::PathBuf::from("/nonexistent/vorqex/source.rs"),
            output_path: std::path::PathBuf::from("/tmp/never"),
            extra_flags: vec![],
            timeout: Duration::from_secs(5),
        })
        .await
        .expect_err("missing source must fail");
    assert!(matches!(err, ToolchainError::InvalidSource(_)));

    // Register all 5 native RuntimeAdapters into RuntimeRegistry lazily
    let registry = RuntimeRegistry::new();
    register_native_adapters(&registry);
    let listed = registry.list(false).expect("list without probing");
    assert_eq!(listed.len(), 5);
    assert!(listed.iter().all(|s| s.availability.is_none()));
}
