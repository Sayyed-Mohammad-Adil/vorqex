//! Dual-path security audit logger: emits live `EventBus` events and persists to `MetadataStore`.

use std::sync::Arc;
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::{SystemTime, UNIX_EPOCH};

use vorqex_core::{EventBus, PlatformEvent};
use vorqex_database::{AuditRecord, MetadataStore};

/// Emits structured security audit events to the live [`EventBus`] and optionally persists
/// them to [`MetadataStore`] when a database backend is active.
pub struct AuditLogger {
    events: EventBus,
    store: Option<Arc<dyn MetadataStore>>,
    seq: AtomicU64,
}

impl AuditLogger {
    /// Creates a new [`AuditLogger`] connected to `events` and an optional `store`.
    #[must_use]
    pub fn new(events: EventBus, store: Option<Arc<dyn MetadataStore>>) -> Self {
        Self {
            events,
            store,
            seq: AtomicU64::new(1),
        }
    }

    /// Records a security audit event and returns the created [`AuditRecord`].
    pub fn record(
        &self,
        actor: impl Into<String>,
        action: impl Into<String>,
        target: impl Into<String>,
        outcome: impl Into<String>,
        details_json: impl Into<String>,
    ) -> AuditRecord {
        let id = format!("aud-{}", self.seq.fetch_add(1, Ordering::Relaxed));
        let timestamp_ms = i64::try_from(
            SystemTime::now()
                .duration_since(UNIX_EPOCH)
                .map_or(0, |d| d.as_millis()),
        )
        .unwrap_or(i64::MAX);

        let record = AuditRecord {
            id,
            actor: actor.into(),
            action: action.into(),
            target: target.into(),
            outcome: outcome.into(),
            details_json: details_json.into(),
            timestamp_ms,
        };

        if let Some(ref store) = self.store {
            let _ = store.append_audit(&record);
        }

        let payload = serde_json::to_string(&record).unwrap_or_else(|_| "{}".to_owned());
        self.events.publish(
            "security-audit",
            PlatformEvent::Custom {
                topic: "security.audit".to_owned(),
                payload,
            },
        );

        record
    }
}
