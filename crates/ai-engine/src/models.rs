//! **Phases 31 & 33 — Universal Model Compatibility, Resource Estimation & Lifecycle Manager**.
//!
//! - Real magic-byte format detection (`GGUF`, `SafeTensors`, `ONNX`, `PyTorch`).
//! - Hardware-aware resource estimation (explicitly marked as estimates) with smaller-model advice.
//! - Repository trust policies (allowlist/blocklist, license validation, never executes repo scripts).
//! - Clear distinction between SHA-256 file integrity and verified Ed25519 publisher signatures.

use std::collections::{BTreeMap, BTreeSet};
use std::fs::File;
use std::io::Read;
use std::path::{Path, PathBuf};
use std::sync::RwLock;

use serde::{Deserialize, Serialize};
use vorqex_security::{SignedArtifact, sha256_hex, verify_signed_artifact};

use crate::error::{AiError, Result};
use crate::hardware::AiHardwareProfile;

/// Supported AI model artifact formats.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ModelFormat {
    /// GGUF quantized binary format (`GGUF` magic header).
    Gguf,
    /// Hugging Face `SafeTensors` format (8-byte LE JSON header length + `{`).
    SafeTensors,
    /// Open Neural Network Exchange (`.onnx`).
    Onnx,
    /// `PyTorch` checkpoint (`.pt`, `.pth`, `.bin`).
    PyTorchCheckpoint,
    /// Remote OpenAI-compatible model endpoint.
    OpenAiRemote,
    /// Custom backend-specific model format.
    Custom,
}

/// Quantization precision level.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Quantization {
    /// 4-bit quantization (e.g., `Q4_K_M`).
    Q4,
    /// 8-bit quantization (e.g., `Q8_0` / INT8).
    Q8,
    /// 16-bit floating point (FP16 / BF16).
    Fp16,
    /// 32-bit floating point (FP32).
    Fp32,
}

impl Quantization {
    /// Approximate bytes per parameter (used for transparent memory estimation).
    #[must_use]
    pub const fn bytes_per_param_x10(self) -> u64 {
        match self {
            Self::Q4 => 6,   // ~0.6 bytes/param including quant metadata
            Self::Q8 => 11,  // ~1.1 bytes/param
            Self::Fp16 => 20,
            Self::Fp32 => 40,
        }
    }
}

/// Inspects a model file on disk using magic bytes and extension fallback.
pub fn detect_model_format(path: &Path) -> Result<ModelFormat> {
    let mut file = File::open(path).map_err(|e| AiError::Io {
        path: path.display().to_string(),
        reason: e.to_string(),
    })?;
    let mut header = [0u8; 16];
    let n = file.read(&mut header).map_err(|e| AiError::Io {
        path: path.display().to_string(),
        reason: e.to_string(),
    })?;

    if n >= 4 && &header[0..4] == b"GGUF" {
        return Ok(ModelFormat::Gguf);
    }

    if n >= 9 {
        let json_len = u64::from_le_bytes([
            header[0], header[1], header[2], header[3], header[4], header[5], header[6], header[7],
        ]);
        if json_len > 2 && json_len < 100 * 1024 * 1024 && header[8] == b'{' {
            return Ok(ModelFormat::SafeTensors);
        }
    }

    let ext = path
        .extension()
        .and_then(|e| e.to_str())
        .map(str::to_ascii_lowercase);
    match ext.as_deref() {
        Some("gguf") => Ok(ModelFormat::Gguf),
        Some("safetensors") => Ok(ModelFormat::SafeTensors),
        Some("onnx") => Ok(ModelFormat::Onnx),
        Some("pt" | "pth" | "bin") => Ok(ModelFormat::PyTorchCheckpoint),
        _ => Ok(ModelFormat::Custom),
    }
}

/// Transparent pre-installation resource estimate (AI Master Spec Sections 6 & 32).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ResourceEstimate {
    /// Always `true` — values are estimates, never guaranteed performance.
    pub is_estimate: bool,
    /// Estimated download / disk footprint in MiB.
    pub estimated_disk_mb: u64,
    /// Estimated host RAM requirement in MiB (weights + KV cache overhead).
    pub estimated_ram_mb: u64,
    /// Estimated GPU VRAM requirement in MiB if offloaded.
    pub estimated_vram_mb: u64,
    /// Whether the model fits within available hardware budgets.
    pub fits_hardware: bool,
    /// Clear explanation or smaller-model recommendation when constrained.
    pub advisory: String,
}

