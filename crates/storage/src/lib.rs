//! **VORQEX Storage Engine** (`vorqex-storage`).
//!
//! Provides rootless cross-platform named persistent volumes, quota enforcement,
//! disk usage measurement, and SHA-256 verified point-in-time snapshots and restores.

use std::collections::BTreeMap;
use std::fs;
use std::path::{Path, PathBuf};
use std::time::{SystemTime, UNIX_EPOCH};

use serde::{Deserialize, Serialize};
use tracing::info;
use vorqex_core::{EventBus, PlatformEvent};
use vorqex_security::sha256_hex;

/// Result alias using [`StorageError`].
pub type Result<T> = std::result::Result<T, StorageError>;

/// Errors returned by volume and snapshot operations.
#[derive(Debug, thiserror::Error)]
pub enum StorageError {
    /// Invalid volume or snapshot identifier.
    #[error("invalid storage identifier '{0}'")]
    InvalidName(String),

    /// Volume or snapshot already exists.
    #[error("{kind} '{name}' already exists")]
    AlreadyExists {
        /// Entity kind (`volume` or `snapshot`).
        kind: &'static str,
        /// Entity name.
        name: String,
    },

    /// Volume or snapshot was not found.
    #[error("{kind} '{name}' not found")]
    NotFound {
        /// Entity kind (`volume` or `snapshot`).
        kind: &'static str,
        /// Entity name.
        name: String,
    },

    /// Volume exceeds its configured storage quota.
    #[error("volume '{name}' exceeded quota ({used_bytes} > {quota_bytes} bytes)")]
    QuotaExceeded {
        /// Volume name.
        name: String,
        /// Current usage in bytes.
        used_bytes: u64,
        /// Configured quota in bytes.
        quota_bytes: u64,
    },

    /// Snapshot integrity verification failed prior to restore.
    #[error("snapshot '{snapshot}' integrity failed: {reason}")]
    IntegrityFailed {
        /// Snapshot identifier.
        snapshot: String,
        /// Failure reason.
        reason: String,
    },

    /// Filesystem I/O error.
    #[error("storage I/O error at {path}: {source}")]
    Io {
        /// Associated filesystem path.
        path: PathBuf,
        /// Underlying OS error.
        #[source]
        source: std::io::Error,
    },

    /// JSON metadata serialization error.
    #[error("storage metadata JSON error: {0}")]
    Json(#[from] serde_json::Error),
}

impl StorageError {
    fn io(path: impl Into<PathBuf>, source: std::io::Error) -> Self {
        Self::Io {
            path: path.into(),
            source,
        }
    }
}

/// Persistent named volume metadata.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct VolumeInfo {
    /// Unique volume name.
    pub name: String,
    /// Host path to volume data directory.
    pub data_path: PathBuf,
    /// Optional quota in MiB.
    pub quota_mb: Option<u64>,
    /// Current measured size on disk in bytes.
    pub used_bytes: u64,
    /// Creation timestamp (Unix ms).
    pub created_at_ms: u64,
}

/// Point-in-time verified snapshot metadata.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SnapshotInfo {
    /// Unique snapshot ID within the volume.
    pub id: String,
    /// Source volume name.
    pub volume_name: String,
    /// Snapshot creation timestamp (Unix ms).
    pub created_at_ms: u64,
    /// Number of files captured.
    pub file_count: usize,
    /// Total snapshot size in bytes.
    pub total_bytes: u64,
    /// Relative path -> lowercase hex SHA-256 digest for integrity verification.
    pub file_digests: BTreeMap<String, String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
struct VolumeMeta {
    name: String,
    quota_mb: Option<u64>,
    created_at_ms: u64,
}

/// Rootless cross-platform volume and snapshot manager.
pub struct StorageEngine {
    root_dir: PathBuf,
    events: EventBus,
}

impl StorageEngine {
    /// Opens or initializes a [`StorageEngine`] under `root_dir`.
    pub fn open(root_dir: impl Into<PathBuf>, events: EventBus) -> Result<Self> {
        let root_dir = root_dir.into();
        let vols = root_dir.join("volumes");
        let snaps = root_dir.join("snapshots");
        fs::create_dir_all(&vols).map_err(|e| StorageError::io(&vols, e))?;
        fs::create_dir_all(&snaps).map_err(|e| StorageError::io(&snaps, e))?;
        Ok(Self { root_dir, events })
    }

