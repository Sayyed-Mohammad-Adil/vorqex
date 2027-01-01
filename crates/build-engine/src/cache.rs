//! Bounded, tamper-checked content-addressed build cache.

use std::collections::BTreeMap;
use std::fs;
use std::path::PathBuf;
use std::time::{SystemTime, UNIX_EPOCH};

use serde::{Deserialize, Serialize};
use vorqex_security::{SbomManifest, SignedArtifact, sha256_hex};

use crate::error::{BuildError, Result};
use crate::plan::BuildEcosystem;

/// A single compiled artifact produced by a build.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct BuiltArtifact {
    /// Artifact filename.
    pub name: String,
    /// Absolute or project-relative path on disk.
    pub path: PathBuf,
    /// File size in bytes.
    pub size_bytes: u64,
    /// Lowercase hex SHA-256 digest.
    pub sha256: String,
}

/// Cached build entry indexed by deterministic project fingerprint.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct BuildCacheEntry {
    /// Source tree SHA-256 fingerprint.
    pub fingerprint: String,
    /// Ecosystem that produced this build.
    pub ecosystem: BuildEcosystem,
    /// Produced artifacts with verified SHA-256 hashes.
    pub artifacts: Vec<BuiltArtifact>,
    /// Generated SBOM manifest.
    pub sbom: SbomManifest,
    /// Optional Ed25519 signed attestations.
    pub attestations: Vec<SignedArtifact>,
    /// Cache insertion timestamp (Unix ms).
    pub cached_at_ms: u64,
}

/// Bounded local JSON-indexed build cache verifying artifact integrity on every lookup.
pub struct BuildCache {
    index_path: PathBuf,
    max_entries: usize,
}

impl BuildCache {
    /// Creates a [`BuildCache`] rooted in `cache_dir` with at most `max_entries` cached builds.
    #[must_use]
    pub fn new(cache_dir: impl Into<PathBuf>, max_entries: usize) -> Self {
        Self {
            index_path: cache_dir.into().join("build_cache_index.json"),
            max_entries: max_entries.max(1),
        }
    }

    /// Looks up `fingerprint` and verifies every referenced artifact still exists on disk
    /// with an intact SHA-256 digest. Returns `None` if missing or tampered.
    pub fn lookup_verified(&self, fingerprint: &str) -> Result<Option<BuildCacheEntry>> {
        let index = self.load_index()?;
        let Some(entry) = index.get(fingerprint).cloned() else {
            return Ok(None);
        };

        // Re-verify every artifact's SHA-256 digest on disk before trusting cache hit
        for art in &entry.artifacts {
            let Ok(bytes) = fs::read(&art.path) else {
                return Ok(None);
            };
            if sha256_hex(&bytes) != art.sha256 {
                return Ok(None);
            }
        }

        Ok(Some(entry))
    }

    /// Stores a [`BuildCacheEntry`], evicting the oldest entry if `max_entries` is reached.
    pub fn store(&self, mut entry: BuildCacheEntry) -> Result<()> {
        let mut index = self.load_index()?;
        entry.cached_at_ms = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map_or(0, |d| u64::try_from(d.as_millis()).unwrap_or(u64::MAX));

        if !index.contains_key(&entry.fingerprint)
            && index.len() >= self.max_entries
            && let Some(oldest_key) = index
                .iter()
                .min_by_key(|(_, v)| v.cached_at_ms)
                .map(|(k, _)| k.clone())
        {
            index.remove(&oldest_key);
        }

        index.insert(entry.fingerprint.clone(), entry);
        self.save_index(&index)
    }

    fn load_index(&self) -> Result<BTreeMap<String, BuildCacheEntry>> {
        if !self.index_path.is_file() {
            return Ok(BTreeMap::new());
        }
        let raw = fs::read_to_string(&self.index_path)
            .map_err(|e| BuildError::io(&self.index_path, e))?;
        serde_json::from_str(&raw).map_err(|e| BuildError::Cache(e.to_string()))
    }

    fn save_index(&self, index: &BTreeMap<String, BuildCacheEntry>) -> Result<()> {
        if let Some(parent) = self.index_path.parent()
            && !parent.as_os_str().is_empty()
        {
            fs::create_dir_all(parent).map_err(|e| BuildError::io(parent, e))?;
        }
        let encoded =
            serde_json::to_string_pretty(index).map_err(|e| BuildError::Cache(e.to_string()))?;
        fs::write(&self.index_path, encoded).map_err(|e| BuildError::io(&self.index_path, e))
    }
}
