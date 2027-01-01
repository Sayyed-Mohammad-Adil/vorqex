//! Embedded SQLite implementation of [`MetadataStore`] with WAL mode, foreign keys,
//! transactional schema migrations, online backup, and verified recovery.

use std::fs;
use std::path::Path;
use std::sync::Mutex;
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use rusqlite::{Connection, OptionalExtension, params};

use crate::error::{DatabaseError, Result};
use crate::migrations::SQLITE_MIGRATIONS;
use crate::models::{
    ApplicationRecord, AuditRecord, ClusterMetadataRecord, DeploymentRecord, MetricSample,
    PermissionRecord, RuntimeConfigRecord, ServerRecord, UserRecord,
};
use crate::store::MetadataStore;

/// Thread-safe embedded SQLite metadata store.
pub struct SqliteStore {
    conn: Mutex<Connection>,
}

impl SqliteStore {
    /// Opens (or creates) a SQLite database at `path`, applies pragmas, and runs pending migrations.
    pub fn open(path: &Path) -> Result<Self> {
        if let Some(parent) = path.parent()
            && !parent.as_os_str().is_empty()
        {
            fs::create_dir_all(parent).map_err(|e| DatabaseError::io(parent, e))?;
        }
        let conn = Connection::open(path)?;
        Self::initialize(conn)
    }

    /// Opens an ephemeral in-memory SQLite database (ideal for tests and transient workloads).
    pub fn open_in_memory() -> Result<Self> {
        let conn = Connection::open_in_memory()?;
        Self::initialize(conn)
    }

    fn initialize(mut conn: Connection) -> Result<Self> {
        conn.execute_batch(
            "PRAGMA journal_mode = WAL;
             PRAGMA synchronous = NORMAL;
             PRAGMA foreign_keys = ON;
             PRAGMA busy_timeout = 5000;",
        )?;

        apply_migrations(&mut conn)?;
        Ok(Self {
            conn: Mutex::new(conn),
        })
    }

    /// Recovers a SQLite database from `backup_path` into `target_path` after verifying
    /// backup physical integrity (`PRAGMA integrity_check`).
    pub fn recover_from_backup(backup_path: &Path, target_path: &Path) -> Result<Self> {
        if !backup_path.exists() {
            return Err(DatabaseError::io(
                backup_path,
                std::io::Error::new(std::io::ErrorKind::NotFound, "backup file not found"),
            ));
        }

        // Verify the backup before overwriting the target
        let verify_conn = Connection::open(backup_path)?;
        verify_integrity(&verify_conn)?;
        drop(verify_conn);

        if let Some(parent) = target_path.parent()
            && !parent.as_os_str().is_empty()
        {
            fs::create_dir_all(parent).map_err(|e| DatabaseError::io(parent, e))?;
        }
        fs::copy(backup_path, target_path).map_err(|e| DatabaseError::io(target_path, e))?;

        Self::open(target_path)
    }

    fn lock_conn(&self) -> Result<std::sync::MutexGuard<'_, Connection>> {
        self.conn.lock().map_err(|_| DatabaseError::LockPoisoned)
    }
}

fn apply_migrations(conn: &mut Connection) -> Result<()> {
    conn.execute_batch(
        "CREATE TABLE IF NOT EXISTS schema_migrations (
            version INTEGER PRIMARY KEY,
            name TEXT NOT NULL,
            applied_at_ms INTEGER NOT NULL
        );",
    )?;

    let current: u32 = conn
        .query_row(
            "SELECT COALESCE(MAX(version), 0) FROM schema_migrations",
            [],
            |row| row.get(0),
        )?;

    let now_ms = i64::try_from(
        SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map_or(0, |d| d.as_millis()),
    )
    .unwrap_or(i64::MAX);

    for migration in SQLITE_MIGRATIONS {
        if migration.version <= current {
            continue;
        }
        let tx = conn.transaction()?;
        tx.execute_batch(migration.sql)
            .map_err(|e| DatabaseError::Migration {
                version: migration.version,
                name: migration.name.to_owned(),
                reason: e.to_string(),
            })?;
        tx.execute(
            "INSERT INTO schema_migrations (version, name, applied_at_ms) VALUES (?1, ?2, ?3)",
            params![migration.version, migration.name, now_ms],
        )?;
        tx.commit()?;
    }

    Ok(())
}

fn verify_integrity(conn: &Connection) -> Result<()> {
    let outcome: String = conn
        .query_row("PRAGMA integrity_check", [], |row| row.get(0))
        .map_err(|e| DatabaseError::IntegrityFailed(e.to_string()))?;
    if outcome.eq_ignore_ascii_case("ok") {
        Ok(())
    } else {
        Err(DatabaseError::IntegrityFailed(outcome))
    }
}

