//! Bounded, thread-safe, versioned in-memory state store for Core Platform metadata.

use std::collections::BTreeMap;
use std::sync::{Arc, RwLock};
use std::time::{SystemTime, UNIX_EPOCH};

use serde::{Deserialize, Serialize};

use crate::error::{Result, VorqexError};

/// A single versioned entry in the [`StateStore`].
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct StateEntry {
    /// Key name.
    pub key: String,
    /// Stored value (typically JSON or structured string).
    pub value: String,
    /// Monotonically increasing entry revision.
    pub revision: u64,
    /// Last update Unix timestamp in milliseconds.
    pub updated_at_ms: u64,
}

/// Thread-safe, bounded key-value state store with monotonic revisions.
#[derive(Debug, Clone)]
pub struct StateStore {
    inner: Arc<RwLock<BTreeMap<String, StateEntry>>>,
    max_entries: usize,
}

impl StateStore {
    /// Creates a new [`StateStore`] bounded to `max_entries` keys.
    #[must_use]
    pub fn new(max_entries: usize) -> Self {
        Self {
            inner: Arc::new(RwLock::new(BTreeMap::new())),
            max_entries: max_entries.max(1),
        }
    }

    /// Returns the configured maximum entry limit.
    #[must_use]
    pub const fn max_entries(&self) -> usize {
        self.max_entries
    }

    /// Inserts or updates a key, returning its updated [`StateEntry`].
    ///
    /// Fails with [`VorqexError::CapacityExceeded`] if inserting a new key would
    /// exceed `max_entries`.
    pub fn put(&self, key: impl Into<String>, value: impl Into<String>) -> Result<StateEntry> {
        let key = key.into();
        if key.trim().is_empty() {
            return Err(VorqexError::Validation(
                "state key must not be empty".to_owned(),
            ));
        }

        let mut guard = self
            .inner
            .write()
            .map_err(|_| VorqexError::Init("state store lock poisoned".to_owned()))?;

        let existing_rev = guard.get(&key).map(|e| e.revision);
        if existing_rev.is_none() && guard.len() >= self.max_entries {
            return Err(VorqexError::CapacityExceeded {
                resource: "state_store".to_owned(),
                limit: self.max_entries,
            });
        }

        let entry = StateEntry {
            key: key.clone(),
            value: value.into(),
            revision: existing_rev.unwrap_or(0) + 1,
            updated_at_ms: now_ms(),
        };
        guard.insert(key, entry.clone());
        Ok(entry)
    }

    /// Retrieves a key if present.
    #[must_use]
    pub fn get(&self, key: &str) -> Option<StateEntry> {
        self.inner.read().ok()?.get(key).cloned()
    }

    /// Removes a key, returning the removed entry if it existed.
    #[must_use]
    pub fn delete(&self, key: &str) -> Option<StateEntry> {
        self.inner.write().ok()?.remove(key)
    }

    /// Lists all entries whose keys start with `prefix`.
    #[must_use]
    pub fn list_prefix(&self, prefix: &str) -> Vec<StateEntry> {
        self.inner.read().map_or_else(
            |_| Vec::new(),
            |guard| {
                guard
                    .iter()
                    .filter(|(k, _)| k.starts_with(prefix))
                    .map(|(_, v)| v.clone())
                    .collect()
            },
        )
    }

    /// Returns the number of stored entries.
    #[must_use]
    pub fn len(&self) -> usize {
        self.inner.read().map_or(0, |g| g.len())
    }

    /// Returns `true` if no entries are stored.
    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.len() == 0
    }
}

fn now_ms() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |d| u64::try_from(d.as_millis()).unwrap_or(u64::MAX))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn enforces_capacity_and_increments_revisions() {
        let store = StateStore::new(2);
        let e1 = store.put("app/a", "running").expect("put a");
        assert_eq!(e1.revision, 1);

        let e1_upd = store.put("app/a", "stopped").expect("update a");
        assert_eq!(e1_upd.revision, 2);

        store.put("app/b", "running").expect("put b");
        let err = store
            .put("app/c", "running")
            .expect_err("must enforce max_entries");
        assert!(matches!(err, VorqexError::CapacityExceeded { .. }));

        assert_eq!(store.list_prefix("app/").len(), 2);
        assert!(store.delete("app/a").is_some());
        assert_eq!(store.len(), 1);
    }
}
