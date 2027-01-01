//! **VORQEX Security Engine** (`vorqex-security`).
//!
//! Provides Argon2id password hashing, HMAC-SHA256 bearer tokens, RBAC authorization,
//! AES-256-GCM encrypted secret storage with key rotation, TLS/mTLS validation,
//! cross-platform isolation profiles, Ed25519 supply-chain signing, and dual-path audit logging.

pub mod audit;
pub mod auth;
pub mod error;
pub mod isolation;
pub mod rbac;
pub mod secrets;
pub mod supply_chain;
pub mod tls;

use std::sync::Arc;

use tracing::info;
use vorqex_core::engine::{BoxFuture, LifecycleComponent};
use vorqex_core::{EventBus, OsCapabilityMatrix};
use vorqex_database::MetadataStore;

pub use audit::AuditLogger;
pub use auth::{PasswordHasher, TokenClaims, TokenManager};
pub use error::{Result, SecurityError};
pub use isolation::{IsolationProfile, SandboxPermission};
pub use rbac::{Permission, RbacAuthorizer, Role};
pub use secrets::{EncryptedEnvelope, MasterKey, SecretVault};
pub use supply_chain::{
    ArtifactSigner, SbomComponent, SbomManifest, SignedArtifact, sha256_hex,
    verify_signed_artifact,
};
pub use tls::{TlsConfig, TlsMode, TlsVersion};

/// Unified Security Engine integrating with [`vorqex_core::CoreEngine`].
pub struct SecurityEngine {
    tokens: TokenManager,
    rbac: RbacAuthorizer,
    vault: SecretVault,
    tls: TlsConfig,
    isolation: IsolationProfile,
    os_capabilities: OsCapabilityMatrix,
    audit: AuditLogger,
}

impl SecurityEngine {
    /// Creates a new [`SecurityEngine`] with default least-privilege RBAC, rootless isolation,
    /// freshly generated token/vault keys, and audit logging.
    pub fn new(
        tls: TlsConfig,
        isolation: IsolationProfile,
        os_capabilities: OsCapabilityMatrix,
        events: EventBus,
        store: Option<Arc<dyn MetadataStore>>,
    ) -> Result<Self> {
        tls.validate()?;
        isolation.validate_for_host(&os_capabilities)?;

        Ok(Self {
            tokens: TokenManager::generate(),
            rbac: RbacAuthorizer::with_default_roles(),
            vault: SecretVault::new(MasterKey::generate("primary-v1"), 1_024),
            tls,
            isolation,
            os_capabilities,
            audit: AuditLogger::new(events, store),
        })
    }

    /// Returns the token manager.
    #[must_use]
    pub const fn tokens(&self) -> &TokenManager {
        &self.tokens
    }

    /// Returns the RBAC authorizer.
    #[must_use]
    pub const fn rbac(&self) -> &RbacAuthorizer {
        &self.rbac
    }

    /// Returns the encrypted secret vault.
    #[must_use]
    pub const fn vault(&self) -> &SecretVault {
        &self.vault
    }

    /// Returns the active TLS configuration.
    #[must_use]
    pub const fn tls(&self) -> &TlsConfig {
        &self.tls
    }

    /// Returns the active isolation profile.
    #[must_use]
    pub const fn isolation(&self) -> &IsolationProfile {
        &self.isolation
    }

    /// Returns the audit logger.
    #[must_use]
    pub const fn audit(&self) -> &AuditLogger {
        &self.audit
    }
}

impl LifecycleComponent for SecurityEngine {
    fn name(&self) -> &'static str {
        "security-engine"
    }

    fn start(&self) -> BoxFuture<'_, vorqex_core::Result<()>> {
        Box::pin(async move {
            self.tls
                .validate()
                .map_err(vorqex_core::VorqexError::from)?;
            self.isolation
                .validate_for_host(&self.os_capabilities)
                .map_err(vorqex_core::VorqexError::from)?;
            self.audit.record(
                "system",
                "security.start",
                "security-engine",
                "success",
                r#"{"rootless":true}"#,
            );
            info!(
                rootless = self.isolation.rootless,
                tls_mode = ?self.tls.mode,
                "security engine started"
            );
            Ok(())
        })
    }

    fn health_check(&self) -> BoxFuture<'_, vorqex_core::Result<()>> {
        Box::pin(async move {
            self.tls
                .validate()
                .map_err(vorqex_core::VorqexError::from)?;
            Ok(())
        })
    }

    fn stop(&self) -> BoxFuture<'_, vorqex_core::Result<()>> {
        Box::pin(async move {
            self.audit.record(
                "system",
                "security.stop",
                "security-engine",
                "success",
                "{}",
            );
            Ok(())
        })
    }
}