    /// Creates a new named persistent volume with an optional quota in MiB.
    pub fn create_volume(&self, name: &str, quota_mb: Option<u64>) -> Result<VolumeInfo> {
        validate_identifier(name)?;
        let vol_dir = self.volume_dir(name);
        if vol_dir.exists() {
            return Err(StorageError::AlreadyExists {
                kind: "volume",
                name: name.to_owned(),
            });
        }

        let data_dir = vol_dir.join("data");
        fs::create_dir_all(&data_dir).map_err(|e| StorageError::io(&data_dir, e))?;

        let meta = VolumeMeta {
            name: name.to_owned(),
            quota_mb,
            created_at_ms: now_ms(),
        };
        let meta_path = vol_dir.join("volume.json");
        fs::write(&meta_path, serde_json::to_string_pretty(&meta)?)
            .map_err(|e| StorageError::io(&meta_path, e))?;

        self.emit("storage.volume.created", name);
        info!(volume = name, quota_mb = ?quota_mb, "persistent volume created");
        Ok(VolumeInfo {
            name: meta.name,
            data_path: data_dir,
            quota_mb: meta.quota_mb,
            used_bytes: 0,
            created_at_ms: meta.created_at_ms,
        })
    }

    /// Inspects a volume, measuring its current disk usage.
    pub fn inspect_volume(&self, name: &str) -> Result<VolumeInfo> {
        validate_identifier(name)?;
        let vol_dir = self.volume_dir(name);
        let meta_path = vol_dir.join("volume.json");
        if !meta_path.is_file() {
            return Err(StorageError::NotFound {
                kind: "volume",
                name: name.to_owned(),
            });
        }
        let meta: VolumeMeta =
            serde_json::from_str(&fs::read_to_string(&meta_path).map_err(|e| StorageError::io(&meta_path, e))?)?;
        let data_path = vol_dir.join("data");
        let used_bytes = dir_size_bytes(&data_path)?;
        Ok(VolumeInfo {
            name: meta.name,
            data_path,
            quota_mb: meta.quota_mb,
            used_bytes,
            created_at_ms: meta.created_at_ms,
        })
    }

    /// Verifies that `name` is currently within its configured quota (if any).
    pub fn check_quota(&self, name: &str) -> Result<()> {
        let info = self.inspect_volume(name)?;
        if let Some(quota_mb) = info.quota_mb {
            let quota_bytes = quota_mb.saturating_mul(1024 * 1024);
            if info.used_bytes > quota_bytes {
                return Err(StorageError::QuotaExceeded {
                    name: name.to_owned(),
                    used_bytes: info.used_bytes,
                    quota_bytes,
                });
            }
        }
        Ok(())
    }

    /// Lists all named volumes.
    pub fn list_volumes(&self) -> Result<Vec<VolumeInfo>> {
        let vols_dir = self.root_dir.join("volumes");
        let mut out = Vec::new();
        for entry in fs::read_dir(&vols_dir)
            .map_err(|e| StorageError::io(&vols_dir, e))?
            .flatten()
        {
            if entry.path().is_dir() {
                let name = entry.file_name().to_string_lossy().into_owned();
                if let Ok(info) = self.inspect_volume(&name) {
                    out.push(info);
                }
            }
        }
        out.sort_by(|a, b| a.name.cmp(&b.name));
        Ok(out)
    }

    /// Deletes a named volume and its data directory.
    pub fn delete_volume(&self, name: &str) -> Result<()> {
        validate_identifier(name)?;
        let vol_dir = self.volume_dir(name);
        if !vol_dir.exists() {
            return Err(StorageError::NotFound {
                kind: "volume",
                name: name.to_owned(),
            });
        }
        fs::remove_dir_all(&vol_dir).map_err(|e| StorageError::io(&vol_dir, e))?;
        self.emit("storage.volume.deleted", name);
        Ok(())
    }

