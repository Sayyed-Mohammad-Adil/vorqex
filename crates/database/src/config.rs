//! Validated configuration for SQLite, optional PostgreSQL, and optional Redis/memory cache.

use std::path::PathBuf;

use serde::{Deserialize, Serialize};
use vorqex_core::OperatingMode;

use crate::error::{DatabaseError, Result};

/// Maximum permitted PostgreSQL connection pool size to prevent unbounded resource usage.
pub const MAX_POOL_CONNECTIONS: u32 = 256;

/// Primary metadata database backend selection.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "backend", rename_all = "lowercase")]
pub enum DatabaseBackend {
    /// No persistent database (default in Nano mode).
    None,
    /// Embedded SQLite file (or `:memory:` for ephemeral/testing deployments).
    Sqlite {
        /// Path to the SQLite database file.
        path: PathBuf,
    },
    /// Centralized PostgreSQL database (Enterprise / multi-node control plane).
    Postgres {
        /// Connection URL (`postgres://...` or `postgresql://...`).
        url: String,
        /// Maximum pool connections (`1..=256`).
        max_connections: u32,
    },
}

/// Optional caching backend selection.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "cache", rename_all = "lowercase")]
pub enum CacheBackend {
    /// Caching disabled.
    Disabled,
    /// Bounded, TTL-aware in-memory cache (offline-first, zero external daemon).
    InMemory {
        /// Maximum cached entries.
        max_entries: usize,
    },
    /// Optional Redis cache for distributed deployments.
    Redis {
        /// Redis connection URL (`redis://...` or `rediss://...`).
        url: String,
    },
}

/// Complete configuration for the VORQEX Database Engine.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct DatabaseConfig {
    /// Primary metadata store backend.
    pub database: DatabaseBackend,
    /// Optional cache backend.
    pub cache: CacheBackend,
}

impl DatabaseConfig {
    /// Returns the recommended lightweight [`DatabaseConfig`] for an [`OperatingMode`].
    #[must_use]
    pub fn for_mode(mode: OperatingMode, data_dir: &std::path::Path) -> Self {
        match mode {
            OperatingMode::Nano => Self {
                database: DatabaseBackend::None,
                cache: CacheBackend::Disabled,
            },
            OperatingMode::Lite => Self {
                database: DatabaseBackend::Sqlite {
                    path: data_dir.join("vorqex.db"),
                },
                cache: CacheBackend::InMemory { max_entries: 512 },
            },
            OperatingMode::Standard | OperatingMode::Full | OperatingMode::Enterprise => Self {
                database: DatabaseBackend::Sqlite {
                    path: data_dir.join("vorqex.db"),
                },
                cache: CacheBackend::InMemory { max_entries: 4_096 },
            },
        }
    }

    /// Validates configuration invariants.
    pub fn validate(&self) -> Result<()> {
        match &self.database {
            DatabaseBackend::None => {}
            DatabaseBackend::Sqlite { path } => {
                if path.as_os_str().is_empty() {
                    return Err(DatabaseError::InvalidConfig(
                        "sqlite path must not be empty".to_owned(),
                    ));
                }
            }
            DatabaseBackend::Postgres {
                url,
                max_connections,
            } => {
                if !(url.starts_with("postgres://") || url.starts_with("postgresql://")) {
                    return Err(DatabaseError::InvalidConfig(
                        "postgres url must start with postgres:// or postgresql://".to_owned(),
                    ));
                }
                if *max_connections == 0 || *max_connections > MAX_POOL_CONNECTIONS {
                    return Err(DatabaseError::InvalidConfig(format!(
                        "postgres max_connections must be between 1 and {MAX_POOL_CONNECTIONS}"
                    )));
                }
            }
        }

        match &self.cache {
            CacheBackend::Disabled => {}
            CacheBackend::InMemory { max_entries } => {
                if *max_entries == 0 {
                    return Err(DatabaseError::InvalidConfig(
                        "in-memory cache max_entries must be at least 1".to_owned(),
                    ));
                }
            }
            CacheBackend::Redis { url } => {
                if !(url.starts_with("redis://") || url.starts_with("rediss://")) {
                    return Err(DatabaseError::InvalidConfig(
                        "redis url must start with redis:// or rediss://".to_owned(),
                    ));
                }
            }
        }

        Ok(())
    }
}
