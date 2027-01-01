//! Integration & security tests for Phase 6: Native Execution Engine.

use std::fs;
use std::path::PathBuf;
use std::sync::Arc;
use std::time::Duration;

use vorqex_core::{CpuArch, EventBus, OperatingMode, OsFamily, current_os_adapter};
use vorqex_native_engine::{
    BinaryFormat, NativeExecError, NativeExecSpec, NativeExecutionEngine, VerificationPolicy,
};
use vorqex_process_engine::ProcessEngine;
use vorqex_security::ArtifactSigner;

fn temp_file(name: &str) -> PathBuf {
    std::env::temp_dir().join(format!("vorqex_native_{name}_{}", std::process::id()))
}

fn make_executable(path: &std::path::Path) {
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        let mut perms = fs::metadata(path).expect("meta").permissions();
        perms.set_mode(0o755);
        fs::set_permissions(path, perms).expect("chmod +x");
    }
    #[cfg(not(unix))]
    {
        let _ = path;
    }
}

#[tokio::test]
async fn verifies_ed25519_signed_native_script_and_executes_once() {
    if cfg!(windows) {
        return;
    }

    let adapter = current_os_adapter();
    let events = EventBus::new(16);
    let procs = Arc::new(ProcessEngine::for_mode(
        OperatingMode::Nano,
        adapter.capabilities(),
        events.clone(),
    ));
    let native = NativeExecutionEngine::new(procs, OsFamily::current(), CpuArch::current(), events);

    let script_path = temp_file("signed.sh");
    let script_bytes = b"#!/bin/sh\necho native-ok\n";
    fs::write(&script_path, script_bytes).expect("write script");
    make_executable(&script_path);

    // Sign the artifact with Ed25519
    let signer = ArtifactSigner::generate("build-ci");
    let attestation = signer.sign("signed.sh", script_bytes);

    let mut spec = NativeExecSpec::new("native-1", "signed-job", &script_path);
    spec.verification = VerificationPolicy {
        require_host_compatibility: true,
        require_executable_bit: true,
        expected_sha256: Some(attestation.sha256.clone()),
        signed_attestation: Some((attestation.clone(), signer.public_key_b64())),
    };

    let result = native
        .run_once(spec, Duration::from_secs(5))
        .await
        .expect("verified execution succeeds");
    assert_eq!(result.exit_code, Some(0));
    assert_eq!(result.stdout.trim(), "native-ok");
    assert_eq!(result.binary.format, BinaryFormat::ShebangScript);

    // Security check: tampering with the script on disk must fail pre-execution verification
    fs::write(&script_path, b"#!/bin/sh\necho tampered\n").expect("tamper script");
    let mut tampered_spec = NativeExecSpec::new("native-2", "tampered-job", &script_path);
    tampered_spec.verification = VerificationPolicy {
        require_host_compatibility: true,
        require_executable_bit: true,
        expected_sha256: None,
        signed_attestation: Some((attestation, signer.public_key_b64())),
    };
    let err = native
        .run_once(tampered_spec, Duration::from_secs(5))
        .await
        .expect_err("tampered binary must be blocked");
    assert!(matches!(err, NativeExecError::VerificationFailed { .. }));

    let _ = fs::remove_file(&script_path);
}

#[tokio::test]
async fn security_rejects_wrong_os_binary_and_wasm_modules() {
    let adapter = current_os_adapter();
    let events = EventBus::new(16);
    let procs = Arc::new(ProcessEngine::for_mode(
        OperatingMode::Nano,
        adapter.capabilities(),
        events.clone(),
    ));
    // Simulate Linux x86_64 host explicitly
    let native = NativeExecutionEngine::new(procs, OsFamily::Linux, CpuArch::X86_64, events);

    // 1. Windows PE binary must be rejected on Linux host
    let pe_path = temp_file("fake_win.exe");
    let mut pe = vec![0_u8; 128];
    pe[0..2].copy_from_slice(b"MZ");
    pe[60..64].copy_from_slice(&64_u32.to_le_bytes());
    pe[64..68].copy_from_slice(b"PE\0\0");
    pe[68..70].copy_from_slice(&0x8664_u16.to_le_bytes());
    fs::write(&pe_path, &pe).expect("write pe");
    make_executable(&pe_path);

    let err = native
        .verify_binary(&pe_path, &VerificationPolicy::default())
        .expect_err("PE must be rejected on Linux");
    assert!(matches!(err, NativeExecError::IncompatibleBinary { .. }));

    // 2. WebAssembly module must be rejected by native exec (routed to WASM engine)
    let wasm_path = temp_file("mod.wasm");
    fs::write(&wasm_path, b"\0asm\x01\x00\x00\x00").expect("write wasm");
    make_executable(&wasm_path);

    let err = native
        .verify_binary(&wasm_path, &VerificationPolicy::default())
        .expect_err("WASM must not be executed as native binary");
    assert!(matches!(err, NativeExecError::IncompatibleBinary { .. }));

    let _ = fs::remove_file(&pe_path);
    let _ = fs::remove_file(&wasm_path);
}

#[tokio::test]
async fn inspects_real_elf_binary_on_linux() {
    if !cfg!(target_os = "linux") {
        return;
    }
    let current_exe = std::env::current_exe().expect("current_exe");
    let meta = vorqex_native_engine::inspect_binary(&current_exe).expect("inspect elf");
    assert!(matches!(
        meta.format,
        BinaryFormat::ElfExecutable | BinaryFormat::ElfSharedObject
    ));
    assert!(meta.is_executable);
    assert!(meta.is_compatible_with(&OsFamily::Linux, &CpuArch::current()));
}
