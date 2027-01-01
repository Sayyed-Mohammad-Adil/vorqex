//! Integration tests for Phase 7: Runtime Manager & Lazy Runtime Loader.

use std::collections::BTreeMap;
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::time::Duration;

use vorqex_core::{EventBus, OperatingMode, current_os_adapter};
use vorqex_database::{MetadataStore, SqliteStore};
use vorqex_process_engine::{LogStream, ProcessEngine, RestartPolicy};
use vorqex_runtime_manager::{
    AppExecutionRequest, Result, RuntimeAdapter, RuntimeAvailability, RuntimeDescriptor,
    RuntimeEcosystem, RuntimeError, RuntimeLaunchPlan, RuntimeManager,
};
use vorqex_security::IsolationProfile;

struct CountingMockAdapter {
    descriptor: RuntimeDescriptor,
    probe_calls: Arc<AtomicUsize>,
    installed: bool,
}

impl RuntimeAdapter for CountingMockAdapter {
    fn descriptor(&self) -> &RuntimeDescriptor {
        &self.descriptor
    }

    fn probe_availability(&self) -> RuntimeAvailability {
        self.probe_calls.fetch_add(1, Ordering::Relaxed);
        if self.installed {
            RuntimeAvailability::Installed {
                binary_path: PathBuf::from(if cfg!(windows) { "cmd" } else { "/bin/sh" }),
                version: Some("1.0.0-test".to_owned()),
            }
        } else {
            RuntimeAvailability::NotInstalled {
                install_hint: "run: xrun runtime install mock".to_owned(),
            }
        }
    }

    fn prepare_launch(
        &self,
        project_dir: &Path,
        entrypoint: Option<&str>,
        _args: &[String],
    ) -> Result<RuntimeLaunchPlan> {
        let script = entrypoint.unwrap_or("echo runtime-manager-ok");
        let (program, args) = if cfg!(windows) {
            ("cmd".to_owned(), vec!["/C".to_owned(), script.to_owned()])
        } else {
            ("/bin/sh".to_owned(), vec!["-c".to_owned(), script.to_owned()])
        };
        Ok(RuntimeLaunchPlan {
            program,
            args,
            env: BTreeMap::new(),
            working_dir: project_dir.to_path_buf(),
        })
    }
}

#[tokio::test]
async fn lazy_probing_caches_results_and_auto_detects_and_launches_app() {
    let dir = std::env::temp_dir().join(format!("vorqex_rt_test_{}", std::process::id()));
    let _ = fs::remove_dir_all(&dir);
    fs::create_dir_all(&dir).expect("mkdir");
    fs::write(dir.join("mock.proj"), "demo").expect("write marker");

    let adapter = current_os_adapter();
    let events = EventBus::new(32);
    let store: Arc<dyn MetadataStore> =
        Arc::new(SqliteStore::open_in_memory().expect("open sqlite"));
    let procs = Arc::new(ProcessEngine::for_mode(
        OperatingMode::Lite,
        adapter.capabilities(),
        events.clone(),
    ));
    let mgr = RuntimeManager::with_builtins(Arc::clone(&procs), events, Some(Arc::clone(&store)));

    let probe_calls = Arc::new(AtomicUsize::new(0));
    mgr.register_adapter(Arc::new(CountingMockAdapter {
        descriptor: RuntimeDescriptor {
            id: "mock-rt".to_owned(),
            display_name: "Mock Runtime".to_owned(),
            ecosystem: RuntimeEcosystem::Custom,
            markers: vec!["mock.proj".to_owned()],
            probe_binaries: vec![],
            install_hint: "install mock".to_owned(),
        },
        probe_calls: Arc::clone(&probe_calls),
        installed: true,
    }))
    .expect("register mock");

    // Lazy loader guarantee: registration must NOT trigger any host probe
    assert_eq!(probe_calls.load(Ordering::Relaxed), 0);

    // Universal Execution API with runtime = "auto"
    let info = mgr
        .execute_app(AppExecutionRequest {
            app_id: "mock-app-1",
            name: "demo-app",
            runtime: "auto",
            project_dir: &dir,
            entrypoint: Some("echo universal-runtime-ok"),
            args: &[],
            restart_policy: RestartPolicy::Never,
            isolation: IsolationProfile::strict_rootless(),
        })
        .await
        .expect("execute_app");
    assert_eq!(info.id, "mock-app-1");

    // Probed exactly once and cached
    assert_eq!(probe_calls.load(Ordering::Relaxed), 1);
    let _ = mgr.check_and_record("mock-rt").expect("cached probe");
    assert_eq!(probe_calls.load(Ordering::Relaxed), 1);

    // Detected runtime version persisted to SQLite runtime_configs table
    let configs = store.list_runtime_configs().expect("list runtime configs");
    assert!(configs.iter().any(|c| c.runtime_name == "mock-rt" && c.version == "1.0.0-test"));

    tokio::time::sleep(Duration::from_millis(150)).await;
    let logs = procs.logs("mock-app-1", 10).await.expect("logs");
    assert!(
        logs.iter()
            .any(|l| l.stream == LogStream::Stdout && l.line.contains("universal-runtime-ok")),
        "expected stdout from launched runtime, got: {logs:?}"
    );

    let _ = fs::remove_dir_all(&dir);
}

#[tokio::test]
async fn returns_clear_not_installed_error_for_missing_runtime() {
    let adapter = current_os_adapter();
    let events = EventBus::new(16);
    let procs = Arc::new(ProcessEngine::for_mode(
        OperatingMode::Nano,
        adapter.capabilities(),
        events.clone(),
    ));
    let mgr = RuntimeManager::with_builtins(procs, events, None);

    mgr.register_adapter(Arc::new(CountingMockAdapter {
        descriptor: RuntimeDescriptor {
            id: "missing-rt".to_owned(),
            display_name: "Missing Runtime".to_owned(),
            ecosystem: RuntimeEcosystem::Additional,
            markers: vec![],
            probe_binaries: vec![],
            install_hint: "xrun runtime install missing-rt".to_owned(),
        },
        probe_calls: Arc::new(AtomicUsize::new(0)),
        installed: false,
    }))
    .expect("register");

    let err = mgr
        .execute_app(AppExecutionRequest {
            app_id: "fail-1",
            name: "fail",
            runtime: "missing-rt",
            project_dir: Path::new("."),
            entrypoint: None,
            args: &[],
            restart_policy: RestartPolicy::Never,
            isolation: IsolationProfile::strict_rootless(),
        })
        .await
        .expect_err("must report NotInstalled");
    assert!(matches!(err, RuntimeError::NotInstalled { .. }));
}
