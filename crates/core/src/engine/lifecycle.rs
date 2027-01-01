//! Ordered component lifecycle management (register, start, health check, graceful stop).

use std::collections::BTreeMap;
use std::future::Future;
use std::pin::Pin;
use std::sync::Arc;

use serde::{Deserialize, Serialize};
use tokio::sync::RwLock;

use crate::engine::events::{EventBus, PlatformEvent};
use crate::error::{Result, VorqexError};

/// Boxed future type for object-safe async lifecycle methods without extra macro dependencies.
pub type BoxFuture<'a, T> = Pin<Box<dyn Future<Output = T> + Send + 'a>>;

/// Lifecycle state of a managed platform component.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ComponentState {
    /// Registered but not yet started.
    Registered,
    /// Startup in progress.
    Starting,
    /// Active and healthy.
    Running,
    /// Active but degraded.
    Degraded(String),
    /// Graceful shutdown in progress.
    Stopping,
    /// Cleanly stopped.
    Stopped,
    /// Failed during startup or operation.
    Failed(String),
}

impl ComponentState {
    /// Short state label for events and telemetry.
    #[must_use]
    pub const fn label(&self) -> &'static str {
        match self {
            Self::Registered => "registered",
            Self::Starting => "starting",
            Self::Running => "running",
            Self::Degraded(_) => "degraded",
            Self::Stopping => "stopping",
            Self::Stopped => "stopped",
            Self::Failed(_) => "failed",
        }
    }
}

/// Async lifecycle contract implemented by VORQEX subsystems.
pub trait LifecycleComponent: Send + Sync {
    /// Unique component name.
    fn name(&self) -> &'static str;

    /// Starts the component.
    fn start(&self) -> BoxFuture<'_, Result<()>>;

    /// Performs a lightweight health check.
    fn health_check(&self) -> BoxFuture<'_, Result<()>> {
        Box::pin(async { Ok(()) })
    }

    /// Gracefully stops the component.
    fn stop(&self) -> BoxFuture<'_, Result<()>>;
}

/// Coordinates ordered startup, health checks, and reverse-order graceful shutdown.
pub struct LifecycleManager {
    components: RwLock<Vec<Arc<dyn LifecycleComponent>>>,
    states: RwLock<BTreeMap<String, ComponentState>>,
    events: EventBus,
}

impl LifecycleManager {
    /// Creates a new [`LifecycleManager`] connected to the given [`EventBus`].
    #[must_use]
    pub fn new(events: EventBus) -> Self {
        Self {
            components: RwLock::new(Vec::new()),
            states: RwLock::new(BTreeMap::new()),
            events,
        }
    }

    /// Registers a component in startup order.
    pub async fn register(&self, component: Arc<dyn LifecycleComponent>) -> Result<()> {
        let name = component.name().to_owned();
        let mut states = self.states.write().await;
        if states.contains_key(&name) {
            return Err(VorqexError::Lifecycle {
                component: name,
                reason: "component already registered".to_owned(),
            });
        }
        self.components.write().await.push(component);
        states.insert(name.clone(), ComponentState::Registered);
        drop(states);
        self.emit_state(&name, &ComponentState::Registered);
        Ok(())
    }

    /// Starts all registered components in registration order.
    pub async fn start_all(&self) -> Result<()> {
        let components = self.components.read().await.clone();
        for comp in components {
            let name = comp.name().to_owned();
            self.set_state(&name, ComponentState::Starting).await;
            match comp.start().await {
                Ok(()) => self.set_state(&name, ComponentState::Running).await,
                Err(err) => {
                    self.set_state(&name, ComponentState::Failed(err.to_string()))
                        .await;
                    return Err(VorqexError::Lifecycle {
                        component: name,
                        reason: err.to_string(),
                    });
                }
            }
        }
        Ok(())
    }

    /// Runs health checks across all registered components and returns their states.
    pub async fn check_health(&self) -> BTreeMap<String, ComponentState> {
        let components = self.components.read().await.clone();
        for comp in components {
            let name = comp.name().to_owned();
            match comp.health_check().await {
                Ok(()) => self.set_state(&name, ComponentState::Running).await,
                Err(err) => {
                    self.set_state(&name, ComponentState::Degraded(err.to_string()))
                        .await;
                }
            }
        }
        self.snapshot().await
    }

    /// Stops all registered components in reverse registration order.
    pub async fn stop_all(&self) -> Result<()> {
        let components = self.components.read().await.clone();
        let mut first_err: Option<VorqexError> = None;

        for comp in components.into_iter().rev() {
            let name = comp.name().to_owned();
            self.set_state(&name, ComponentState::Stopping).await;
            match comp.stop().await {
                Ok(()) => self.set_state(&name, ComponentState::Stopped).await,
                Err(err) => {
                    self.set_state(&name, ComponentState::Failed(err.to_string()))
                        .await;
                    if first_err.is_none() {
                        first_err = Some(VorqexError::Lifecycle {
                            component: name,
                            reason: err.to_string(),
                        });
                    }
                }
            }
        }

        first_err.map_or(Ok(()), Err)
    }

    /// Returns a snapshot of all component states.
    pub async fn snapshot(&self) -> BTreeMap<String, ComponentState> {
        self.states.read().await.clone()
    }

    async fn set_state(&self, name: &str, state: ComponentState) {
        self.states
            .write()
            .await
            .insert(name.to_owned(), state.clone());
        self.emit_state(name, &state);
    }

    fn emit_state(&self, name: &str, state: &ComponentState) {
        self.events.publish(
            "lifecycle",
            PlatformEvent::ComponentStateChanged {
                component: name.to_owned(),
                state: state.label().to_owned(),
            },
        );
    }
}

#[cfg(test)]
mod tests {
    use std::sync::Mutex;

    use super::*;

    struct TestComp {
        name: &'static str,
        log: Arc<Mutex<Vec<String>>>,
    }

    impl LifecycleComponent for TestComp {
        fn name(&self) -> &'static str {
            self.name
        }
        fn start(&self) -> BoxFuture<'_, Result<()>> {
            let log = Arc::clone(&self.log);
            let name = self.name;
            Box::pin(async move {
                log.lock().expect("lock").push(format!("start:{name}"));
                Ok(())
            })
        }
        fn stop(&self) -> BoxFuture<'_, Result<()>> {
            let log = Arc::clone(&self.log);
            let name = self.name;
            Box::pin(async move {
                log.lock().expect("lock").push(format!("stop:{name}"));
                Ok(())
            })
        }
    }

    #[tokio::test]
    async fn starts_in_order_and_stops_in_reverse_order() {
        let log = Arc::new(Mutex::new(Vec::new()));
        let bus = EventBus::new(32);
        let mgr = LifecycleManager::new(bus);

        mgr.register(Arc::new(TestComp {
            name: "alpha",
            log: Arc::clone(&log),
        }))
        .await
        .expect("register alpha");
        mgr.register(Arc::new(TestComp {
            name: "beta",
            log: Arc::clone(&log),
        }))
        .await
        .expect("register beta");

        mgr.start_all().await.expect("start_all");
        mgr.stop_all().await.expect("stop_all");

        let recorded = log.lock().expect("lock").clone();
        assert_eq!(
            recorded,
            vec!["start:alpha", "start:beta", "stop:beta", "stop:alpha"]
        );
    }
}