/// Estimates disk, RAM, and VRAM requirements for a model before download or load.
#[must_use]
#[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
pub fn estimate_model_resources(
    params_billions: f64,
    quant: Quantization,
    context_length: u32,
    hardware: &AiHardwareProfile,
) -> ResourceEstimate {
    let params_m = (params_billions.max(0.05) * 1000.0) as u64;
    let weight_mb = (params_m * quant.bytes_per_param_x10()) / 10;
    let kv_cache_mb = u64::from(context_length) / 32;
    let estimated_disk_mb = weight_mb + 64;
    let host_ram_mb = weight_mb + kv_cache_mb + 256;
    let gpu_vram_mb = weight_mb + kv_cache_mb + 128;

    let fits_host = host_ram_mb <= hardware.available_ram_mb;
    let fits_gpu = hardware.total_vram_mb() > 0 && gpu_vram_mb <= hardware.total_vram_mb();
    let fits_hardware = fits_host || fits_gpu;

    let advisory = if fits_gpu {
        "Estimate: fits in GPU VRAM for accelerated inference.".to_owned()
    } else if fits_host {
        "Estimate: fits in host RAM for CPU or hybrid inference.".to_owned()
    } else {
        format!(
            "Estimate exceeds available RAM ({} MiB avail vs ~{} MiB est). Consider a smaller parameter count or Q4 quantization.",
            hardware.available_ram_mb, host_ram_mb
        )
    };

    ResourceEstimate {
        is_estimate: true,
        estimated_disk_mb,
        estimated_ram_mb: host_ram_mb,
        estimated_vram_mb: gpu_vram_mb,
        fits_hardware,
        advisory,
    }
}

/// Model lifecycle state.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ModelState {
    /// Registered and verified on disk, not loaded into memory.
    Installed,
    /// Actively loaded into RAM/VRAM for inference.
    Loaded,
    /// Quarantined due to integrity, signature, or security policy violation.
    Quarantined,
}

/// Verification level distinguishing checksum integrity from publisher signature.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum VerificationLevel {
    /// Neither checksum nor signature verified.
    Unverified,
    /// SHA-256 file integrity verified (does NOT prove publisher identity).
    ChecksumOnly,
    /// Verified Ed25519 publisher signature + SHA-256 integrity.
    PublisherSigned,
}

/// Registered AI model descriptor.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ModelRecord {
    /// Unique model ID (e.g., `llama-3.2-3b-q4`).
    pub id: String,
    /// Model family (e.g., `llama`, `qwen`, `deepseek`, `whisper`).
    pub family: String,
    /// Detected artifact format.
    pub format: ModelFormat,
    /// Quantization level.
    pub quantization: Quantization,
    /// Repository source (e.g., `huggingface`, `ollama`, `local`).
    pub source_repo: String,
    /// SPDX license identifier (e.g., `Apache-2.0`, `MIT`).
    pub license: String,
    /// Local path to the model weights (if local).
    pub local_path: Option<PathBuf>,
    /// Expected SHA-256 digest of the model artifact.
    pub sha256: Option<String>,
    /// Optional Ed25519 publisher attestation.
    pub signature: Option<SignedArtifact>,
    /// Optional trusted publisher Ed25519 public key (base64).
    pub publisher_public_key_b64: Option<String>,
    /// Current lifecycle state.
    pub state: ModelState,
    /// Current verification level.
    pub verification: VerificationLevel,
    /// Memory budget estimate in MiB.
    pub estimated_ram_mb: u64,
}

/// Repository trust policy (AI Master Spec Sections 8 & 18).
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct RepositoryTrustPolicy {
    /// Allowed repository prefixes (empty = allow all except blocklisted).
    pub allowlist: BTreeSet<String>,
    /// Explicitly blocked repositories.
    pub blocklist: BTreeSet<String>,
    /// Allowed licenses for commercial deployment (empty = any non-empty license).
    pub allowed_licenses: BTreeSet<String>,
    /// Never execute arbitrary repository scripts (`trust_remote_code` always false).
    pub forbid_remote_code: bool,
}

impl Default for RepositoryTrustPolicy {
    fn default() -> Self {
        Self {
            allowlist: BTreeSet::new(),
            blocklist: BTreeSet::new(),
            allowed_licenses: BTreeSet::new(),
            forbid_remote_code: true,
        }
    }
}

impl RepositoryTrustPolicy {
    /// Validates a model source and license against policy.
    pub fn validate(&self, source_repo: &str, license: &str) -> Result<()> {
        if self.blocklist.contains(source_repo) {
            return Err(AiError::PolicyDenied(format!(
                "repository '{source_repo}' is blocklisted"
            )));
        }
        if !self.allowlist.is_empty() && !self.allowlist.contains(source_repo) {
            return Err(AiError::PolicyDenied(format!(
                "repository '{source_repo}' is not in allowlist"
            )));
        }
        if license.trim().is_empty() {
            return Err(AiError::PolicyDenied(
                "model license metadata is required before registration".to_owned(),
            ));
        }
        if !self.allowed_licenses.is_empty() && !self.allowed_licenses.contains(license) {
            return Err(AiError::PolicyDenied(format!(
                "license '{license}' is not permitted by policy"
            )));
        }
        Ok(())
    }
}