    /// Creates a SHA-256 verified point-in-time snapshot of `volume_name`.
    pub fn create_snapshot(&self, volume_name: &str, snapshot_id: &str) -> Result<SnapshotInfo> {
        validate_identifier(volume_name)?;
        validate_identifier(snapshot_id)?;
        let vol = self.inspect_volume(volume_name)?;

        let snap_dir = self.snapshot_dir(volume_name, snapshot_id);
        if snap_dir.exists() {
            return Err(StorageError::AlreadyExists {
                kind: "snapshot",
                name: snapshot_id.to_owned(),
            });
        }
        let snap_data = snap_dir.join("data");
        fs::create_dir_all(&snap_data).map_err(|e| StorageError::io(&snap_data, e))?;

        let mut file_digests = BTreeMap::new();
        let mut total_bytes = 0_u64;
        copy_and_hash_tree(
            &vol.data_path,
            &vol.data_path,
            &snap_data,
            &mut file_digests,
            &mut total_bytes,
        )?;

        let info = SnapshotInfo {
            id: snapshot_id.to_owned(),
            volume_name: volume_name.to_owned(),
            created_at_ms: now_ms(),
            file_count: file_digests.len(),
            total_bytes,
            file_digests,
        };
        let manifest_path = snap_dir.join("snapshot.json");
        fs::write(&manifest_path, serde_json::to_string_pretty(&info)?)
            .map_err(|e| StorageError::io(&manifest_path, e))?;

        self.emit("storage.snapshot.created", snapshot_id);
        Ok(info)
    }

    /// Verifies every file in `snapshot_id` against its recorded SHA-256 digest and restores it
    /// into `volume_name`.
    pub fn restore_snapshot(&self, volume_name: &str, snapshot_id: &str) -> Result<SnapshotInfo> {
        validate_identifier(volume_name)?;
        validate_identifier(snapshot_id)?;
        let vol = self.inspect_volume(volume_name)?;
        let snap_dir = self.snapshot_dir(volume_name, snapshot_id);
        let manifest_path = snap_dir.join("snapshot.json");
        if !manifest_path.is_file() {
            return Err(StorageError::NotFound {
                kind: "snapshot",
                name: snapshot_id.to_owned(),
            });
        }

        let info: SnapshotInfo = serde_json::from_str(
            &fs::read_to_string(&manifest_path).map_err(|e| StorageError::io(&manifest_path, e))?,
        )?;
        let snap_data = snap_dir.join("data");

        // Verify every file's SHA-256 BEFORE modifying the live volume
        for (rel, expected_hash) in &info.file_digests {
            let src = snap_data.join(rel);
            let bytes = fs::read(&src).map_err(|_| StorageError::IntegrityFailed {
                snapshot: snapshot_id.to_owned(),
                reason: format!("snapshot file '{rel}' missing"),
            })?;
            if sha256_hex(&bytes) != *expected_hash {
                return Err(StorageError::IntegrityFailed {
                    snapshot: snapshot_id.to_owned(),
                    reason: format!("SHA-256 mismatch for '{rel}'"),
                });
            }
        }

        // Clear live volume data and restore verified files
        if vol.data_path.exists() {
            fs::remove_dir_all(&vol.data_path).map_err(|e| StorageError::io(&vol.data_path, e))?;
        }
        fs::create_dir_all(&vol.data_path).map_err(|e| StorageError::io(&vol.data_path, e))?;

        for rel in info.file_digests.keys() {
            let src = snap_data.join(rel);
            let dst = vol.data_path.join(rel);
            if let Some(parent) = dst.parent() {
                fs::create_dir_all(parent).map_err(|e| StorageError::io(parent, e))?;
            }
            fs::copy(&src, &dst).map_err(|e| StorageError::io(&dst, e))?;
        }

        self.emit("storage.snapshot.restored", snapshot_id);
        Ok(info)
    }

    /// Returns the filesystem path of a snapshot's data directory.
    #[must_use]
    pub fn snapshot_data_path(&self, volume_name: &str, snapshot_id: &str) -> PathBuf {
        self.snapshot_dir(volume_name, snapshot_id).join("data")
    }

    fn volume_dir(&self, name: &str) -> PathBuf {
        self.root_dir.join("volumes").join(name)
    }

