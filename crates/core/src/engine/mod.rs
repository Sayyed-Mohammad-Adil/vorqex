//! Core Platform Engine (`vorqex_core::engine`).
//!
//! Integrates the bounded Event Bus, versioned State Store, Lifecycle Manager,
//! bounded Task Manager, Policy Engine, and Cross-Platform OS Abstraction Layer.

pub mod events;
pub mod lifecycle;
pub mod policy;
pub mod state;
pub mod tasks;

use std::sync::Arc;

use crate::config::VorqexConfig;
use crate::error::Result;
use crate::mode::OperatingMode;
use crate::os::{OsAdapter, current_os_adapter};

pub use events::{EventBus, EventEnvelope, PlatformEvent};
pub use lifecycle::{BoxFuture, ComponentState, LifecycleComponent, LifecycleManager};
pub use policy::{PolicyContext, PolicyDecision, PolicyEngine, PolicyRule};
pub use state::{StateEntry, StateStore};
pub use tasks::{TaskManager, TaskRecord, TaskStatus};

/// Unified Core Platform Engine backing `vorqex-agent` and future VORQEX services.
pub struct CoreEngine {
    config: VorqexConfig,
    os: Box<dyn OsAdapter>,
    events: EventBus,
    state: StateStore,
    lifecycle: LifecycleManager,
    tasks: TaskManager,
    policy: PolicyEngine,
}

impl CoreEngine {
    /// Constructs a [`CoreEngine`] using the host's native [`OsAdapter`].
    pub fn new(config: VorqexConfig) -> Result<Self> {
        Self::with_os_adapter(config, current_os_adapter())
    }

    /// Constructs a [`CoreEngine`] with an explicit [`OsAdapter`] (ideal for cross-OS testing).
    pub fn with_os_adapter(config: VorqexConfig, os: Box<dyn OsAdapter>) -> Result<Self> {
        config.validate()?;

        let events = EventBus::new(config.channel_capacity);
        let state = StateStore::new(default_state_capacity(config.mode));
        let lifecycle = LifecycleManager::new(events.clone());
        let tasks = TaskManager::new(default_task_concurrency(config.mode), events.clone());
        let policy = PolicyEngine::with_defaults(config.rootless, os.capabilities(), events.clone());

        Ok(Self {
            config,
            os,
            events,
            state,
            lifecycle,
            tasks,
            policy,
        })
    }

    /// Returns the active platform configuration.
    #[must_use]
    pub const fn config(&self) -> &VorqexConfig {
        &self.config
    }

    /// Returns the active cross-platform OS adapter.
    #[must_use]
    pub fn os(&self) -> &dyn OsAdapter {
        self.os.as_ref()
    }

    /// Returns the bounded event bus.
    #[must_use]
    pub const fn events(&self) -> &EventBus {
        &self.events
    }

    /// Returns the bounded versioned state store.
    #[must_use]
    pub const fn state(&self) -> &StateStore {
        &self.state
    }

    /// Returns the component lifecycle manager.
    #[must_use]
    pub const fn lifecycle(&self) -> &LifecycleManager {
        &self.lifecycle
    }

    /// Returns the bounded task manager.
    #[must_use]
    pub const fn tasks(&self) -> &TaskManager {
        &self.tasks
    }

    /// Returns the policy engine.
    #[must_use]
    pub const fn policy(&self) -> &PolicyEngine {
        &self.policy
    }

    /// Registers a lifecycle component with the engine.
    pub async fn register_component(&self, component: Arc<dyn LifecycleComponent>) -> Result<()> {
        self.lifecycle.register(component).await
    }

    /// Starts all registered components, records engine metadata in state, and emits `EngineStarted`.
    pub async fn start(&self) -> Result<()> {
        self.lifecycle.start_all().await?;
        let _ = self.state.put("engine/status", "running")?;
        let _ = self.state.put("engine/mode", self.config.mode.as_str())?;
        let _ = self.state.put("engine/os_adapter", self.os.adapter_name())?;

        self.events.publish(
            "core-engine",
            PlatformEvent::EngineStarted {
                mode: self.config.mode.to_string(),
                os_adapter: self.os.adapter_name().to_owned(),
            },
        );
        Ok(())
    }

    /// Gracefully stops all components in reverse order and emits shutdown events.
    pub async fn shutdown(&self) -> Result<()> {
        self.events
            .publish("core-engine", PlatformEvent::EngineStopping);
        let _ = self.state.put("engine/status", "stopping")?;

        let result = self.lifecycle.stop_all().await;

        let _ = self.state.put("engine/status", "stopped");
        self.events
            .publish("core-engine", PlatformEvent::EngineStopped);
        result
    }
}

const fn default_state_capacity(mode: OperatingMode) -> usize {
    match mode {
        OperatingMode::Nano => 512,
        OperatingMode::Lite => 2_048,
        OperatingMode::Standard => 8_192,
        OperatingMode::Full => 32_768,
        OperatingMode::Enterprise => 131_072,
    }
}

const fn default_task_concurrency(mode: OperatingMode) -> usize {
    match mode {
        OperatingMode::Nano => 2,
        OperatingMode::Lite => 4,
        OperatingMode::Standard => 16,
        OperatingMode::Full => 32,
        OperatingMode::Enterprise => 128,
    }
}
