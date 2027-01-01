//! Encrypted secret storage using AES-256-GCM with AAD secret-name binding and key rotation.

use std::collections::BTreeMap;
use std::sync::RwLock;

use aes_gcm::aead::{Aead, KeyInit, Payload};
use aes_gcm::{Aes256Gcm, Nonce};
use base64::Engine as _;
use base64::engine::general_purpose::STANDARD;
use rand::RngCore;
use rand::rngs::OsRng;
use serde::{Deserialize, Serialize};
use zeroize::{Zeroize, ZeroizeOnDrop};

use crate::error::{Result, SecurityError};

/// 256-bit master encryption key automatically zeroized on drop.
#[derive(Zeroize, ZeroizeOnDrop)]
pub struct MasterKey {
    key_id: String,
    bytes: [u8; 32],
}

impl MasterKey {
    /// Generates a new random 256-bit master key from the OS CSPRNG.
    #[must_use]
    pub fn generate(key_id: impl Into<String>) -> Self {
        let mut bytes = [0_u8; 32];
        OsRng.fill_bytes(&mut bytes);
        Self {
            key_id: key_id.into(),
            bytes,
        }
    }

    /// Constructs a [`MasterKey`] from explicit key bytes.
    #[must_use]
    pub fn from_bytes(key_id: impl Into<String>, bytes: [u8; 32]) -> Self {
        Self {
            key_id: key_id.into(),
            bytes,
        }
    }

    /// Returns the key identifier.
    #[must_use]
    pub fn key_id(&self) -> &str {
        &self.key_id
    }
}

/// Serialized AES-256-GCM ciphertext envelope safe to store at rest.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct EncryptedEnvelope {
    /// Cipher algorithm identifier (`AES-256-GCM`).
    pub algorithm: String,
    /// Master key identifier used to encrypt this secret.
    pub key_id: String,
    /// Base64-encoded 96-bit random nonce.
    pub nonce_b64: String,
    /// Base64-encoded ciphertext + GCM authentication tag.
    pub ciphertext_b64: String,
}

/// Bounded in-memory encrypted secret vault (plaintext is never stored at rest).
pub struct SecretVault {
    key: RwLock<MasterKey>,
    max_secrets: usize,
    envelopes: RwLock<BTreeMap<String, EncryptedEnvelope>>,
}

impl SecretVault {
    /// Creates a new [`SecretVault`] encrypted with `master_key` and bounded to `max_secrets`.
    #[must_use]
    pub fn new(master_key: MasterKey, max_secrets: usize) -> Self {
        Self {
            key: RwLock::new(master_key),
            max_secrets: max_secrets.max(1),
            envelopes: RwLock::new(BTreeMap::new()),
        }
    }

    /// Encrypts and stores a secret bound via AAD to `name`.
    pub fn put_secret(&self, name: &str, plaintext: &[u8]) -> Result<EncryptedEnvelope> {
        if name.trim().is_empty() {
            return Err(SecurityError::Crypto("secret name must not be empty".to_owned()));
        }

        let envelope = {
            let key_guard = self.key.read().map_err(|_| SecurityError::LockPoisoned)?;
            encrypt_with_key(&key_guard, name, plaintext)?
        };

        let mut map = self
            .envelopes
            .write()
            .map_err(|_| SecurityError::LockPoisoned)?;
        if !map.contains_key(name) && map.len() >= self.max_secrets {
            return Err(SecurityError::VaultCapacityExceeded(self.max_secrets));
        }
        map.insert(name.to_owned(), envelope.clone());
        Ok(envelope)
    }

    /// Decrypts and returns the plaintext bytes of `name`.
    pub fn get_secret(&self, name: &str) -> Result<Vec<u8>> {
        let envelope = {
            let map = self
                .envelopes
                .read()
                .map_err(|_| SecurityError::LockPoisoned)?;
            map.get(name)
                .cloned()
                .ok_or_else(|| SecurityError::SecretNotFound(name.to_owned()))?
        };
        let key_guard = self.key.read().map_err(|_| SecurityError::LockPoisoned)?;
        decrypt_with_key(&key_guard, name, &envelope)
    }

    /// Returns the encrypted envelope (ciphertext only) for persistence or inspection.
    pub fn get_envelope(&self, name: &str) -> Result<EncryptedEnvelope> {
        let map = self
            .envelopes
            .read()
            .map_err(|_| SecurityError::LockPoisoned)?;
        map.get(name)
            .cloned()
            .ok_or_else(|| SecurityError::SecretNotFound(name.to_owned()))
    }

