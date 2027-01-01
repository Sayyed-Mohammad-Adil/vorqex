//! Integration & security tests for Phase 2: Core Engine & Cross-Platform OS Abstraction Layer.

use std::sync::Arc;

use vorqex_core::engine::BoxFuture;
use vorqex_core::os::{AndroidAdapter, BsdAdapter, BsdVariant, MacOsAdapter, WindowsAdapter};
use vorqex_core::{
    ComponentState, CoreEngine, LifecycleComponent, OperatingMode, OsCapability, PlatformEvent,
    PolicyContext, Result, TaskStatus, VorqexConfig, VorqexError,
};

struct HeartbeatComponent;

impl LifecycleComponent for HeartbeatComponent {
    fn name(&self) -> &'static str {
        "heartbeat"
    }
    fn start(&self) -> BoxFuture<'_, Result<()>> {
        Box::pin(async { Ok(()) })
    }
    fn stop(&self) -> BoxFuture<'_, Result<()>> {
        Box::pin(async { Ok(()) })
    }
}

#[tokio::test]
async fn core_engine_full_lifecycle_events_state_and_tasks() {
    let config = VorqexConfig::for_mode(OperatingMode::Nano);
    let engine = CoreEngine::new(config).expect("construct CoreEngine");
    let mut rx = engine.events().subscribe();

    engine
        .register_component(Arc::new(HeartbeatComponent))
        .await
        .expect("register component");

    engine.start().await.expect("start engine");

    // Verify state updated
    assert_eq!(
        engine.state().get("engine/status").map(|e| e.value),
        Some("running".to_owned())
    );

    // Verify health check reports Running
    let health = engine.lifecycle().check_health().await;
    assert_eq!(health.get("heartbeat"), Some(&ComponentState::Running));

    // Verify bounded task execution
    let (task_id, handle) = engine
        .tasks()
        .spawn("self-check", async { Ok(()) })
        .await
        .expect("spawn task");
    handle.await.expect("join").expect("task ok");
    assert_eq!(
        engine.tasks().get(&task_id).await.map(|r| r.status),
        Some(TaskStatus::Succeeded)
    );

    engine.shutdown().await.expect("shutdown engine");
    assert_eq!(
        engine.state().get("engine/status").map(|e| e.value),
        Some("stopped".to_owned())
    );

    // Drain events and verify EngineStarted and EngineStopped were emitted
    let mut saw_started = false;
    let mut saw_stopped = false;
    while let Ok(env) = rx.try_recv() {
        match env.event {
            PlatformEvent::EngineStarted { .. } => saw_started = true,
            PlatformEvent::EngineStopped => saw_stopped = true,
            _ => {}
        }
    }
    assert!(saw_started, "expected EngineStarted event");
    assert!(saw_stopped, "expected EngineStopped event");
}

#[tokio::test]
async fn security_policy_enforces_rootless_and_cross_os_capability_boundaries() {
    // Test across Windows, macOS, FreeBSD, and Android adapters
    let adapters: Vec<Box<dyn vorqex_core::OsAdapter>> = vec![
        Box::new(WindowsAdapter),
        Box::new(MacOsAdapter),
        Box::new(BsdAdapter::new(BsdVariant::FreeBsd)),
        Box::new(AndroidAdapter),
    ];

    for adapter in adapters {
        let cfg = VorqexConfig::for_mode(OperatingMode::Lite);
        let engine = CoreEngine::with_os_adapter(cfg, adapter).expect("construct engine");

        // Privileged execution must be denied by default rootless policy
        let priv_action = PolicyContext::new("runtime.exec").with_privilege(true);
        assert!(matches!(
            engine.policy().evaluate(&priv_action),
            Err(VorqexError::PolicyDenied { .. })
        ));

        // Linux cgroups v2 must be denied on non-Linux adapters
        let cgroup_action =
            PolicyContext::new("isolation.cgroup").with_capability(OsCapability::CgroupsV2);
        assert!(matches!(
            engine.policy().evaluate(&cgroup_action),
            Err(VorqexError::PolicyDenied { .. })
        ));

        // Rootless native process signaling is allowed on all supported OSes
        let signal_action =
            PolicyContext::new("process.signal").with_capability(OsCapability::NativeProcessSignals);
        assert!(engine.policy().evaluate(&signal_action).is_ok());
    }
}
