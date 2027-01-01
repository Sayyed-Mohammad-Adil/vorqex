//! Integration & security tests for Phase 4: Security Engine.

use std::sync::Arc;
use std::time::Duration;

use vorqex_core::{ComponentState, CoreEngine, OperatingMode, PlatformEvent, VorqexConfig};
use vorqex_database::{MetadataStore, SqliteStore};
use vorqex_security::{
    ArtifactSigner, IsolationProfile, PasswordHasher, Role, SandboxPermission, SbomManifest,
    SecurityEngine, SecurityError, TlsConfig, sha256_hex, verify_signed_artifact,
};

#[tokio::test]
async fn security_engine_integrates_with_core_engine_and_persists_audits() {
    let store: Arc<dyn MetadataStore> =
        Arc::new(SqliteStore::open_in_memory().expect("open sqlite"));
    let core_cfg = VorqexConfig::for_mode(OperatingMode::Lite);
    let engine = CoreEngine::new(core_cfg).expect("create CoreEngine");
    let mut rx = engine.events().subscribe();

    let sec = Arc::new(
        SecurityEngine::new(
            TlsConfig::default(),
            IsolationProfile::strict_rootless(),
            engine.os().capabilities(),
            engine.events().clone(),
            Some(Arc::clone(&store)),
        )
        .expect("create SecurityEngine"),
    );

    engine
        .register_component(Arc::clone(&sec) as Arc<dyn vorqex_core::LifecycleComponent>)
        .await
        .expect("register security");

    engine.start().await.expect("start core engine");

    // Verify health check
    let health = engine.lifecycle().check_health().await;
    assert_eq!(health.get("security-engine"), Some(&ComponentState::Running));

    // Auth + RBAC + Vault end-to-end flow
    let pw_hash = PasswordHasher::hash_password("S3cur3-V0rqex-Pass!").expect("hash");
    PasswordHasher::verify_password("S3cur3-V0rqex-Pass!", &pw_hash).expect("verify");

    let token = sec
        .tokens()
        .issue("u-dev", "developer", vec!["deploy".to_owned()], Duration::from_secs(300))
        .expect("issue token");
    let claims = sec.tokens().verify(&token).expect("verify token");
    let role = Role::parse(&claims.role);

    sec.rbac()
        .authorize(&claims.sub, &role, &[], "application:web", "deploy")
        .expect("developer can deploy");
    assert!(matches!(
        sec.rbac()
            .authorize(&claims.sub, &role, &[], "secret:master", "delete"),
        Err(SecurityError::AccessDenied { .. })
    ));

    // Secret vault encryption at rest
    sec.vault()
        .put_secret("API_KEY", b"vqx_live_secret_value")
        .expect("store secret");
    assert_eq!(
        sec.vault().get_secret("API_KEY").expect("read secret"),
        b"vqx_live_secret_value"
    );

    // Plugin sandbox permission boundary
    assert!(
        sec.isolation()
            .check_permission(SandboxPermission::FsReadWorkspace)
            .is_ok()
    );
    assert!(
        sec.isolation()
            .check_permission(SandboxPermission::ProcessSpawn)
            .is_err()
    );

    // Supply-chain Ed25519 signing + SBOM
    let signer = ArtifactSigner::generate("vorqex-ci");
    let artifact_bytes = b"compiled-wasm-module";
    let attestation = signer.sign("app.wasm", artifact_bytes);
    verify_signed_artifact(&attestation, artifact_bytes, &signer.public_key_b64())
        .expect("verify signature");

    let mut sbom = SbomManifest::new("my-app");
    sbom.add_component("app.wasm", "0.1.0", sha256_hex(artifact_bytes));
    assert_eq!(sbom.components.len(), 1);

    engine.shutdown().await.expect("shutdown core engine");

    // Verify audit records persisted to SQLite AND published to EventBus
    let persisted = store.list_recent_audits(10).expect("list audits");
    assert!(persisted.len() >= 2, "expected start & stop audit records");

    let mut saw_audit_event = false;
    while let Ok(env) = rx.try_recv() {
        if let PlatformEvent::Custom { topic, .. } = env.event
            && topic == "security.audit"
        {
            saw_audit_event = true;
        }
    }
    assert!(saw_audit_event, "expected security.audit event on EventBus");
}
