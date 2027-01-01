//! Integration & security tests for Phase 14: Container Engine (OCI v1.2 & Cross-Platform Isolation).

use std::fs;
use std::path::PathBuf;
use std::sync::Arc;
use std::time::Duration;

use vorqex_container_engine::{
    BindMount, ContainerBackend, ContainerEngine, ContainerError, ContainerSpec, ContainerState,
    OCI_RUNTIME_SPEC_VERSION, OciSpec,
};
use vorqex_core::os::{OsAdapter, WindowsAdapter};
use vorqex_core::{CoreEngine, EventBus, OperatingMode, VorqexConfig, current_os_adapter};
use vorqex_process_engine::{LogStream, ProcessEngine};
use vorqex_security::IsolationProfile;

fn temp_state_dir(name: &str) -> PathBuf {
    std::env::temp_dir().join(format!("vorqex_ctr_{name}_{}", std::process::id()))
}

#[tokio::test]
async fn creates_oci_v1_2_bundle_runs_container_captures_logs_and_cleans_up() {
    let state_dir = temp_state_dir("lifecycle");
    let _ = fs::remove_dir_all(&state_dir);

    let adapter = current_os_adapter();
    let events = EventBus::new(32);
    let procs = Arc::new(ProcessEngine::for_mode(
        OperatingMode::Standard,
        adapter.capabilities(),
        events.clone(),
    ));
    let engine = ContainerEngine::for_mode(
        OperatingMode::Standard,
        &state_dir,
        1000,
        adapter.capabilities(),
        procs,
        events,
    );

    let (cmd, args) = if cfg!(windows) {
        ("cmd", vec!["/C", "echo vorqex-oci-container-ok"])
    } else {
        ("/bin/sh", vec!["-c", "echo vorqex-oci-container-ok"])
    };

    let mut spec = ContainerSpec::new("web-1", "web-api", "alpine:3.20", cmd).with_args(args);
    spec.memory_limit_mb = Some(128);
    spec.cpu_quota_millicores = Some(500);

    let created = engine.create(spec).await.expect("create container");
    assert_eq!(created.state, ContainerState::Created);
    assert_eq!(created.oci_version, OCI_RUNTIME_SPEC_VERSION);
    assert!(created.rootless);

    // Verify real OCI config.json on disk
    let config_path = created.bundle_dir.join("config.json");
    assert!(config_path.is_file());
    let oci: OciSpec =
        serde_json::from_str(&fs::read_to_string(&config_path).expect("read config.json"))
            .expect("parse OCI config.json");
    assert_eq!(oci.oci_version, "1.2.0");
    assert!(oci.process.no_new_privileges);
    assert!(oci.root.readonly);
    assert_eq!(oci.process.capabilities.bounding, Vec::<String>::new());
    let linux = oci.linux.expect("linux section");
    assert_eq!(
        linux.resources.expect("resources").memory.expect("mem").limit,
        128 * 1024 * 1024
    );

    // Start container and capture stdout logs
    engine.start("web-1").await.expect("start container");
    tokio::time::sleep(Duration::from_millis(200)).await;

    let logs = engine.logs("web-1", 10).await.expect("logs");
    assert!(
        logs.iter()
            .any(|l| l.stream == LogStream::Stdout && l.line.contains("vorqex-oci-container-ok")),
        "expected container stdout, got: {logs:?}"
    );

    // Remove container and verify OCI bundle cleanup
    let bundle_dir = created.bundle_dir.clone();
    engine.remove("web-1").await.expect("remove container");
    assert!(!bundle_dir.exists());

    let _ = fs::remove_dir_all(&state_dir);
}

#[tokio::test]
async fn security_rejects_mount_traversal_and_cross_os_isolation_violations() {
    let state_dir = temp_state_dir("security");
    let _ = fs::remove_dir_all(&state_dir);

    let win_caps = WindowsAdapter.capabilities();
    let events = EventBus::new(16);
    let procs = Arc::new(ProcessEngine::for_mode(
        OperatingMode::Standard,
        win_caps.clone(),
        events.clone(),
    ));
    let engine = ContainerEngine::for_mode(
        OperatingMode::Standard,
        &state_dir,
        1000,
        win_caps,
        procs,
        events,
    );
    assert_eq!(engine.select_backend(), ContainerBackend::WindowsJob);

    // 1. Mount path traversal must be rejected
    let mut bad_mount = ContainerSpec::new("bad-mnt", "evil", "alpine:3.20", "sh");
    bad_mount.mounts.push(BindMount {
        source: PathBuf::from("/tmp"),
        destination: "/data/../../etc".to_owned(),
        read_only: true,
    });
    assert!(matches!(
        engine.create(bad_mount).await,
        Err(ContainerError::InvalidSpec(_))
    ));

    // 2. Requesting Linux seccomp on Windows capability matrix must fail
    let mut bad_seccomp = ContainerSpec::new("bad-sec", "evil", "alpine:3.20", "sh");
    let mut iso = IsolationProfile::strict_rootless();
    iso.require_seccomp = true;
    bad_seccomp.isolation = iso;
    assert!(matches!(
        engine.create(bad_seccomp).await,
        Err(ContainerError::SecurityViolation { .. })
    ));

    let _ = fs::remove_dir_all(&state_dir);
}

#[tokio::test]
async fn core_engine_shutdown_stops_running_containers() {
    let state_dir = temp_state_dir("shutdown");
    let _ = fs::remove_dir_all(&state_dir);

    let core = CoreEngine::new(VorqexConfig::for_mode(OperatingMode::Standard)).expect("core");
    let procs = Arc::new(ProcessEngine::for_mode(
        OperatingMode::Standard,
        core.os().capabilities(),
        core.events().clone(),
    ));
    let containers = Arc::new(ContainerEngine::for_mode(
        OperatingMode::Standard,
        &state_dir,
        1000,
        core.os().capabilities(),
        Arc::clone(&procs),
        core.events().clone(),
    ));

    core.register_component(Arc::clone(&procs) as Arc<dyn vorqex_core::LifecycleComponent>)
        .await
        .expect("register procs");
    core.register_component(Arc::clone(&containers) as Arc<dyn vorqex_core::LifecycleComponent>)
        .await
        .expect("register containers");
    core.start().await.expect("start core");

    let (cmd, args) = if cfg!(windows) {
        ("cmd", vec!["/C", "ping -n 30 127.0.0.1 > nul"])
    } else {
        ("/bin/sh", vec!["-c", "sleep 30"])
    };
    let spec = ContainerSpec::new("svc-1", "long-svc", "alpine:3.20", cmd).with_args(args);
    containers.create(spec).await.expect("create");
    let running = containers.start("svc-1").await.expect("start");
    assert!(matches!(running.state, ContainerState::Running { .. }));

    core.shutdown().await.expect("shutdown core");
    let after = containers.inspect("svc-1").await.expect("inspect");
    assert!(matches!(after.state, ContainerState::Stopped { .. }));

    let _ = fs::remove_dir_all(&state_dir);
}
