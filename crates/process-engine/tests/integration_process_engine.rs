//! Integration & security tests for Phase 5: Process Engine.

use std::sync::Arc;
use std::time::Duration;

use vorqex_core::os::{OsAdapter, WindowsAdapter};
use vorqex_core::{ComponentState, CoreEngine, EventBus, OperatingMode, VorqexConfig};
use vorqex_process_engine::{
    LogStream, ProcessEngine, ProcessError, ProcessSpec, ProcessState, RestartPolicy,
};
use vorqex_security::IsolationProfile;

fn shell_spec(id: &str, name: &str, script: &str) -> ProcessSpec {
    if cfg!(windows) {
        ProcessSpec::new(id, name, "cmd").with_args(["/C", script])
    } else {
        ProcessSpec::new(id, name, "/bin/sh").with_args(["-c", script])
    }
}

#[tokio::test]
async fn captures_stdout_stderr_and_enforces_env_isolation() {
    let core = CoreEngine::new(VorqexConfig::for_mode(OperatingMode::Nano)).expect("core");
    let engine = ProcessEngine::for_mode(
        OperatingMode::Nano,
        core.os().capabilities(),
        core.events().clone(),
    );

    // inherit_env is false by default; child should see EXPLICIT_VAR but not host PATH/HOME
    let script = if cfg!(windows) {
        "echo out=%EXPLICIT_VAR% & echo err_line 1>&2"
    } else {
        "echo out=$EXPLICIT_VAR home=$HOME; echo err_line >&2"
    };

    let spec = shell_spec("env-test", "env-check", script).with_env("EXPLICIT_VAR", "vorqex_ok");
    engine.start_process(spec).await.expect("start process");

    // Wait briefly for the short-lived process to finish and flush piped logs
    tokio::time::sleep(Duration::from_millis(200)).await;

    let logs = engine.logs("env-test", 20).await.expect("get logs");
    assert!(
        logs.iter()
            .any(|l| l.stream == LogStream::Stdout && l.line.contains("out=vorqex_ok")),
        "expected stdout with explicit env var, got: {logs:?}"
    );
    if !cfg!(windows) {
        assert!(
            logs.iter()
                .any(|l| l.stream == LogStream::Stdout && l.line.contains("home=") && !l.line.contains("home=/")),
            "host HOME should not leak when inherit_env=false, got: {logs:?}"
        );
    }
    assert!(
        logs.iter()
            .any(|l| l.stream == LogStream::Stderr && l.line.contains("err_line")),
        "expected stderr line, got: {logs:?}"
    );
}

#[tokio::test]
async fn supervises_crash_recovery_with_restart_policy() {
    let core = CoreEngine::new(VorqexConfig::for_mode(OperatingMode::Nano)).expect("core");
    let engine = ProcessEngine::for_mode(
        OperatingMode::Nano,
        core.os().capabilities(),
        core.events().clone(),
    );

    let spec = shell_spec("crash-loop", "crasher", "exit 1").with_restart_policy(
        RestartPolicy::OnFailure {
            max_restarts: 2,
            backoff_ms: 25,
            max_backoff_ms: 50,
        },
    );

    engine.start_process(spec).await.expect("start crasher");

    // Wait for 2 restarts + final transition to Failed
    for _ in 0..40 {
        let info = engine.status("crash-loop").await.expect("status");
        if matches!(info.state, ProcessState::Failed { .. }) {
            assert_eq!(info.restart_count, 2);
            return;
        }
        tokio::time::sleep(Duration::from_millis(30)).await;
    }

    let final_info = engine.status("crash-loop").await.expect("status");
    panic!("expected process to exhaust restarts and fail, got: {final_info:?}");
}

#[tokio::test]
async fn core_engine_shutdown_stops_all_running_processes_cleanly() {
    let core = CoreEngine::new(VorqexConfig::for_mode(OperatingMode::Lite)).expect("core");
    let proc_engine = Arc::new(ProcessEngine::for_mode(
        OperatingMode::Lite,
        core.os().capabilities(),
        core.events().clone(),
    ));

    core.register_component(Arc::clone(&proc_engine) as Arc<dyn vorqex_core::LifecycleComponent>)
        .await
        .expect("register");
    core.start().await.expect("start");

    let health = core.lifecycle().check_health().await;
    assert_eq!(health.get("process-engine"), Some(&ComponentState::Running));

    let sleep_cmd = if cfg!(windows) {
        "ping -n 30 127.0.0.1 > nul"
    } else {
        "sleep 30"
    };
    let info = proc_engine
        .start_process(shell_spec("long-worker", "worker", sleep_cmd))
        .await
        .expect("start long worker");
    assert!(matches!(info.state, ProcessState::Running { .. }));

    // CoreEngine shutdown must stop all supervised child processes
    core.shutdown().await.expect("shutdown");

    let after = proc_engine.status("long-worker").await.expect("status");
    assert!(
        matches!(after.state, ProcessState::Stopped { .. }),
        "expected Stopped after CoreEngine shutdown, got: {:?}",
        after.state
    );
}

#[tokio::test]
async fn security_rejects_unsupported_isolation_profile() {
    let win_caps = WindowsAdapter.capabilities();
    let engine = ProcessEngine::new(4, win_caps, EventBus::new(16));

    let mut bad_iso = IsolationProfile::strict_rootless();
    bad_iso.require_seccomp = true;

    let mut spec = shell_spec("seccomp-on-win", "bad", "echo hi");
    spec.isolation = bad_iso;

    let err = engine
        .start_process(spec)
        .await
        .expect_err("must reject Linux seccomp on Windows matrix");
    assert!(matches!(err, ProcessError::SecurityViolation { .. }));
}
