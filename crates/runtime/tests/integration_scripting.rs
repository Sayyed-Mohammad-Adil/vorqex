//! Integration tests for Phase 11: Scripting Runtimes (JS/TS, Python, PHP, Ruby, Lua, Perl, R, Julia, Haskell, OCaml).

use std::fs;
use std::path::PathBuf;
use std::sync::Arc;
use std::time::Duration;

use vorqex_core::{EventBus, OperatingMode, current_os_adapter};
use vorqex_process_engine::{LogStream, ProcessEngine, RestartPolicy};
use vorqex_runtime::{find_python_venv, register_scripting_adapters};
use vorqex_runtime_manager::{AppExecutionRequest, RuntimeManager, RuntimeRegistry};
use vorqex_security::IsolationProfile;

fn temp_dir(name: &str) -> PathBuf {
    std::env::temp_dir().join(format!("vorqex_script_{name}_{}", std::process::id()))
}

#[test]
fn registers_all_twelve_scripting_runtimes_lazily_and_resolves_entrypoints() {
    let registry = RuntimeRegistry::new();
    register_scripting_adapters(&registry);

    let list = registry.list(false).expect("list without probing");
    assert_eq!(list.len(), 12);
    assert!(list.iter().all(|s| s.availability.is_none()));

    // Verify Node.js package.json "main" detection & auto-detection
    let node_dir = temp_dir("node");
    let _ = fs::remove_dir_all(&node_dir);
    fs::create_dir_all(&node_dir).expect("mkdir");
    fs::write(
        node_dir.join("package.json"),
        r#"{"name":"demo","main":"src/server.js"}"#,
    )
    .expect("write package.json");
    let detected = registry.detect_project_runtimes(&node_dir).expect("detect");
    assert!(detected.iter().any(|d| d.id == "nodejs"));

    // Verify Python virtualenv detection
    let py_dir = temp_dir("py");
    let _ = fs::remove_dir_all(&py_dir);
    let venv_bin = if cfg!(windows) {
        py_dir.join(".venv/Scripts")
    } else {
        py_dir.join(".venv/bin")
    };
    fs::create_dir_all(&venv_bin).expect("mkdir venv");
    let py_exe = venv_bin.join(if cfg!(windows) { "python.exe" } else { "python" });
    fs::write(&py_exe, "").expect("write dummy venv python");
    assert_eq!(find_python_venv(&py_dir), Some(py_exe));

    let _ = fs::remove_dir_all(&node_dir);
    let _ = fs::remove_dir_all(&py_dir);
}

#[tokio::test]
async fn executes_real_python_script_through_runtime_manager_when_installed() {
    let adapter = current_os_adapter();
    let events = EventBus::new(16);
    let procs = Arc::new(ProcessEngine::for_mode(
        OperatingMode::Nano,
        adapter.capabilities(),
        events.clone(),
    ));
    let mgr = RuntimeManager::with_builtins(Arc::clone(&procs), events, None);
    register_scripting_adapters(mgr.registry());

    if !mgr
        .registry()
        .check_availability("python")
        .expect("probe python")
        .is_installed()
    {
        return;
    }

    let dir = temp_dir("py_exec");
    let _ = fs::remove_dir_all(&dir);
    fs::create_dir_all(&dir).expect("mkdir");
    fs::write(dir.join("pyproject.toml"), "[project]\nname = \"demo\"\n").expect("write toml");
    fs::write(dir.join("main.py"), "print('vorqex-python-ok')\n").expect("write main.py");

    mgr.execute_app(AppExecutionRequest {
        app_id: "py-app-1",
        name: "py-demo",
        runtime: "auto",
        project_dir: &dir,
        entrypoint: None,
        args: &[],
        restart_policy: RestartPolicy::Never,
        isolation: IsolationProfile::strict_rootless(),
    })
    .await
    .expect("execute python app");

    let mut logs = Vec::new();
    for _ in 0..60 {
        logs = procs.logs("py-app-1", 10).await.expect("logs");
        if logs
            .iter()
            .any(|l| l.stream == LogStream::Stdout && l.line.contains("vorqex-python-ok"))
        {
            break;
        }
        tokio::time::sleep(Duration::from_millis(50)).await;
    }
    assert!(
        logs.iter()
            .any(|l| l.stream == LogStream::Stdout && l.line.contains("vorqex-python-ok")),
        "expected python stdout, got: {logs:?}"
    );

    let _ = fs::remove_dir_all(&dir);
}