impl MetadataStore for SqliteStore {
    fn schema_version(&self) -> Result<u32> {
        let conn = self.lock_conn()?;
        let v: u32 = conn.query_row(
            "SELECT COALESCE(MAX(version), 0) FROM schema_migrations",
            [],
            |row| row.get(0),
        )?;
        Ok(v)
    }

    fn integrity_check(&self) -> Result<()> {
        let conn = self.lock_conn()?;
        verify_integrity(&conn)
    }

    fn backup_to(&self, dest: &Path) -> Result<()> {
        if let Some(parent) = dest.parent()
            && !parent.as_os_str().is_empty()
        {
            fs::create_dir_all(parent).map_err(|e| DatabaseError::io(parent, e))?;
        }
        let src = self.lock_conn()?;
        let mut target_conn = Connection::open(dest)?;
        {
            let backup = rusqlite::backup::Backup::new(&src, &mut target_conn)?;
            backup.run_to_completion(64, Duration::from_millis(5), None)?;
        }
        verify_integrity(&target_conn)?;
        Ok(())
    }

    fn upsert_user(&self, user: &UserRecord) -> Result<()> {
        let conn = self.lock_conn()?;
        conn.execute(
            "INSERT INTO users (id, username, email, password_hash, role, active, created_at_ms)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7)
             ON CONFLICT(id) DO UPDATE SET
               username = excluded.username,
               email = excluded.email,
               password_hash = excluded.password_hash,
               role = excluded.role,
               active = excluded.active",
            params![
                user.id,
                user.username,
                user.email,
                user.password_hash,
                user.role,
                i32::from(user.active),
                user.created_at_ms,
            ],
        )?;
        Ok(())
    }

    fn get_user_by_username(&self, username: &str) -> Result<Option<UserRecord>> {
        let conn = self.lock_conn()?;
        let rec = conn
            .query_row(
                "SELECT id, username, email, password_hash, role, active, created_at_ms
                 FROM users WHERE username = ?1",
                params![username],
                |row| {
                    let active_int: i32 = row.get(5)?;
                    Ok(UserRecord {
                        id: row.get(0)?,
                        username: row.get(1)?,
                        email: row.get(2)?,
                        password_hash: row.get(3)?,
                        role: row.get(4)?,
                        active: active_int != 0,
                        created_at_ms: row.get(6)?,
                    })
                },
            )
            .optional()?;
        Ok(rec)
    }

    fn grant_permission(&self, perm: &PermissionRecord) -> Result<()> {
        let conn = self.lock_conn()?;
        conn.execute(
            "INSERT OR IGNORE INTO permissions (id, user_id, resource, action, granted_at_ms)
             VALUES (?1, ?2, ?3, ?4, ?5)",
            params![
                perm.id,
                perm.user_id,
                perm.resource,
                perm.action,
                perm.granted_at_ms
            ],
        )?;
        Ok(())
    }

    fn list_permissions(&self, user_id: &str) -> Result<Vec<PermissionRecord>> {
        let conn = self.lock_conn()?;
        let mut stmt = conn.prepare(
            "SELECT id, user_id, resource, action, granted_at_ms
             FROM permissions WHERE user_id = ?1 ORDER BY resource, action",
        )?;
        let rows = stmt
            .query_map(params![user_id], |row| {
                Ok(PermissionRecord {
                    id: row.get(0)?,
                    user_id: row.get(1)?,
                    resource: row.get(2)?,
                    action: row.get(3)?,
                    granted_at_ms: row.get(4)?,
                })
            })?
            .collect::<std::result::Result<Vec<_>, _>>()?;
        Ok(rows)
    }

    fn upsert_server(&self, server: &ServerRecord) -> Result<()> {
        let conn = self.lock_conn()?;
        conn.execute(
            "INSERT INTO servers (id, hostname, os_family, cpu_arch, operating_mode, status, registered_at_ms)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7)
             ON CONFLICT(id) DO UPDATE SET
               hostname = excluded.hostname,
               os_family = excluded.os_family,
               cpu_arch = excluded.cpu_arch,
               operating_mode = excluded.operating_mode,
               status = excluded.status",
            params![
                server.id,
                server.hostname,
                server.os_family,
                server.cpu_arch,
                server.operating_mode,
                server.status,
                server.registered_at_ms,
            ],
        )?;
        Ok(())
    }

    fn list_servers(&self) -> Result<Vec<ServerRecord>> {
        let conn = self.lock_conn()?;
        let mut stmt = conn.prepare(
            "SELECT id, hostname, os_family, cpu_arch, operating_mode, status, registered_at_ms
             FROM servers ORDER BY hostname",
        )?;
        let rows = stmt
            .query_map([], |row| {
                Ok(ServerRecord {
                    id: row.get(0)?,
                    hostname: row.get(1)?,
                    os_family: row.get(2)?,
                    cpu_arch: row.get(3)?,
                    operating_mode: row.get(4)?,
                    status: row.get(5)?,
                    registered_at_ms: row.get(6)?,
                })
            })?
            .collect::<std::result::Result<Vec<_>, _>>()?;
        Ok(rows)
    }

