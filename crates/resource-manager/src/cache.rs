//! **Intelligent Cache Manager** (Master Spec Section 5.7).
//!
//! Byte-bounded, TTL-aware LRU cache that automatically shrinks its memory footprint
//! in response to [`ResourcePressureLevel`] signals.

use std::collections::{HashMap, VecDeque};
use std::time::{Duration, Instant};

use crate::pressure::ResourcePressureLevel;

#[derive(Debug, Clone)]
struct CacheEntry {
    value: Vec<u8>,
    expires_at: Instant,
}

/// Pressure-aware, byte-bounded LRU + TTL cache.
#[derive(Debug)]
pub struct IntelligentCacheManager {
    max_bytes: usize,
    current_bytes: usize,
    entries: HashMap<String, CacheEntry>,
    lru_order: VecDeque<String>,
    hits: u64,
    misses: u64,
}

impl IntelligentCacheManager {
    /// Creates a new cache capped at `max_bytes`.
    #[must_use]
    pub fn new(max_bytes: usize) -> Self {
        Self {
            max_bytes: max_bytes.max(1024),
            current_bytes: 0,
            entries: HashMap::new(),
            lru_order: VecDeque::new(),
            hits: 0,
            misses: 0,
        }
    }

    /// Inserts or replaces an entry with `ttl`. Evicts oldest entries if over `max_bytes`.
    pub fn put(&mut self, key: impl Into<String>, value: Vec<u8>, ttl: Duration) -> bool {
        let key = key.into();
        let entry_bytes = key.len() + value.len();
        if entry_bytes > self.max_bytes {
            return false;
        }
        self.remove(&key);
        while self.current_bytes + entry_bytes > self.max_bytes {
            if !self.evict_oldest() {
                break;
            }
        }
        self.current_bytes += entry_bytes;
        self.entries.insert(
            key.clone(),
            CacheEntry {
                value,
                expires_at: Instant::now() + ttl,
            },
        );
        self.lru_order.push_back(key);
        true
    }

    /// Looks up a key, updating LRU recency and discarding expired entries.
    pub fn get(&mut self, key: &str) -> Option<&[u8]> {
        let expired = self
            .entries
            .get(key)
            .is_some_and(|e| Instant::now() >= e.expires_at);
        if expired {
            self.remove(key);
            self.misses += 1;
            return None;
        }
        if self.entries.contains_key(key) {
            self.hits += 1;
            if let Some(pos) = self.lru_order.iter().position(|k| k == key) {
                if let Some(k) = self.lru_order.remove(pos) {
                    self.lru_order.push_back(k);
                }
            }
            self.entries.get(key).map(|e| e.value.as_slice())
        } else {
            self.misses += 1;
            None
        }
    }

    /// Removes a specific key.
    pub fn remove(&mut self, key: &str) {
        if let Some(old) = self.entries.remove(key) {
            self.current_bytes = self
                .current_bytes
                .saturating_sub(key.len() + old.value.len());
            if let Some(pos) = self.lru_order.iter().position(|k| k == key) {
                self.lru_order.remove(pos);
            }
        }
    }

    /// Evicts entries proactively according to host [`ResourcePressureLevel`].
    ///
    /// - `Elevated`: shrink to 75% of `max_bytes`
    /// - `High`: shrink to 40% of `max_bytes`
    /// - `Critical`: clear all cached bytes immediately
    pub fn shrink_for_pressure(&mut self, level: ResourcePressureLevel) {
        let target_bytes = match level {
            ResourcePressureLevel::Normal => self.max_bytes,
            ResourcePressureLevel::Elevated => (self.max_bytes * 3) / 4,
            ResourcePressureLevel::High => (self.max_bytes * 2) / 5,
            ResourcePressureLevel::Critical => 0,
        };
        while self.current_bytes > target_bytes {
            if !self.evict_oldest() {
                break;
            }
        }
    }

    /// Current bytes held in cache.
    #[must_use]
    pub const fn current_bytes(&self) -> usize {
        self.current_bytes
    }

    /// Number of entries currently cached.
    #[must_use]
    pub fn len(&self) -> usize {
        self.entries.len()
    }

    /// Returns `true` when cache has no entries.
    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.entries.is_empty()
    }

    /// Cache hit count.
    #[must_use]
    pub const fn hits(&self) -> u64 {
        self.hits
    }

    /// Cache miss count.
    #[must_use]
    pub const fn misses(&self) -> u64 {
        self.misses
    }

    fn evict_oldest(&mut self) -> bool {
        let Some(oldest) = self.lru_order.pop_front() else {
            return false;
        };
        if let Some(entry) = self.entries.remove(&oldest) {
            self.current_bytes = self
                .current_bytes
                .saturating_sub(oldest.len() + entry.value.len());
        }
        true
    }
}
