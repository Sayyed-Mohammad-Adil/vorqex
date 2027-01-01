//! Optional caching abstraction (`CacheStore`) with a bounded, TTL-aware
//! offline-first in-memory implementation (`BoundedMemoryCache`).

use std::collections::BTreeMap;
use std::sync::RwLock;
use std::time::{Duration, Instant};

/// Abstract cache interface (implemented by [`BoundedMemoryCache`] and optional Redis adapters).
pub trait CacheStore: Send + Sync {
    /// Retrieves a cached value if present and not expired.
    fn get(&self, key: &str) -> Option<String>;

    /// Stores a value with an optional TTL.
    fn set(&self, key: String, value: String, ttl: Option<Duration>);

    /// Removes a key from the cache.
    fn delete(&self, key: &str);

    /// Returns the number of active entries currently stored.
    fn len(&self) -> usize;

    /// Returns `true` if the cache is empty.
    fn is_empty(&self) -> bool {
        self.len() == 0
    }
}

struct CacheEntry {
    value: String,
    expires_at: Option<Instant>,
}

/// Bounded, thread-safe, TTL-aware in-memory cache requiring zero external services.
pub struct BoundedMemoryCache {
    max_entries: usize,
    entries: RwLock<BTreeMap<String, CacheEntry>>,
}

impl BoundedMemoryCache {
    /// Creates a new [`BoundedMemoryCache`] capped at `max_entries` (minimum 1).
    #[must_use]
    pub fn new(max_entries: usize) -> Self {
        Self {
            max_entries: max_entries.max(1),
            entries: RwLock::new(BTreeMap::new()),
        }
    }
}

impl CacheStore for BoundedMemoryCache {
    fn get(&self, key: &str) -> Option<String> {
        let now = Instant::now();
        let expired = {
            let guard = self.entries.read().ok()?;
            let entry = guard.get(key)?;
            if entry.expires_at.is_some_and(|exp| now >= exp) {
                true
            } else {
                return Some(entry.value.clone());
            }
        };

        if expired && let Ok(mut guard) = self.entries.write() {
            guard.remove(key);
        }
        None
    }

    fn set(&self, key: String, value: String, ttl: Option<Duration>) {
        if let Ok(mut guard) = self.entries.write() {
            let now = Instant::now();
            // Evict expired entries first before checking capacity.
            guard.retain(|_, v| v.expires_at.is_none_or(|exp| now < exp));

            if !guard.contains_key(&key) && guard.len() >= self.max_entries {
                if let Some(first_key) = guard.keys().next().cloned() {
                    guard.remove(&first_key);
                }
            }

            let expires_at = ttl.map(|d| now + d);
            guard.insert(key, CacheEntry { value, expires_at });
        }
    }

    fn delete(&self, key: &str) {
        if let Ok(mut guard) = self.entries.write() {
            guard.remove(key);
        }
    }

    fn len(&self) -> usize {
        self.entries.read().map_or(0, |g| g.len())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn enforces_capacity_and_ttl() {
        let cache = BoundedMemoryCache::new(2);
        cache.set("k1".to_owned(), "v1".to_owned(), None);
        cache.set("k2".to_owned(), "v2".to_owned(), None);
        cache.set("k3".to_owned(), "v3".to_owned(), None);
        assert_eq!(cache.len(), 2);

        cache.set(
            "temp".to_owned(),
            "gone".to_owned(),
            Some(Duration::from_nanos(1)),
        );
        std::thread::sleep(Duration::from_millis(2));
        assert_eq!(cache.get("temp"), None);
    }
}