    fn upsert_application(&self, app: &ApplicationRecord) -> Result<()> {
        let conn = self.lock_conn()?;
        conn.execute(
            "INSERT INTO applications (id, name, runtime, desired_instances, config_json, created_at_ms)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6)
             ON CONFLICT(id) DO UPDATE SET
               name = excluded.name,
               runtime = excluded.runtime,
               desired_instances = excluded.desired_instances,
               config_json = excluded.config_json",
            params![
                app.id,
                app.name,
                app.runtime,
                app.desired_instances,
                app.config_json,
                app.created_at_ms,
            ],
        )?;
        Ok(())
    }

    fn get_application_by_name(&self, name: &str) -> Result<Option<ApplicationRecord>> {
        let conn = self.lock_conn()?;
        let rec = conn
            .query_row(
                "SELECT id, name, runtime, desired_instances, config_json, created_at_ms
                 FROM applications WHERE name = ?1",
                params![name],
                |row| {
                    Ok(ApplicationRecord {
                        id: row.get(0)?,
                        name: row.get(1)?,
                        runtime: row.get(2)?,
                        desired_instances: row.get(3)?,
                        config_json: row.get(4)?,
                        created_at_ms: row.get(5)?,
                    })
                },
            )
            .optional()?;
        Ok(rec)
    }

    fn list_applications(&self) -> Result<Vec<ApplicationRecord>> {
        let conn = self.lock_conn()?;
        let mut stmt = conn.prepare(
            "SELECT id, name, runtime, desired_instances, config_json, created_at_ms
             FROM applications ORDER BY name",
        )?;
        let rows = stmt
            .query_map([], |row| {
                Ok(ApplicationRecord {
                    id: row.get(0)?,
                    name: row.get(1)?,
                    runtime: row.get(2)?,
                    desired_instances: row.get(3)?,
                    config_json: row.get(4)?,
                    created_at_ms: row.get(5)?,
                })
            })?
            .collect::<std::result::Result<Vec<_>, _>>()?;
        Ok(rows)
    }

    fn record_deployment(&self, d: &DeploymentRecord) -> Result<()> {
        let conn = self.lock_conn()?;
        conn.execute(
            "INSERT INTO deployments (id, application_id, server_id, version, status, deployed_at_ms)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6)",
            params![
                d.id,
                d.application_id,
                d.server_id,
                d.version,
                d.status,
                d.deployed_at_ms
            ],
        )?;
        Ok(())
    }

    fn list_deployments(
        &self,
        application_id: &str,
        limit: usize,
    ) -> Result<Vec<DeploymentRecord>> {
        let conn = self.lock_conn()?;
        let limit_i64 = i64::try_from(limit).unwrap_or(i64::MAX);
        let mut stmt = conn.prepare(
            "SELECT id, application_id, server_id, version, status, deployed_at_ms
             FROM deployments
             WHERE application_id = ?1
             ORDER BY deployed_at_ms DESC
             LIMIT ?2",
        )?;
        let rows = stmt
            .query_map(params![application_id, limit_i64], |row| {
                Ok(DeploymentRecord {
                    id: row.get(0)?,
                    application_id: row.get(1)?,
                    server_id: row.get(2)?,
                    version: row.get(3)?,
                    status: row.get(4)?,
                    deployed_at_ms: row.get(5)?,
                })
            })?
            .collect::<std::result::Result<Vec<_>, _>>()?;
        Ok(rows)
    }

    fn upsert_runtime_config(&self, cfg: &RuntimeConfigRecord) -> Result<()> {
        let conn = self.lock_conn()?;
        conn.execute(
            "INSERT INTO runtime_configs (id, runtime_name, version, adapter_config_json, updated_at_ms)
             VALUES (?1, ?2, ?3, ?4, ?5)
             ON CONFLICT(runtime_name) DO UPDATE SET
               version = excluded.version,
               adapter_config_json = excluded.adapter_config_json,
               updated_at_ms = excluded.updated_at_ms",
            params![
                cfg.id,
                cfg.runtime_name,
                cfg.version,
                cfg.adapter_config_json,
                cfg.updated_at_ms
            ],
        )?;
        Ok(())
    }

    fn list_runtime_configs(&self) -> Result<Vec<RuntimeConfigRecord>> {
        let conn = self.lock_conn()?;
        let mut stmt = conn.prepare(
            "SELECT id, runtime_name, version, adapter_config_json, updated_at_ms
             FROM runtime_configs ORDER BY runtime_name",
        )?;
        let rows = stmt
            .query_map([], |row| {
                Ok(RuntimeConfigRecord {
                    id: row.get(0)?,
                    runtime_name: row.get(1)?,
                    version: row.get(2)?,
                    adapter_config_json: row.get(3)?,
                    updated_at_ms: row.get(4)?,
                })
            })?
            .collect::<std::result::Result<Vec<_>, _>>()?;
        Ok(rows)
    }

