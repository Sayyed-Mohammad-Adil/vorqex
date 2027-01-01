//! Bounded asynchronous event bus for internal VORQEX platform communication.

use std::sync::Arc;
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::{SystemTime, UNIX_EPOCH};

use serde::{Deserialize, Serialize};
use tokio::sync::broadcast;

/// Typed platform events published on the [`EventBus`].
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum PlatformEvent {
    /// Core engine finished starting all registered components.
    EngineStarted {
        /// Active operating mode.
        mode: String,
        /// Active OS adapter identifier.
        os_adapter: String,
    },
    /// Core engine initiated graceful shutdown.
    EngineStopping,
    /// Core engine completed graceful shutdown.
    EngineStopped,
    /// A lifecycle component transitioned between states.
    ComponentStateChanged {
        /// Component name.
        component: String,
        /// New state label.
        state: String,
    },
    /// A background task was submitted.
    TaskSubmitted {
        /// Unique task ID.
        task_id: String,
        /// Human-readable task name.
        name: String,
    },
    /// A background task completed successfully.
    TaskCompleted {
        /// Unique task ID.
        task_id: String,
    },
    /// A background task failed.
    TaskFailed {
        /// Unique task ID.
        task_id: String,
        /// Failure reason.
        error: String,
    },
    /// A policy decision was evaluated.
    PolicyEvaluated {
        /// Action evaluated.
        action: String,
        /// Whether the policy allowed the action.
        allowed: bool,
    },
    /// Custom extension event for plugins or downstream engines.
    Custom {
        /// Event topic.
        topic: String,
        /// JSON payload string.
        payload: String,
    },
}

/// Metadata envelope wrapping every published [`PlatformEvent`].
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct EventEnvelope {
    /// Monotonically increasing sequence number.
    pub sequence: u64,
    /// Unix timestamp in milliseconds.
    pub timestamp_ms: u64,
    /// Component or subsystem that emitted the event.
    pub source: String,
    /// Event payload.
    pub event: PlatformEvent,
}

/// Bounded broadcast event bus sized from `VorqexConfig.channel_capacity`.
#[derive(Debug, Clone)]
pub struct EventBus {
    sender: broadcast::Sender<EventEnvelope>,
    sequence: Arc<AtomicU64>,
    capacity: usize,
}

impl EventBus {
    /// Creates a new bounded [`EventBus`] with the given channel capacity (minimum 1).
    #[must_use]
    pub fn new(capacity: usize) -> Self {
        let cap = capacity.max(1);
        let (sender, _rx) = broadcast::channel(cap);
        Self {
            sender,
            sequence: Arc::new(AtomicU64::new(1)),
            capacity: cap,
        }
    }

    /// Returns the configured bounded capacity.
    #[must_use]
    pub const fn capacity(&self) -> usize {
        self.capacity
    }

    /// Publishes an event and returns its assigned [`EventEnvelope`].
    pub fn publish(&self, source: impl Into<String>, event: PlatformEvent) -> EventEnvelope {
        let sequence = self.sequence.fetch_add(1, Ordering::Relaxed);
        let timestamp_ms = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map_or(0, |d| u64::try_from(d.as_millis()).unwrap_or(u64::MAX));

        let envelope = EventEnvelope {
            sequence,
            timestamp_ms,
            source: source.into(),
            event,
        };

        // Ignoring send error when there are zero active subscribers.
        let _ = self.sender.send(envelope.clone());
        envelope
    }

    /// Subscribes to future events emitted on this bus.
    #[must_use]
    pub fn subscribe(&self) -> broadcast::Receiver<EventEnvelope> {
        self.sender.subscribe()
    }

    /// Returns the number of active subscribers.
    #[must_use]
    pub fn subscriber_count(&self) -> usize {
        self.sender.receiver_count()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[tokio::test]
    async fn publishes_and_delivers_ordered_events() {
        let bus = EventBus::new(16);
        let mut rx = bus.subscribe();

        let e1 = bus.publish("core", PlatformEvent::EngineStopping);
        let e2 = bus.publish("core", PlatformEvent::EngineStopped);

        assert_eq!(e1.sequence, 1);
        assert_eq!(e2.sequence, 2);

        let r1 = rx.recv().await.expect("receive e1");
        let r2 = rx.recv().await.expect("receive e2");
        assert_eq!(r1.event, PlatformEvent::EngineStopping);
        assert_eq!(r2.event, PlatformEvent::EngineStopped);
    }
}