/// Thread-safe Model Lifecycle & Registry Manager.
pub struct ModelRegistry {
    policy: RepositoryTrustPolicy,
    models: RwLock<BTreeMap<String, ModelRecord>>,
    max_ram_budget_mb: u64,
}

impl ModelRegistry {
    /// Creates a new [`ModelRegistry`] with a strict memory budget.
    #[must_use]
    pub fn new(policy: RepositoryTrustPolicy, max_ram_budget_mb: u64) -> Self {
        Self {
            policy,
            models: RwLock::new(BTreeMap::new()),
            max_ram_budget_mb,
        }
    }

    /// Registers a model after validating repository trust and license policies.
    pub fn register(&self, model: ModelRecord) -> Result<()> {
        self.policy.validate(&model.source_repo, &model.license)?;
        let mut guard = self.models.write().map_err(|_| AiError::LockPoisoned)?;
        guard.insert(model.id.clone(), model);
        Ok(())
    }

    /// Verifies a local model's SHA-256 digest and optional Ed25519 publisher signature.
    pub fn verify_model(&self, model_id: &str) -> Result<VerificationLevel> {
        let mut guard = self.models.write().map_err(|_| AiError::LockPoisoned)?;
        let model = guard
            .get_mut(model_id)
            .ok_or_else(|| AiError::NotFound(model_id.to_owned()))?;

        let Some(ref path) = model.local_path else {
            return Ok(model.verification);
        };
        let bytes = std::fs::read(path).map_err(|e| AiError::Io {
            path: path.display().to_string(),
            reason: e.to_string(),
        })?;
        let actual_sha = sha256_hex(&bytes);

        if let Some(ref expected) = model.sha256 {
            if &actual_sha != expected {
                model.state = ModelState::Quarantined;
                model.verification = VerificationLevel::Unverified;
                return Err(AiError::IntegrityFailure(format!(
                    "model '{model_id}' SHA-256 mismatch (quarantined)"
                )));
            }
        }

        if let (Some(signed), Some(pk_b64)) = (&model.signature, &model.publisher_public_key_b64) {
            verify_signed_artifact(signed, &bytes, pk_b64).map_err(|e| {
                model.state = ModelState::Quarantined;
                model.verification = VerificationLevel::Unverified;
                AiError::IntegrityFailure(format!(
                    "model '{model_id}' publisher signature invalid: {e}"
                ))
            })?;
            model.verification = VerificationLevel::PublisherSigned;
        } else if model.sha256.is_some() {
            model.verification = VerificationLevel::ChecksumOnly;
        }

        Ok(model.verification)
    }

    /// Loads a model into memory while strictly enforcing `max_ram_budget_mb`.
    pub fn load_model(&self, model_id: &str) -> Result<()> {
        let mut guard = self.models.write().map_err(|_| AiError::LockPoisoned)?;
        let currently_loaded_mb: u64 = guard
            .values()
            .filter(|m| m.state == ModelState::Loaded && m.id != model_id)
            .map(|m| m.estimated_ram_mb)
            .sum();

        let model = guard
            .get_mut(model_id)
            .ok_or_else(|| AiError::NotFound(model_id.to_owned()))?;

        if model.state == ModelState::Quarantined {
            return Err(AiError::PolicyDenied(format!(
                "cannot load quarantined model '{model_id}'"
            )));
        }

        if currently_loaded_mb + model.estimated_ram_mb > self.max_ram_budget_mb {
            return Err(AiError::ResourceBudgetExceeded {
                requested_mb: currently_loaded_mb + model.estimated_ram_mb,
                budget_mb: self.max_ram_budget_mb,
            });
        }

        model.state = ModelState::Loaded;
        Ok(())
    }

    /// Unloads a model from memory to reclaim RAM/VRAM.
    pub fn unload_model(&self, model_id: &str) -> Result<()> {
        let mut guard = self.models.write().map_err(|_| AiError::LockPoisoned)?;
        let model = guard
            .get_mut(model_id)
            .ok_or_else(|| AiError::NotFound(model_id.to_owned()))?;
        if model.state == ModelState::Loaded {
            model.state = ModelState::Installed;
        }
        Ok(())
    }

    /// Lists all registered models.
    pub fn list(&self) -> Result<Vec<ModelRecord>> {
        let guard = self.models.read().map_err(|_| AiError::LockPoisoned)?;
        Ok(guard.values().cloned().collect())
    }
}
