//! Integration & security tests for Phase 3: Database Engine.

use std::fs;
use std::path::PathBuf;
use std::sync::Arc;

use vorqex_core::{ComponentState, CoreEngine, OperatingMode, VorqexConfig};
use vorqex_database::{
    ApplicationRecord, AuditRecord, CacheBackend, DatabaseBackend, DatabaseConfig, DatabaseEngine,
    DatabaseError, DeploymentRecord, LATEST_SCHEMA_VERSION, MetadataStore, MetricSample,
    PermissionRecord, RuntimeConfigRecord, ServerRecord, SqliteStore, UserRecord,
};

fn temp_path(name: &str) -> PathBuf {
    std::env::temp_dir().join(format!("vorqex_db_{name}_{}", std::process::id()))
}

#[test]
#[allow(clippy::too_many_lines)]
fn crud_across_all_nine_entities_and_schema_versioning() {
    let store = SqliteStore::open_in_memory().expect("open in-memory sqlite");
    assert_eq!(
        store.schema_version().expect("schema version"),
        LATEST_SCHEMA_VERSION
    );
    store.integrity_check().expect("integrity ok");

    // 1. Users & 2. Permissions
    let user = UserRecord {
        id: "u-1".to_owned(),
        username: "adil".to_owned(),
        email: "adil@example.com".to_owned(),
        password_hash: "argon2id$stubhash".to_owned(),
        role: "admin".to_owned(),
        active: true,
        created_at_ms: 1_700_000_000_000,
    };
    store.upsert_user(&user).expect("upsert user");
    assert_eq!(
        store.get_user_by_username("adil").expect("get user"),
        Some(user)
    );

    let perm = PermissionRecord {
        id: "p-1".to_owned(),
        user_id: "u-1".to_owned(),
        resource: "application:*".to_owned(),
        action: "deploy".to_owned(),
        granted_at_ms: 1_700_000_000_100,
    };
    store.grant_permission(&perm).expect("grant perm");
    assert_eq!(store.list_permissions("u-1").expect("list perms").len(), 1);

    // 3. Servers
    let server = ServerRecord {
        id: "srv-1".to_owned(),
        hostname: "edge-01".to_owned(),
        os_family: "linux".to_owned(),
        cpu_arch: "x86_64".to_owned(),
        operating_mode: "lite".to_owned(),
        status: "online".to_owned(),
        registered_at_ms: 1_700_000_000_200,
    };
    store.upsert_server(&server).expect("upsert server");
    assert_eq!(store.list_servers().expect("list servers").len(), 1);

    // 4. Applications & 5. Deployments
    let app = ApplicationRecord {
        id: "app-1".to_owned(),
        name: "api-gateway".to_owned(),
        runtime: "rust".to_owned(),
        desired_instances: 3,
        config_json: r#"{"port":8080}"#.to_owned(),
        created_at_ms: 1_700_000_000_300,
    };
    store.upsert_application(&app).expect("upsert app");
    assert_eq!(
        store
            .get_application_by_name("api-gateway")
            .expect("get app")
            .map(|a| a.desired_instances),
        Some(3)
    );

    let deploy = DeploymentRecord {
        id: "dep-1".to_owned(),
        application_id: "app-1".to_owned(),
        server_id: Some("srv-1".to_owned()),
        version: "1.0.0".to_owned(),
        status: "active".to_owned(),
        deployed_at_ms: 1_700_000_000_400,
    };
    store.record_deployment(&deploy).expect("record deployment");
    assert_eq!(
        store
            .list_deployments("app-1", 10)
            .expect("list deployments")
            .len(),
        1
    );

    // 6. Runtime Configs
    let rt = RuntimeConfigRecord {
        id: "rt-1".to_owned(),
        runtime_name: "rust".to_owned(),
        version: "1.98.1".to_owned(),
        adapter_config_json: "{}".to_owned(),
        updated_at_ms: 1_700_000_000_500,
    };
    store
        .upsert_runtime_config(&rt)
        .expect("upsert runtime config");
    assert_eq!(
        store
            .list_runtime_configs()
            .expect("list runtime configs")
            .len(),
        1
    );

    // 7. Audit Records
    let audit = AuditRecord {
        id: "aud-1".to_owned(),
        actor: "u-1".to_owned(),
        action: "deploy".to_owned(),
        target: "app-1".to_owned(),
        outcome: "success".to_owned(),
        details_json: "{}".to_owned(),
        timestamp_ms: 1_700_000_000_600,
    };
    store.append_audit(&audit).expect("append audit");
    assert_eq!(store.list_recent_audits(5).expect("list audits").len(), 1);

    // 8. Historical Metrics
    let metric = MetricSample {
        server_id: "srv-1".to_owned(),
        metric_name: "memory_rss_kb".to_owned(),
        value: 3200.0,
        recorded_at_ms: 1_700_000_000_700,
    };
    store.record_metric(&metric).expect("record metric");
    let metrics = store
        .query_metrics("srv-1", "memory_rss_kb", 10)
        .expect("query metrics");
    assert_eq!(metrics.len(), 1);

    // 9. Cluster Metadata
    let meta1 = store
        .put_cluster_metadata("leader", r#"{"node":"srv-1"}"#, 1_700_000_000_800)
        .expect("put meta 1");
    assert_eq!(meta1.revision, 1);
    let meta2 = store
        .put_cluster_metadata("leader", r#"{"node":"srv-2"}"#, 1_700_000_000_900)
        .expect("put meta 2");
    assert_eq!(meta2.revision, 2);
}

#[test]
fn backup_and_verified_recovery_roundtrip() {
    let dir = temp_path("backup");
    let _ = fs::remove_dir_all(&dir);
    let src_db = dir.join("primary.db");
    let backup_db = dir.join("backup.db");
    let recovered_db = dir.join("recovered.db");

    let store = SqliteStore::open(&src_db).expect("open primary");
    store
        .upsert_application(&ApplicationRecord {
            id: "app-backup".to_owned(),
            name: "billing".to_owned(),
            runtime: "dotnet".to_owned(),
            desired_instances: 2,
            config_json: "{}".to_owned(),
            created_at_ms: 100,
        })
        .expect("insert app");
    store.backup_to(&backup_db).expect("backup ok");
    drop(store);

    let recovered =
        SqliteStore::recover_from_backup(&backup_db, &recovered_db).expect("recover ok");
    assert_eq!(
        recovered
            .get_application_by_name("billing")
            .expect("query recovered")
            .map(|a| a.runtime),
        Some("dotnet".to_owned())
    );

    // Security check: corrupted backup file must be rejected before overwriting target
    let corrupt_backup = dir.join("corrupt.db");
    fs::write(&corrupt_backup, b"NOT_A_VALID_SQLITE_DATABASE_HEADER").expect("write corrupt");
    let err = SqliteStore::recover_from_backup(&corrupt_backup, &dir.join("never.db"));
    assert!(
        matches!(err, Err(DatabaseError::IntegrityFailed(_) | DatabaseError::Sqlite(_))),
        "corrupted backup must fail recovery"
    );

    let _ = fs::remove_dir_all(&dir);
}

#[test]
fn security_sql_injection_and_foreign_key_enforcement() {
    let store = SqliteStore::open_in_memory().expect("open memory sqlite");

    // Parameterized queries must treat SQL injection payload as inert literal string
    let malicious = "admin'; DROP TABLE users; --";
    assert_eq!(
        store
            .get_user_by_username(malicious)
            .expect("query must succeed safely"),
        None
    );
    // Users table must still exist and be writable
    store
        .upsert_user(&UserRecord {
            id: "u-safe".to_owned(),
            username: "safe".to_owned(),
            email: "safe@example.com".to_owned(),
            password_hash: "hash".to_owned(),
            role: "viewer".to_owned(),
            active: true,
            created_at_ms: 1,
        })
        .expect("table intact");

    // Foreign key constraint must reject orphan permissions
    let orphan = PermissionRecord {
        id: "p-orphan".to_owned(),
        user_id: "nonexistent-user".to_owned(),
        resource: "server:*".to_owned(),
        action: "delete".to_owned(),
        granted_at_ms: 2,
    };
    assert!(
        store.grant_permission(&orphan).is_err(),
        "foreign keys must reject orphan permission"
    );
}

#[tokio::test]
async fn database_engine_integrates_with_core_engine_lifecycle() {
    let db_cfg = DatabaseConfig {
        database: DatabaseBackend::Sqlite {
            path: PathBuf::from(":memory:"),
        },
        cache: CacheBackend::InMemory { max_entries: 64 },
    };
    let db_engine = Arc::new(DatabaseEngine::new(db_cfg).expect("create DatabaseEngine"));

    let core_cfg = VorqexConfig::for_mode(OperatingMode::Lite);
    let engine = CoreEngine::new(core_cfg).expect("create CoreEngine");
    engine
        .register_component(Arc::clone(&db_engine) as Arc<dyn vorqex_core::LifecycleComponent>)
        .await
        .expect("register db");

    engine.start().await.expect("start core engine");
    assert!(db_engine.store().is_some());
    assert!(db_engine.cache().is_some());

    let health = engine.lifecycle().check_health().await;
    assert_eq!(health.get("database-engine"), Some(&ComponentState::Running));

    engine.shutdown().await.expect("shutdown core engine");
    assert!(db_engine.store().is_none());
}