    fn append_audit(&self, record: &AuditRecord) -> Result<()> {
        let conn = self.lock_conn()?;
        conn.execute(
            "INSERT INTO audit_records (id, actor, action, target, outcome, details_json, timestamp_ms)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7)",
            params![
                record.id,
                record.actor,
                record.action,
                record.target,
                record.outcome,
                record.details_json,
                record.timestamp_ms
            ],
        )?;
        Ok(())
    }

    fn list_recent_audits(&self, limit: usize) -> Result<Vec<AuditRecord>> {
        let conn = self.lock_conn()?;
        let limit_i64 = i64::try_from(limit).unwrap_or(i64::MAX);
        let mut stmt = conn.prepare(
            "SELECT id, actor, action, target, outcome, details_json, timestamp_ms
             FROM audit_records ORDER BY timestamp_ms DESC LIMIT ?1",
        )?;
        let rows = stmt
            .query_map(params![limit_i64], |row| {
                Ok(AuditRecord {
                    id: row.get(0)?,
                    actor: row.get(1)?,
                    action: row.get(2)?,
                    target: row.get(3)?,
                    outcome: row.get(4)?,
                    details_json: row.get(5)?,
                    timestamp_ms: row.get(6)?,
                })
            })?
            .collect::<std::result::Result<Vec<_>, _>>()?;
        Ok(rows)
    }

    fn record_metric(&self, sample: &MetricSample) -> Result<()> {
        let conn = self.lock_conn()?;
        conn.execute(
            "INSERT INTO historical_metrics (server_id, metric_name, value, recorded_at_ms)
             VALUES (?1, ?2, ?3, ?4)",
            params![
                sample.server_id,
                sample.metric_name,
                sample.value,
                sample.recorded_at_ms
            ],
        )?;
        Ok(())
    }

    fn query_metrics(
        &self,
        server_id: &str,
        metric_name: &str,
        limit: usize,
    ) -> Result<Vec<MetricSample>> {
        let conn = self.lock_conn()?;
        let limit_i64 = i64::try_from(limit).unwrap_or(i64::MAX);
        let mut stmt = conn.prepare(
            "SELECT server_id, metric_name, value, recorded_at_ms
             FROM historical_metrics
             WHERE server_id = ?1 AND metric_name = ?2
             ORDER BY recorded_at_ms DESC
             LIMIT ?3",
        )?;
        let rows = stmt
            .query_map(params![server_id, metric_name, limit_i64], |row| {
                Ok(MetricSample {
                    server_id: row.get(0)?,
                    metric_name: row.get(1)?,
                    value: row.get(2)?,
                    recorded_at_ms: row.get(3)?,
                })
            })?
            .collect::<std::result::Result<Vec<_>, _>>()?;
        Ok(rows)
    }

    fn put_cluster_metadata(
        &self,
        key: &str,
        value_json: &str,
        updated_at_ms: i64,
    ) -> Result<ClusterMetadataRecord> {
        let conn = self.lock_conn()?;
        let prev_rev: i64 = conn
            .query_row(
                "SELECT revision FROM cluster_metadata WHERE key = ?1",
                params![key],
                |row| row.get(0),
            )
            .optional()?
            .unwrap_or(0);
        let next_rev = prev_rev + 1;

        conn.execute(
            "INSERT INTO cluster_metadata (key, value_json, revision, updated_at_ms)
             VALUES (?1, ?2, ?3, ?4)
             ON CONFLICT(key) DO UPDATE SET
               value_json = excluded.value_json,
               revision = excluded.revision,
               updated_at_ms = excluded.updated_at_ms",
            params![key, value_json, next_rev, updated_at_ms],
        )?;

        Ok(ClusterMetadataRecord {
            key: key.to_owned(),
            value_json: value_json.to_owned(),
            revision: next_rev,
            updated_at_ms,
        })
    }

    fn get_cluster_metadata(&self, key: &str) -> Result<Option<ClusterMetadataRecord>> {
        let conn = self.lock_conn()?;
        let rec = conn
            .query_row(
                "SELECT key, value_json, revision, updated_at_ms
                 FROM cluster_metadata WHERE key = ?1",
                params![key],
                |row| {
                    Ok(ClusterMetadataRecord {
                        key: row.get(0)?,
                        value_json: row.get(1)?,
                        revision: row.get(2)?,
                        updated_at_ms: row.get(3)?,
                    })
                },
            )
            .optional()?;
        Ok(rec)
    }
}
