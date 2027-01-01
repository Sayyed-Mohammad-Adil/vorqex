//! Lazy Runtime Loader and Registry (`RuntimeRegistry`).
//!
//! Stores registered [`RuntimeAdapter`] implementations without eagerly probing the host
//! filesystem or spawning toolchain checks until requested.

use std::collections::BTreeMap;
use std::path::Path;
use std::sync::{Arc, RwLock};

use serde::{Deserialize, Serialize};

use crate::adapter::{RuntimeAdapter, RuntimeAvailability, RuntimeDescriptor};
use crate::error::{Result, RuntimeError};

/// Summary view of a registered runtime and its (optionally cached) availability.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct RuntimeSummary {
    /// Static runtime descriptor.
    pub descriptor: RuntimeDescriptor,
    /// Last probed availability (`None` if not yet lazily probed).
    pub availability: Option<RuntimeAvailability>,
}

/// Thread-safe registry with lazy on-demand availability probing and caching.
#[derive(Default)]
pub struct RuntimeRegistry {
    adapters: RwLock<BTreeMap<String, Arc<dyn RuntimeAdapter>>>,
    availability_cache: RwLock<BTreeMap<String, RuntimeAvailability>>,
}

impl RuntimeRegistry {
    /// Creates an empty [`RuntimeRegistry`].
    #[must_use]
    pub fn new() -> Self {
        Self::default()
    }

    /// Registers a [`RuntimeAdapter`] without eagerly probing the host.
    pub fn register(&self, adapter: Arc<dyn RuntimeAdapter>) -> Result<()> {
        let id = adapter.descriptor().id.clone();
        let mut guard = self
            .adapters
            .write()
            .map_err(|_| RuntimeError::LockPoisoned)?;
        if guard.contains_key(&id) {
            return Err(RuntimeError::AlreadyRegistered(id));
        }
        guard.insert(id, adapter);
        Ok(())
    }

    /// Retrieves a registered [`RuntimeAdapter`] by ID.
    pub fn get(&self, id: &str) -> Result<Arc<dyn RuntimeAdapter>> {
        let guard = self
            .adapters
            .read()
            .map_err(|_| RuntimeError::LockPoisoned)?;
        guard
            .get(id)
            .cloned()
            .ok_or_else(|| RuntimeError::UnknownRuntime(id.to_owned()))
    }

    /// Lazily probes (or returns cached) availability for `id`.
    pub fn check_availability(&self, id: &str) -> Result<RuntimeAvailability> {
        if let Some(cached) = self
            .availability_cache
            .read()
            .map_err(|_| RuntimeError::LockPoisoned)?
            .get(id)
            .cloned()
        {
            return Ok(cached);
        }
        self.refresh_availability(id)
    }

    /// Forces a fresh host availability probe for `id` and updates the cache.
    pub fn refresh_availability(&self, id: &str) -> Result<RuntimeAvailability> {
        let adapter = self.get(id)?;
        let status = adapter.probe_availability();
        self.availability_cache
            .write()
            .map_err(|_| RuntimeError::LockPoisoned)?
            .insert(id.to_owned(), status.clone());
        Ok(status)
    }

    /// Detects all registered runtimes matching project markers in `project_dir`.
    pub fn detect_project_runtimes(&self, project_dir: &Path) -> Result<Vec<RuntimeDescriptor>> {
        let guard = self
            .adapters
            .read()
            .map_err(|_| RuntimeError::LockPoisoned)?;
        Ok(guard
            .values()
            .filter(|adapter| adapter.detect_project(project_dir))
            .map(|adapter| adapter.descriptor().clone())
            .collect())
    }

    /// Lists all registered runtimes; when `probe` is `true`, lazily probes uncached runtimes.
    pub fn list(&self, probe: bool) -> Result<Vec<RuntimeSummary>> {
        let adapters: Vec<Arc<dyn RuntimeAdapter>> = self
            .adapters
            .read()
            .map_err(|_| RuntimeError::LockPoisoned)?
            .values()
            .cloned()
            .collect();

        let mut summaries = Vec::with_capacity(adapters.len());
        for adapter in adapters {
            let desc = adapter.descriptor().clone();
            let availability = if probe {
                Some(self.check_availability(&desc.id)?)
            } else {
                self.availability_cache
                    .read()
                    .map_err(|_| RuntimeError::LockPoisoned)?
                    .get(&desc.id)
                    .cloned()
            };
            summaries.push(RuntimeSummary {
                descriptor: desc,
                availability,
            });
        }
        Ok(summaries)
    }
}
