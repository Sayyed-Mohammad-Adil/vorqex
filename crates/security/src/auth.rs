//! Authentication: Argon2id password hashing and HMAC-SHA256 signed bearer tokens.

use std::time::{Duration, SystemTime, UNIX_EPOCH};

use argon2::password_hash::{PasswordHash, PasswordHasher as _, PasswordVerifier, SaltString};
use argon2::Argon2;
use base64::Engine as _;
use base64::engine::general_purpose::URL_SAFE_NO_PAD;
use hmac::{Hmac, Mac};
use rand::RngCore;
use rand::rngs::OsRng;
use serde::{Deserialize, Serialize};
use sha2::Sha256;
use zeroize::{Zeroize, ZeroizeOnDrop};

use crate::error::{Result, SecurityError};

type HmacSha256 = Hmac<Sha256>;

/// Argon2id password hasher and verifier.
#[derive(Debug, Default, Clone, Copy)]
pub struct PasswordHasher;

impl PasswordHasher {
    /// Hashes a plaintext password using Argon2id with a cryptographically random salt.
    pub fn hash_password(password: &str) -> Result<String> {
        if password.len() < 8 {
            return Err(SecurityError::AuthenticationFailed(
                "password must be at least 8 characters".to_owned(),
            ));
        }
        let salt = SaltString::generate(&mut OsRng);
        let argon2 = Argon2::default();
        argon2
            .hash_password(password.as_bytes(), &salt)
            .map(|h| h.to_string())
            .map_err(|e| SecurityError::Crypto(format!("argon2 hash failed: {e}")))
    }

    /// Verifies a plaintext password against a stored PHC Argon2id hash in constant time.
    pub fn verify_password(password: &str, phc_hash: &str) -> Result<()> {
        let parsed = PasswordHash::new(phc_hash)
            .map_err(|e| SecurityError::AuthenticationFailed(format!("invalid hash format: {e}")))?;
        Argon2::default()
            .verify_password(password.as_bytes(), &parsed)
            .map_err(|_| SecurityError::AuthenticationFailed("invalid credentials".to_owned()))
    }
}

/// Claims embedded in a signed VORQEX session or API token.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct TokenClaims {
    /// Subject (user or service ID).
    pub sub: String,
    /// Primary RBAC role.
    pub role: String,
    /// Explicit permission scopes.
    pub scopes: Vec<String>,
    /// Issued-at Unix timestamp (seconds).
    pub iat: u64,
    /// Expiration Unix timestamp (seconds).
    pub exp: u64,
}

/// Issues and verifies HMAC-SHA256 signed bearer tokens (`vqx.<payload_b64>.<sig_b64>`).
#[derive(Zeroize, ZeroizeOnDrop)]
pub struct TokenManager {
    signing_key: [u8; 32],
}

impl TokenManager {
    /// Generates a new [`TokenManager`] backed by a random 256-bit OS CSPRNG key.
    #[must_use]
    pub fn generate() -> Self {
        let mut signing_key = [0_u8; 32];
        OsRng.fill_bytes(&mut signing_key);
        Self { signing_key }
    }

    /// Creates a [`TokenManager`] from an explicit 32-byte secret key.
    #[must_use]
    pub const fn from_key(signing_key: [u8; 32]) -> Self {
        Self { signing_key }
    }

    /// Issues a signed token valid for `ttl`.
    pub fn issue(
        &self,
        subject: impl Into<String>,
        role: impl Into<String>,
        scopes: Vec<String>,
        ttl: Duration,
    ) -> Result<String> {
        let now = now_secs();
        let claims = TokenClaims {
            sub: subject.into(),
            role: role.into(),
            scopes,
            iat: now,
            exp: now.saturating_add(ttl.as_secs()),
        };
        self.sign_claims(&claims)
    }

    /// Signs an explicit [`TokenClaims`] payload (useful for deterministic testing).
    pub fn sign_claims(&self, claims: &TokenClaims) -> Result<String> {
        let payload_json = serde_json::to_vec(claims)
            .map_err(|e| SecurityError::Crypto(format!("serialize claims: {e}")))?;
        let payload_b64 = URL_SAFE_NO_PAD.encode(&payload_json);

        let mut mac = HmacSha256::new_from_slice(&self.signing_key)
            .map_err(|e| SecurityError::Crypto(format!("hmac init: {e}")))?;
        mac.update(payload_b64.as_bytes());
        let sig_b64 = URL_SAFE_NO_PAD.encode(mac.finalize().into_bytes());

        Ok(format!("vqx.{payload_b64}.{sig_b64}"))
    }

    /// Verifies token format, HMAC-SHA256 signature (constant-time), and expiration.
    pub fn verify(&self, token: &str) -> Result<TokenClaims> {
        let mut parts = token.split('.');
        let prefix = parts.next();
        let payload_b64 = parts.next();
        let sig_b64 = parts.next();
        if prefix != Some("vqx") || parts.next().is_some() {
            return Err(SecurityError::InvalidToken("malformed token envelope".to_owned()));
        }
        let (Some(payload_b64), Some(sig_b64)) = (payload_b64, sig_b64) else {
            return Err(SecurityError::InvalidToken("missing token segments".to_owned()));
        };

        let provided_sig = URL_SAFE_NO_PAD
            .decode(sig_b64)
            .map_err(|_| SecurityError::InvalidToken("invalid signature encoding".to_owned()))?;

        let mut mac = HmacSha256::new_from_slice(&self.signing_key)
            .map_err(|e| SecurityError::Crypto(format!("hmac init: {e}")))?;
        mac.update(payload_b64.as_bytes());
        mac.verify_slice(&provided_sig)
            .map_err(|_| SecurityError::InvalidToken("signature mismatch".to_owned()))?;

        let payload_bytes = URL_SAFE_NO_PAD
            .decode(payload_b64)
            .map_err(|_| SecurityError::InvalidToken("invalid payload encoding".to_owned()))?;
        let claims: TokenClaims = serde_json::from_slice(&payload_bytes)
            .map_err(|_| SecurityError::InvalidToken("invalid claims payload".to_owned()))?;

        if now_secs() > claims.exp {
            return Err(SecurityError::InvalidToken("token expired".to_owned()));
        }
        Ok(claims)
    }
}

fn now_secs() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |d| d.as_secs())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn hashes_and_verifies_argon2id_passwords() {
        let hash = PasswordHasher::hash_password("correct-horse-battery").expect("hash");
        assert!(hash.starts_with("$argon2id$"));
        assert!(PasswordHasher::verify_password("correct-horse-battery", &hash).is_ok());
        assert!(PasswordHasher::verify_password("wrong-password", &hash).is_err());
        assert!(PasswordHasher::hash_password("short").is_err());
    }

    #[test]
    fn issues_verifies_and_rejects_tampered_or_expired_tokens() {
        let mgr = TokenManager::generate();
        let token = mgr
            .issue("user-1", "admin", vec!["deploy".to_owned()], Duration::from_secs(60))
            .expect("issue");
        let claims = mgr.verify(&token).expect("verify");
        assert_eq!(claims.sub, "user-1");

        // Tamper with token payload
        let tampered = format!("{token}x");
        assert!(mgr.verify(&tampered).is_err());

        // Expired token must be rejected
        let expired = mgr
            .sign_claims(&TokenClaims {
                sub: "user-1".to_owned(),
                role: "viewer".to_owned(),
                scopes: vec![],
                iat: 1,
                exp: 2,
            })
            .expect("sign expired");
        assert!(mgr.verify(&expired).is_err());
    }
}
