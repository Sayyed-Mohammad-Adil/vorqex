-- VORQEX Initial Platform Schema (v1)
-- Covers all 9 core platform entities with foreign keys and B-tree indexes.

CREATE TABLE IF NOT EXISTS users (
    id TEXT PRIMARY KEY,
    username TEXT NOT NULL UNIQUE,
    email TEXT NOT NULL UNIQUE,
    password_hash TEXT NOT NULL,
    role TEXT NOT NULL,
    active INTEGER NOT NULL DEFAULT 1,
    created_at_ms INTEGER NOT NULL
);

CREATE INDEX IF NOT EXISTS idx_users_username ON users(username);

CREATE TABLE IF NOT EXISTS permissions (
    id TEXT PRIMARY KEY,
    user_id TEXT NOT NULL,
    resource TEXT NOT NULL,
    action TEXT NOT NULL,
    granted_at_ms INTEGER NOT NULL,
    FOREIGN KEY(user_id) REFERENCES users(id) ON DELETE CASCADE,
    UNIQUE(user_id, resource, action)
);

CREATE INDEX IF NOT EXISTS idx_permissions_user_id ON permissions(user_id);

CREATE TABLE IF NOT EXISTS servers (
    id TEXT PRIMARY KEY,
    hostname TEXT NOT NULL UNIQUE,
    os_family TEXT NOT NULL,
    cpu_arch TEXT NOT NULL,
    operating_mode TEXT NOT NULL,
    status TEXT NOT NULL,
    registered_at_ms INTEGER NOT NULL
);

CREATE INDEX IF NOT EXISTS idx_servers_status ON servers(status);

CREATE TABLE IF NOT EXISTS applications (
    id TEXT PRIMARY KEY,
    name TEXT NOT NULL UNIQUE,
    runtime TEXT NOT NULL,
    desired_instances INTEGER NOT NULL,
    config_json TEXT NOT NULL,
    created_at_ms INTEGER NOT NULL
);

CREATE INDEX IF NOT EXISTS idx_applications_name ON applications(name);

CREATE TABLE IF NOT EXISTS deployments (
    id TEXT PRIMARY KEY,
    application_id TEXT NOT NULL,
    server_id TEXT,
    version TEXT NOT NULL,
    status TEXT NOT NULL,
    deployed_at_ms INTEGER NOT NULL,
    FOREIGN KEY(application_id) REFERENCES applications(id) ON DELETE CASCADE,
    FOREIGN KEY(server_id) REFERENCES servers(id) ON DELETE SET NULL
);

CREATE INDEX IF NOT EXISTS idx_deployments_app_time ON deployments(application_id, deployed_at_ms DESC);

CREATE TABLE IF NOT EXISTS runtime_configs (
    id TEXT PRIMARY KEY,
    runtime_name TEXT NOT NULL UNIQUE,
    version TEXT NOT NULL,
    adapter_config_json TEXT NOT NULL,
    updated_at_ms INTEGER NOT NULL
);

CREATE TABLE IF NOT EXISTS audit_records (
    id TEXT PRIMARY KEY,
    actor TEXT NOT NULL,
    action TEXT NOT NULL,
    target TEXT NOT NULL,
    outcome TEXT NOT NULL,
    details_json TEXT NOT NULL,
    timestamp_ms INTEGER NOT NULL
);

CREATE INDEX IF NOT EXISTS idx_audit_timestamp ON audit_records(timestamp_ms DESC);
CREATE INDEX IF NOT EXISTS idx_audit_actor ON audit_records(actor);

CREATE TABLE IF NOT EXISTS historical_metrics (
    id INTEGER PRIMARY KEY AUTOINCREMENT,
    server_id TEXT NOT NULL,
    metric_name TEXT NOT NULL,
    value REAL NOT NULL,
    recorded_at_ms INTEGER NOT NULL,
    FOREIGN KEY(server_id) REFERENCES servers(id) ON DELETE CASCADE
);

CREATE INDEX IF NOT EXISTS idx_metrics_server_name_time
    ON historical_metrics(server_id, metric_name, recorded_at_ms DESC);

CREATE TABLE IF NOT EXISTS cluster_metadata (
    key TEXT PRIMARY KEY,
    value_json TEXT NOT NULL,
    revision INTEGER NOT NULL,
    updated_at_ms INTEGER NOT NULL
);
