//! Supply-chain security: SHA-256 digests, Ed25519 artifact signing/verification, and SBOM summaries.

use base64::Engine as _;
use base64::engine::general_purpose::STANDARD;
use ed25519_dalek::{Signature, Signer, SigningKey, Verifier, VerifyingKey};
use rand::rngs::OsRng;
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};

use crate::error::{Result, SecurityError};

/// Computes the lowercase hex SHA-256 digest of `data`.
#[must_use]
pub fn sha256_hex(data: &[u8]) -> String {
    let digest = Sha256::digest(data);
    let mut out = String::with_capacity(digest.len() * 2);
    for byte in digest {
        use std::fmt::Write as _;
        let _ = write!(&mut out, "{byte:02x}");
    }
    out
}

/// Signed artifact attestation containing SHA-256 digest and Ed25519 signature.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SignedArtifact {
    /// Artifact name or identifier.
    pub artifact_name: String,
    /// Lowercase hex SHA-256 digest of the artifact payload.
    pub sha256: String,
    /// Signer key identifier.
    pub signer_id: String,
    /// Base64-encoded Ed25519 signature over `"{artifact_name}:{sha256}"`.
    pub signature_b64: String,
}

/// Ed25519 signing keypair for supply-chain artifact signing.
pub struct ArtifactSigner {
    signer_id: String,
    signing_key: SigningKey,
}

impl ArtifactSigner {
    /// Generates a new Ed25519 signing keypair from the OS CSPRNG.
    #[must_use]
    pub fn generate(signer_id: impl Into<String>) -> Self {
        let signing_key = SigningKey::generate(&mut OsRng);
        Self {
            signer_id: signer_id.into(),
            signing_key,
        }
    }

    /// Returns the public verifying key encoded as base64.
    #[must_use]
    pub fn public_key_b64(&self) -> String {
        STANDARD.encode(self.signing_key.verifying_key().to_bytes())
    }

    /// Signs `payload` and returns a [`SignedArtifact`] attestation.
    #[must_use]
    pub fn sign(&self, artifact_name: impl Into<String>, payload: &[u8]) -> SignedArtifact {
        let artifact_name = artifact_name.into();
        let digest = sha256_hex(payload);
        let message = format!("{artifact_name}:{digest}");
        let sig = self.signing_key.sign(message.as_bytes());

        SignedArtifact {
            artifact_name,
            sha256: digest,
            signer_id: self.signer_id.clone(),
            signature_b64: STANDARD.encode(sig.to_bytes()),
        }
    }
}

/// Verifies a [`SignedArtifact`] against `payload` and a base64-encoded Ed25519 public key.
pub fn verify_signed_artifact(
    attestation: &SignedArtifact,
    payload: &[u8],
    public_key_b64: &str,
) -> Result<()> {
    let actual_digest = sha256_hex(payload);
    if actual_digest != attestation.sha256 {
        return Err(SecurityError::VerificationFailed(
            "artifact SHA-256 digest mismatch".to_owned(),
        ));
    }

    let pk_bytes = STANDARD
        .decode(public_key_b64)
        .map_err(|_| SecurityError::VerificationFailed("invalid public key base64".to_owned()))?;
    let pk_array: [u8; 32] = pk_bytes
        .try_into()
        .map_err(|_| SecurityError::VerificationFailed("invalid public key length".to_owned()))?;
    let verifying_key = VerifyingKey::from_bytes(&pk_array)
        .map_err(|e| SecurityError::VerificationFailed(format!("invalid public key: {e}")))?;

    let sig_bytes = STANDARD
        .decode(&attestation.signature_b64)
        .map_err(|_| SecurityError::VerificationFailed("invalid signature base64".to_owned()))?;
    let sig_array: [u8; 64] = sig_bytes
        .try_into()
        .map_err(|_| SecurityError::VerificationFailed("invalid signature length".to_owned()))?;
    let signature = Signature::from_bytes(&sig_array);

    let message = format!("{}:{}", attestation.artifact_name, attestation.sha256);
    verifying_key
        .verify(message.as_bytes(), &signature)
        .map_err(|_| SecurityError::VerificationFailed("Ed25519 signature invalid".to_owned()))
}

/// Minimal SBOM component entry for supply-chain transparency.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SbomComponent {
    /// Component or dependency name.
    pub name: String,
    /// Component version.
    pub version: String,
    /// SHA-256 digest of the component artifact.
    pub sha256: String,
}

/// Lightweight SBOM manifest attached to VORQEX builds and images.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SbomManifest {
    /// SBOM schema format identifier (`vorqex-sbom-v1`).
    pub format: String,
    /// Subject application or package name.
    pub subject: String,
    /// Included components.
    pub components: Vec<SbomComponent>,
}

impl SbomManifest {
    /// Creates a new SBOM manifest for `subject`.
    #[must_use]
    pub fn new(subject: impl Into<String>) -> Self {
        Self {
            format: "vorqex-sbom-v1".to_owned(),
            subject: subject.into(),
            components: Vec::new(),
        }
    }

    /// Appends a component to the SBOM.
    pub fn add_component(
        &mut self,
        name: impl Into<String>,
        version: impl Into<String>,
        sha256: impl Into<String>,
    ) {
        self.components.push(SbomComponent {
            name: name.into(),
            version: version.into(),
            sha256: sha256.into(),
        });
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn signs_verifies_and_detects_tampered_artifacts() {
        let signer = ArtifactSigner::generate("release-key-1");
        let payload = b"vorqex-release-binary-bytes";
        let attestation = signer.sign("xrun-linux-x86_64", payload);

        assert!(verify_signed_artifact(&attestation, payload, &signer.public_key_b64()).is_ok());

        // Tampered payload must fail
        assert!(
            verify_signed_artifact(&attestation, b"tampered-bytes", &signer.public_key_b64())
                .is_err()
        );

        // Wrong public key must fail
        let other = ArtifactSigner::generate("attacker");
        assert!(verify_signed_artifact(&attestation, payload, &other.public_key_b64()).is_err());
    }
}
