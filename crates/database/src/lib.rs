//! **VORQEX Database Engine** (`vorqex-database`).
//!
//! Provides embedded SQLite metadata persistence (with WAL, schema migrations,
//! indexing, atomic online backup, and verified recovery), backend-agnostic
//! [`MetadataStore`] and [`CacheStore`] traits, and [`CoreEngine`](vorqex_core::CoreEngine)
//! lifecycle integration.

pub mod cache;
pub mod config;
pub mod error;
pub mod migrations;
pub mod models;
#[cfg(feature = "sqlite")]
pub mod sqlite;
pub mod store;

use std::sync::{Arc, RwLock};

use tracing::info;
use vorqex_core::engine::{BoxFuture, LifecycleComponent};

pub use cache::{BoundedMemoryCache, CacheStore};
pub use config::{CacheBackend, DatabaseBackend, DatabaseConfig};
pub use error::{DatabaseError, Result};
pub use migrations::{LATEST_SCHEMA_VERSION, Migration, SQLITE_MIGRATIONS};
pub use models::{
    ApplicationRecord, AuditRecord, ClusterMetadataRecord, DeploymentRecord, MetricSample,
    PermissionRecord, RuntimeConfigRecord, ServerRecord, UserRecord,
};
#[cfg(feature = "sqlite")]
pub use sqlite::SqliteStore;
pub use store::MetadataStore;

/// Managed database engine integrating with [`vorqex_core::CoreEngine`].
pub struct DatabaseEngine {
    config: DatabaseConfig,
    store: RwLock<Option<Arc<dyn MetadataStore>>>,
    cache: Option<Arc<dyn CacheStore>>,
}

impl DatabaseEngine {
    /// Creates a new [`DatabaseEngine`] after validating `config`.
    pub fn new(config: DatabaseConfig) -> Result<Self> {
        config.validate()?;

        let cache: Option<Arc<dyn CacheStore>> = match &config.cache {
            CacheBackend::Disabled => None,
            CacheBackend::InMemory { max_entries } => {
                Some(Arc::new(BoundedMemoryCache::new(*max_entries)))
            }
            CacheBackend::Redis { .. } => {
                return Err(DatabaseError::BackendUnavailable(
                    "Redis adapter requires enterprise network driver (not enabled in standalone build)"
                        .to_owned(),
                ));
            }
        };

        Ok(Self {
            config,
            store: RwLock::new(None),
            cache,
        })
    }

    /// Returns the active [`DatabaseConfig`].
    #[must_use]
    pub const fn config(&self) -> &DatabaseConfig {
        &self.config
    }

    /// Returns the active [`MetadataStore`], if configured and started.
    #[must_use]
    pub fn store(&self) -> Option<Arc<dyn MetadataStore>> {
        self.store.read().ok().and_then(|g| g.clone())
    }

    /// Returns the optional [`CacheStore`], if enabled.
    #[must_use]
    pub fn cache(&self) -> Option<Arc<dyn CacheStore>> {
        self.cache.clone()
    }

    /// Initializes the configured database backend synchronously.
    pub fn open_store(&self) -> Result<()> {
        let opened: Option<Arc<dyn MetadataStore>> = match &self.config.database {
            DatabaseBackend::None => None,
            DatabaseBackend::Sqlite { path } => {
                #[cfg(feature = "sqlite")]
                {
                    let store = if path.as_os_str() == ":memory:" {
                        SqliteStore::open_in_memory()?
                    } else {
                        SqliteStore::open(path)?
                    };
                    info!(
                        path = %path.display(),
                        schema_version = store.schema_version()?,
                        "sqlite metadata store ready"
                    );
                    Some(Arc::new(store))
                }
                #[cfg(not(feature = "sqlite"))]
                {
                    let _ = path;
                    return Err(DatabaseError::BackendUnavailable(
                        "sqlite feature is disabled".to_owned(),
                    ));
                }
            }
            DatabaseBackend::Postgres { .. } => {
                return Err(DatabaseError::BackendUnavailable(
                    "PostgreSQL adapter is configured for enterprise control-plane deployments"
                        .to_owned(),
                ));
            }
        };

        let mut guard = self.store.write().map_err(|_| DatabaseError::LockPoisoned)?;
        *guard = opened;
        Ok(())
    }
}

impl LifecycleComponent for DatabaseEngine {
    fn name(&self) -> &'static str {
        "database-engine"
    }

    fn start(&self) -> BoxFuture<'_, vorqex_core::Result<()>> {
        Box::pin(async move {
            self.open_store().map_err(vorqex_core::VorqexError::from)?;
            Ok(())
        })
    }

    fn health_check(&self) -> BoxFuture<'_, vorqex_core::Result<()>> {
        Box::pin(async move {
            if let Some(store) = self.store() {
                store
                    .integrity_check()
                    .map_err(vorqex_core::VorqexError::from)?;
            }
            Ok(())
        })
    }

    fn stop(&self) -> BoxFuture<'_, vorqex_core::Result<()>> {
        Box::pin(async move {
            if let Ok(mut guard) = self.store.write() {
                *guard = None;
            }
            Ok(())
        })
    }
}
