//! Persistent domain models matching Section 7 of the VORQEX Master Specification.

use serde::{Deserialize, Serialize};

/// Platform user record.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct UserRecord {
    /// Unique user ID.
    pub id: String,
    /// Unique username.
    pub username: String,
    /// Unique email address.
    pub email: String,
    /// Salted password hash (never plaintext).
    pub password_hash: String,
    /// Primary RBAC role (e.g., `admin`, `operator`, `viewer`).
    pub role: String,
    /// Whether the account is active.
    pub active: bool,
    /// Account creation timestamp (Unix ms).
    pub created_at_ms: i64,
}

/// Fine-grained RBAC permission record.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct PermissionRecord {
    /// Unique permission ID.
    pub id: String,
    /// Owner user ID.
    pub user_id: String,
    /// Resource scope (e.g., `application:*`, `server:node-1`).
    pub resource: String,
    /// Permitted action (e.g., `deploy`, `read`, `admin`).
    pub action: String,
    /// Grant timestamp (Unix ms).
    pub granted_at_ms: i64,
}

/// Managed server / node record.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ServerRecord {
    /// Unique server ID.
    pub id: String,
    /// Hostname.
    pub hostname: String,
    /// OS family (`linux`, `windows`, `macos`, `freebsd`, etc.).
    pub os_family: String,
    /// CPU architecture (`x86_64`, `aarch64`, `arm`).
    pub cpu_arch: String,
    /// Active operating mode (`nano`..`enterprise`).
    pub operating_mode: String,
    /// Last reported registration status (`online`, `offline`, `draining`).
    pub status: String,
    /// Registration timestamp (Unix ms).
    pub registered_at_ms: i64,
}

/// Registered application definition.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ApplicationRecord {
    /// Unique application ID.
    pub id: String,
    /// Unique application name.
    pub name: String,
    /// Runtime identifier (`auto`, `rust`, `nodejs`, `dotnet`, `jvm`, etc.).
    pub runtime: String,
    /// Desired instance count.
    pub desired_instances: u32,
    /// Serialized configuration JSON.
    pub config_json: String,
    /// Creation timestamp (Unix ms).
    pub created_at_ms: i64,
}

/// Deployment history record.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct DeploymentRecord {
    /// Unique deployment ID.
    pub id: String,
    /// Target application ID.
    pub application_id: String,
    /// Optional target server ID.
    pub server_id: Option<String>,
    /// Release or artifact version.
    pub version: String,
    /// Deployment status (`pending`, `active`, `rolled_back`, `failed`).
    pub status: String,
    /// Deployment timestamp (Unix ms).
    pub deployed_at_ms: i64,
}

/// Persisted runtime adapter configuration.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct RuntimeConfigRecord {
    /// Unique record ID.
    pub id: String,
    /// Runtime name (e.g., `rust`, `dotnet`, `python`).
    pub runtime_name: String,
    /// Installed or pinned version string.
    pub version: String,
    /// Adapter-specific configuration JSON.
    pub adapter_config_json: String,
    /// Last update timestamp (Unix ms).
    pub updated_at_ms: i64,
}

/// Security and operational audit trail record.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct AuditRecord {
    /// Unique audit record ID.
    pub id: String,
    /// Actor identity (user ID, agent ID, or `system`).
    pub actor: String,
    /// Action performed.
    pub action: String,
    /// Resource targeted.
    pub target: String,
    /// Outcome (`allow`, `deny`, `success`, `failure`).
    pub outcome: String,
    /// Structured JSON details.
    pub details_json: String,
    /// Event timestamp (Unix ms).
    pub timestamp_ms: i64,
}

/// Historical metric sample.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct MetricSample {
    /// Server ID that emitted the metric.
    pub server_id: String,
    /// Metric name (e.g., `cpu_percent`, `memory_rss_kb`).
    pub metric_name: String,
    /// Numeric sample value.
    pub value: f64,
    /// Sample timestamp (Unix ms).
    pub recorded_at_ms: i64,
}

/// Versioned cluster metadata record.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ClusterMetadataRecord {
    /// Metadata key.
    pub key: String,
    /// Serialized JSON payload.
    pub value_json: String,
    /// Monotonic revision number.
    pub revision: i64,
    /// Last update timestamp (Unix ms).
    pub updated_at_ms: i64,
}