    /// Rotates the vault master key, re-encrypting all stored secrets atomically.
    pub fn rotate_key(&self, new_key: MasterKey) -> Result<usize> {
        let mut key_guard = self.key.write().map_err(|_| SecurityError::LockPoisoned)?;
        let mut map = self
            .envelopes
            .write()
            .map_err(|_| SecurityError::LockPoisoned)?;

        let mut re_encrypted = BTreeMap::new();
        for (name, old_env) in map.iter() {
            let mut plaintext = decrypt_with_key(&key_guard, name, old_env)?;
            let new_env = encrypt_with_key(&new_key, name, &plaintext)?;
            plaintext.zeroize();
            re_encrypted.insert(name.clone(), new_env);
        }

        let count = re_encrypted.len();
        *map = re_encrypted;
        *key_guard = new_key;
        Ok(count)
    }

    /// Removes a secret from the vault.
    pub fn delete_secret(&self, name: &str) -> Result<bool> {
        let mut map = self
            .envelopes
            .write()
            .map_err(|_| SecurityError::LockPoisoned)?;
        Ok(map.remove(name).is_some())
    }
}

/// Encrypts `plaintext` with AES-256-GCM using `secret_name` as Associated Authenticated Data.
pub fn encrypt_with_key(
    key: &MasterKey,
    secret_name: &str,
    plaintext: &[u8],
) -> Result<EncryptedEnvelope> {
    let cipher = Aes256Gcm::new_from_slice(&key.bytes)
        .map_err(|e| SecurityError::Crypto(format!("aes init: {e}")))?;
    let mut nonce_bytes = [0_u8; 12];
    OsRng.fill_bytes(&mut nonce_bytes);
    let nonce = Nonce::from_slice(&nonce_bytes);

    let ciphertext = cipher
        .encrypt(
            nonce,
            Payload {
                msg: plaintext,
                aad: secret_name.as_bytes(),
            },
        )
        .map_err(|e| SecurityError::Crypto(format!("aes-gcm encrypt: {e}")))?;

    Ok(EncryptedEnvelope {
        algorithm: "AES-256-GCM".to_owned(),
        key_id: key.key_id.clone(),
        nonce_b64: STANDARD.encode(nonce_bytes),
        ciphertext_b64: STANDARD.encode(ciphertext),
    })
}

/// Decrypts an [`EncryptedEnvelope`] verifying GCM tag and AAD (`secret_name`).
pub fn decrypt_with_key(
    key: &MasterKey,
    secret_name: &str,
    envelope: &EncryptedEnvelope,
) -> Result<Vec<u8>> {
    let cipher = Aes256Gcm::new_from_slice(&key.bytes)
        .map_err(|e| SecurityError::Crypto(format!("aes init: {e}")))?;
    let nonce_bytes = STANDARD
        .decode(&envelope.nonce_b64)
        .map_err(|_| SecurityError::Crypto("invalid nonce base64".to_owned()))?;
    if nonce_bytes.len() != 12 {
        return Err(SecurityError::Crypto("invalid nonce length".to_owned()));
    }
    let ciphertext = STANDARD
        .decode(&envelope.ciphertext_b64)
        .map_err(|_| SecurityError::Crypto("invalid ciphertext base64".to_owned()))?;

    cipher
        .decrypt(
            Nonce::from_slice(&nonce_bytes),
            Payload {
                msg: &ciphertext,
                aad: secret_name.as_bytes(),
            },
        )
        .map_err(|_| SecurityError::Crypto("decryption or authentication tag failed".to_owned()))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn encrypts_rotates_and_prevents_aad_substitution() {
        let key1 = MasterKey::generate("k1");
        let vault = SecretVault::new(key1, 16);

        let env = vault
            .put_secret("DATABASE_URL", b"postgres://secret")
            .expect("put secret");
        assert_eq!(env.algorithm, "AES-256-GCM");
        assert_eq!(
            vault.get_secret("DATABASE_URL").expect("get"),
            b"postgres://secret"
        );

        // Rotate master key and verify secret remains readable under k2
        let key2 = MasterKey::generate("k2");
        assert_eq!(vault.rotate_key(key2).expect("rotate"), 1);
        assert_eq!(
            vault.get_envelope("DATABASE_URL").expect("env").key_id,
            "k2"
        );
        assert_eq!(
            vault.get_secret("DATABASE_URL").expect("get after rotate"),
            b"postgres://secret"
        );

        // Ciphertext bound to DATABASE_URL cannot be decrypted under another name (AAD mismatch)
        let wrong_key = MasterKey::generate("k3");
        let env2 = encrypt_with_key(&wrong_key, "SECRET_A", b"value").expect("enc");
        assert!(decrypt_with_key(&wrong_key, "SECRET_B", &env2).is_err());
    }
}
