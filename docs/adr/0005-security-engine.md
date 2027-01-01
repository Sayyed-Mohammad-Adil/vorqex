# ADR-0005: Security Engine Architecture (Auth, RBAC, Secret Vault, Supply Chain, Isolation)

- **Status:** Accepted
- **Date:** 2027-01-01
- **Phase:** Phase 4 — Security Engine

## Context

VORQEX requires security integrated from day one (Section 6 of `docs/MASTER_SPEC.md`): authentication, RBAC, encrypted secret storage, TLS/mTLS configuration, cross-platform isolation profiles, audit logging, and supply-chain artifact signing/verification — all in pure portable Rust with zero OpenSSL system dependencies.

## Decisions

1. **Audited Pure-Rust Cryptography (`crates/security`)**:
   - **Passwords**: Argon2id (`argon2`) with random salts and constant-time PHC verification.
   - **Tokens**: HMAC-SHA256 (`hmac` + `sha2`) signed tokens with expiration checks and `ZeroizeOnDrop` key material.
   - **Secrets at Rest**: AES-256-GCM (`aes-gcm`) with random 96-bit nonces and Associated Authenticated Data (AAD) bound to the secret name to prevent ciphertext substitution attacks.
   - **Supply-Chain Signing**: Ed25519 (`ed25519-dalek`) signatures over SHA-256 digests plus a minimal SBOM component manifest.

2. **Cross-Platform Isolation Validation**:
   - `IsolationProfile` models rootless execution, dropped Linux capabilities, seccomp, and plugin sandbox permissions, and validates requested native isolation primitives against `vorqex_core::OsCapabilityMatrix`.

3. **Dual-Path Audit Logging**:
   - `AuditLogger` persists `AuditRecord` entries to `vorqex_database::MetadataStore` when a database is active (Lite+ modes) and emits structured `security.audit` events onto `EventBus` (including in zero-DB Nano mode).

4. **`CoreEngine` Lifecycle Integration**:
   - `SecurityEngine` implements `vorqex_core::LifecycleComponent` and registers alongside `DatabaseEngine` in `vorqex-agent`.

## Consequences

- Zero native C/OpenSSL library dependencies; compiles cleanly on Linux, Windows, macOS, BSD, and Android.
- Sensitive key bytes are zeroized on drop (`zeroize`).
- All subsequent engines (Process, Container, Deployment, Plugin) have a ready-to-use security backbone.
