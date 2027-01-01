//! Backend-agnostic `MetadataStore` trait covering all 9 platform entities,
//! schema versioning, online backup, and integrity verification.

use std::path::Path;

use crate::error::Result;
use crate::models::{
    ApplicationRecord, AuditRecord, ClusterMetadataRecord, DeploymentRecord, MetricSample,
    PermissionRecord, RuntimeConfigRecord, ServerRecord, UserRecord,
};

/// Abstract persistence interface implemented by SQLite (and future PostgreSQL) backends.
pub trait MetadataStore: Send + Sync {
    /// Returns the currently applied schema version.
    fn schema_version(&self) -> Result<u32>;

    /// Verifies physical database integrity.
    fn integrity_check(&self) -> Result<()>;

    /// Atomically backs up the database to `dest`.
    fn backup_to(&self, dest: &Path) -> Result<()>;

    // --- Users & Permissions ---
    /// Inserts or updates a user record.
    fn upsert_user(&self, user: &UserRecord) -> Result<()>;
    /// Looks up a user by username.
    fn get_user_by_username(&self, username: &str) -> Result<Option<UserRecord>>;
    /// Grants a permission to a user.
    fn grant_permission(&self, perm: &PermissionRecord) -> Result<()>;
    /// Lists all permissions assigned to a user.
    fn list_permissions(&self, user_id: &str) -> Result<Vec<PermissionRecord>>;

    // --- Servers ---
    /// Inserts or updates a server record.
    fn upsert_server(&self, server: &ServerRecord) -> Result<()>;
    /// Lists all registered servers.
    fn list_servers(&self) -> Result<Vec<ServerRecord>>;

    // --- Applications & Deployments ---
    /// Inserts or updates an application record.
    fn upsert_application(&self, app: &ApplicationRecord) -> Result<()>;
    /// Retrieves an application by name.
    fn get_application_by_name(&self, name: &str) -> Result<Option<ApplicationRecord>>;
    /// Lists all registered applications.
    fn list_applications(&self) -> Result<Vec<ApplicationRecord>>;
    /// Inserts a deployment record.
    fn record_deployment(&self, deployment: &DeploymentRecord) -> Result<()>;
    /// Lists deployments for an application (most recent first).
    fn list_deployments(&self, application_id: &str, limit: usize)
    -> Result<Vec<DeploymentRecord>>;

    // --- Runtime Configurations ---
    /// Inserts or updates a runtime adapter configuration.
    fn upsert_runtime_config(&self, cfg: &RuntimeConfigRecord) -> Result<()>;
    /// Lists all persisted runtime configurations.
    fn list_runtime_configs(&self) -> Result<Vec<RuntimeConfigRecord>>;

    // --- Audit Records ---
    /// Appends an immutable audit record.
    fn append_audit(&self, record: &AuditRecord) -> Result<()>;
    /// Lists recent audit records (most recent first).
    fn list_recent_audits(&self, limit: usize) -> Result<Vec<AuditRecord>>;

    // --- Historical Metrics ---
    /// Appends a historical metric sample.
    fn record_metric(&self, sample: &MetricSample) -> Result<()>;
    /// Queries recent metric samples for a server and metric name.
    fn query_metrics(
        &self,
        server_id: &str,
        metric_name: &str,
        limit: usize,
    ) -> Result<Vec<MetricSample>>;

    // --- Cluster Metadata ---
    /// Sets a cluster metadata key (incrementing revision automatically).
    fn put_cluster_metadata(&self, key: &str, value_json: &str, updated_at_ms: i64) -> Result<ClusterMetadataRecord>;
    /// Reads a cluster metadata key.
    fn get_cluster_metadata(&self, key: &str) -> Result<Option<ClusterMetadataRecord>>;
}