    fn snapshot_dir(&self, volume_name: &str, snapshot_id: &str) -> PathBuf {
        self.root_dir
            .join("snapshots")
            .join(volume_name)
            .join(snapshot_id)
    }

    fn emit(&self, topic: &str, target: &str) {
        self.events.publish(
            "storage-engine",
            PlatformEvent::Custom {
                topic: topic.to_owned(),
                payload: serde_json::json!({ "target": target }).to_string(),
            },
        );
    }
}

fn validate_identifier(name: &str) -> Result<()> {
    if name.trim().is_empty()
        || name
            .chars()
            .any(|c| !(c.is_ascii_alphanumeric() || c == '-' || c == '_'))
    {
        return Err(StorageError::InvalidName(name.to_owned()));
    }
    Ok(())
}

fn dir_size_bytes(dir: &Path) -> Result<u64> {
    if !dir.is_dir() {
        return Ok(0);
    }
    let mut total = 0_u64;
    for entry in fs::read_dir(dir).map_err(|e| StorageError::io(dir, e))?.flatten() {
        let p = entry.path();
        if p.is_dir() {
            total = total.saturating_add(dir_size_bytes(&p)?);
        } else if p.is_file() {
            total = total.saturating_add(fs::metadata(&p).map_or(0, |m| m.len()));
        }
    }
    Ok(total)
}

fn copy_and_hash_tree(
    root: &Path,
    current: &Path,
    dst_root: &Path,
    digests: &mut BTreeMap<String, String>,
    total_bytes: &mut u64,
) -> Result<()> {
    for entry in fs::read_dir(current)
        .map_err(|e| StorageError::io(current, e))?
        .flatten()
    {
        let p = entry.path();
        if p.is_dir() {
            copy_and_hash_tree(root, &p, dst_root, digests, total_bytes)?;
        } else if p.is_file()
            && let Ok(rel) = p.strip_prefix(root)
        {
            let bytes = fs::read(&p).map_err(|e| StorageError::io(&p, e))?;
            *total_bytes = total_bytes.saturating_add(u64::try_from(bytes.len()).unwrap_or(0));
            let rel_str = rel.to_string_lossy().replace('\\', "/");
            digests.insert(rel_str.clone(), sha256_hex(&bytes));
            let dst = dst_root.join(&rel_str);
            if let Some(parent) = dst.parent() {
                fs::create_dir_all(parent).map_err(|e| StorageError::io(parent, e))?;
            }
            fs::write(&dst, &bytes).map_err(|e| StorageError::io(&dst, e))?;
        }
    }
    Ok(())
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
    fn volume_lifecycle_quota_and_verified_snapshot_restore() {
        let root = std::env::temp_dir().join(format!("vorqex_storage_test_{}", std::process::id()));
        let _ = fs::remove_dir_all(&root);

        let engine = StorageEngine::open(&root, EventBus::new(16)).expect("open storage");
        let vol = engine.create_volume("pg-data", Some(10)).expect("create volume");
        fs::write(vol.data_path.join("state.txt"), b"v1-data").expect("write v1");
        engine.check_quota("pg-data").expect("within quota");

        let snap = engine.create_snapshot("pg-data", "snap-1").expect("snapshot");
        assert_eq!(snap.file_count, 1);

        // Mutate volume, then restore verified snapshot
        fs::write(vol.data_path.join("state.txt"), b"v2-mutated").expect("mutate");
        engine.restore_snapshot("pg-data", "snap-1").expect("restore");
        assert_eq!(
            fs::read_to_string(vol.data_path.join("state.txt")).expect("read restored"),
            "v1-data"
        );

        // Security check: tampered snapshot file must be rejected before touching volume
        fs::write(
            engine.snapshot_data_path("pg-data", "snap-1").join("state.txt"),
            b"TAMPERED",
        )
        .expect("tamper snap");
        assert!(matches!(
            engine.restore_snapshot("pg-data", "snap-1"),
            Err(StorageError::IntegrityFailed { .. })
        ));
        // Path traversal rejected
        assert!(matches!(
            engine.create_volume("../escape", None),
            Err(StorageError::InvalidName(_))
        ));

        engine.delete_volume("pg-data").expect("delete");
        let _ = fs::remove_dir_all(&root);
    }
}
