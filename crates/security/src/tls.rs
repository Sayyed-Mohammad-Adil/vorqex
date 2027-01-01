//! TLS and Mutual TLS (mTLS) transport security configuration and validation.

use std::path::PathBuf;

use serde::{Deserialize, Serialize};

use crate::error::{Result, SecurityError};

/// Transport security mode for control-plane and node-agent communication.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum TlsMode {
    /// Unencrypted transport (only permitted for local loopback development).
    Disabled,
    /// Server-authenticated TLS.
    Tls,
    /// Mutually authenticated TLS (mTLS) verifying both server and client certificates.
    MutualTls,
}

/// Minimum supported TLS protocol version.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum TlsVersion {
    /// TLS 1.2 (minimum legacy compatibility).
    Tls1_2,
    /// TLS 1.3 (recommended default).
    Tls1_3,
}

/// Validated TLS / mTLS configuration.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct TlsConfig {
    /// Active TLS mode.
    pub mode: TlsMode,
    /// Minimum permitted TLS version.
    pub min_version: TlsVersion,
    /// Path to PEM-encoded certificate chain.
    pub cert_path: Option<PathBuf>,
    /// Path to PEM-encoded private key.
    pub key_path: Option<PathBuf>,
    /// Path to PEM-encoded CA bundle for client verification (required for mTLS).
    pub ca_bundle_path: Option<PathBuf>,
}

impl Default for TlsConfig {
    fn default() -> Self {
        Self {
            mode: TlsMode::Disabled,
            min_version: TlsVersion::Tls1_3,
            cert_path: None,
            key_path: None,
            ca_bundle_path: None,
        }
    }
}

impl TlsConfig {
    /// Validates configuration invariants and verifies required certificate files exist on disk.
    pub fn validate(&self) -> Result<()> {
        if self.mode == TlsMode::Disabled {
            return Ok(());
        }

        let cert = self.cert_path.as_ref().ok_or_else(|| {
            SecurityError::InvalidTlsConfig("cert_path is required when TLS is enabled".to_owned())
        })?;
        let key = self.key_path.as_ref().ok_or_else(|| {
            SecurityError::InvalidTlsConfig("key_path is required when TLS is enabled".to_owned())
        })?;

        if !cert.exists() {
            return Err(SecurityError::MissingFile(cert.clone()));
        }
        if !key.exists() {
            return Err(SecurityError::MissingFile(key.clone()));
        }

        if self.mode == TlsMode::MutualTls {
            let ca = self.ca_bundle_path.as_ref().ok_or_else(|| {
                SecurityError::InvalidTlsConfig(
                    "ca_bundle_path is required when MutualTls is enabled".to_owned(),
                )
            })?;
            if !ca.exists() {
                return Err(SecurityError::MissingFile(ca.clone()));
            }
        }

        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn rejects_mtls_without_ca_bundle() {
        let dir = std::env::temp_dir().join(format!("vorqex_tls_test_{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).expect("mkdir");
        let cert = dir.join("cert.pem");
        let key = dir.join("key.pem");
        std::fs::write(&cert, "CERT").expect("write cert");
        std::fs::write(&key, "KEY").expect("write key");

        let cfg = TlsConfig {
            mode: TlsMode::MutualTls,
            min_version: TlsVersion::Tls1_3,
            cert_path: Some(cert),
            key_path: Some(key),
            ca_bundle_path: None,
        };
        assert!(matches!(
            cfg.validate(),
            Err(SecurityError::InvalidTlsConfig(_))
        ));

        let _ = std::fs::remove_dir_all(&dir);
    }
}
