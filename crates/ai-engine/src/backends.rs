//! **Phase 32 — Pluggable AI Inference Backend Adapters**.
//!
//! Independently installable, lazily discovered inference backends:
//! `llama.cpp`, `Ollama`, `ONNX Runtime`, `vLLM`, `OpenAI-compatible`, and custom HTTP endpoints.

use std::collections::BTreeMap;
use std::sync::{Arc, RwLock};

use serde::{Deserialize, Serialize};
use vorqex_runtime_manager::find_in_path;

use crate::error::{AiError, Result};
use crate::hardware::{AcceleratorVendor, AiHardwareProfile};
use crate::models::{ModelFormat, Quantization};

/// Backend capability declaration used for explicit pre-launch compatibility checks.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct BackendCapabilities {
    /// Backend identifier (e.g., `llama.cpp`, `ollama`, `onnxruntime`, `vllm`, `openai-compat`).
    pub id: String,
    /// Display name.
    pub display_name: String,
    /// Supported model formats.
    pub supported_formats: Vec<ModelFormat>,
    /// Supported accelerator vendors.
    pub supported_accelerators: Vec<AcceleratorVendor>,
    /// Supported quantization levels.
    pub supported_quantizations: Vec<Quantization>,
    /// Maximum recommended context length.
    pub max_context_length: u32,
    /// Supports parallel/batched inference requests.
    pub supports_batching: bool,
    /// Supports distributed multi-node inference.
    pub supports_distributed: bool,
    /// Whether this backend sends data to external/cloud endpoints.
    pub is_remote_cloud: bool,
}

/// Common interface implemented by every AI inference backend adapter.
pub trait InferenceBackend: Send + Sync {
    /// Returns static capability metadata for this backend.
    fn capabilities(&self) -> BackendCapabilities;

    /// Lazily probes whether this backend is installed or reachable locally.
    fn is_available(&self) -> bool;

    /// Validates whether this backend can execute a model of `format` on `hardware`.
    fn check_compatibility(
        &self,
        format: ModelFormat,
        quant: Quantization,
        hardware: &AiHardwareProfile,
    ) -> Result<()> {
        let caps = self.capabilities();
        if !caps.supported_formats.contains(&format) {
            return Err(AiError::IncompatibleBackend {
                backend: caps.id,
                reason: format!("model format {format:?} not supported"),
            });
        }
        if !caps.supported_quantizations.contains(&quant) {
            return Err(AiError::IncompatibleBackend {
                backend: caps.id,
                reason: format!("quantization {quant:?} not supported"),
            });
        }
        let accel_ok = hardware
            .accelerators
            .iter()
            .any(|a| caps.supported_accelerators.contains(&a.vendor));
        if !accel_ok {
            return Err(AiError::IncompatibleBackend {
                backend: caps.id,
                reason: "no compatible CPU/GPU accelerator detected on host".to_owned(),
            });
        }
        Ok(())
    }
}

/// `llama.cpp` local GGUF inference adapter.
pub struct LlamaCppAdapter;
impl InferenceBackend for LlamaCppAdapter {
    fn capabilities(&self) -> BackendCapabilities {
        BackendCapabilities {
            id: "llama.cpp".to_owned(),
            display_name: "llama.cpp (GGUF)".to_owned(),
            supported_formats: vec![ModelFormat::Gguf],
            supported_accelerators: vec![
                AcceleratorVendor::CpuOnly,
                AcceleratorVendor::Nvidia,
                AcceleratorVendor::Amd,
                AcceleratorVendor::Apple,
                AcceleratorVendor::Vulkan,
            ],
            supported_quantizations: vec![
                Quantization::Q4,
                Quantization::Q8,
                Quantization::Fp16,
                Quantization::Fp32,
            ],
            max_context_length: 131_072,
            supports_batching: true,
            supports_distributed: true,
            is_remote_cloud: false,
        }
    }

    fn is_available(&self) -> bool {
        find_in_path("llama-server").is_some() || find_in_path("llama-cli").is_some()
    }
}

/// Ollama local lifecycle & inference adapter.
pub struct OllamaAdapter;
impl InferenceBackend for OllamaAdapter {
    fn capabilities(&self) -> BackendCapabilities {
        BackendCapabilities {
            id: "ollama".to_owned(),
            display_name: "Ollama Local Runner".to_owned(),
            supported_formats: vec![ModelFormat::Gguf, ModelFormat::SafeTensors],
            supported_accelerators: vec![
                AcceleratorVendor::CpuOnly,
                AcceleratorVendor::Nvidia,
                AcceleratorVendor::Amd,
                AcceleratorVendor::Apple,
            ],
            supported_quantizations: vec![Quantization::Q4, Quantization::Q8, Quantization::Fp16],
            max_context_length: 131_072,
            supports_batching: true,
            supports_distributed: false,
            is_remote_cloud: false,
        }
    }

    fn is_available(&self) -> bool {
        find_in_path("ollama").is_some()
    }
}

/// ONNX Runtime inference adapter.
pub struct OnnxRuntimeAdapter;
impl InferenceBackend for OnnxRuntimeAdapter {
    fn capabilities(&self) -> BackendCapabilities {
        BackendCapabilities {
            id: "onnxruntime".to_owned(),
            display_name: "ONNX Runtime".to_owned(),
            supported_formats: vec![ModelFormat::Onnx],
            supported_accelerators: vec![
                AcceleratorVendor::CpuOnly,
                AcceleratorVendor::Nvidia,
                AcceleratorVendor::Amd,
                AcceleratorVendor::Intel,
                AcceleratorVendor::Apple,
            ],
            supported_quantizations: vec![Quantization::Q8, Quantization::Fp16, Quantization::Fp32],
            max_context_length: 32_768,
            supports_batching: true,
            supports_distributed: false,
            is_remote_cloud: false,
        }
    }

    fn is_available(&self) -> bool {
        find_in_path("onnxruntime_perf_test").is_some()
    }
}

/// vLLM high-throughput GPU serving adapter.
pub struct VllmAdapter;
impl InferenceBackend for VllmAdapter {
    fn capabilities(&self) -> BackendCapabilities {
        BackendCapabilities {
            id: "vllm".to_owned(),
            display_name: "vLLM GPU Serving".to_owned(),
            supported_formats: vec![ModelFormat::SafeTensors, ModelFormat::PyTorchCheckpoint],
            supported_accelerators: vec![AcceleratorVendor::Nvidia, AcceleratorVendor::Amd],
            supported_quantizations: vec![Quantization::Q4, Quantization::Q8, Quantization::Fp16],
            max_context_length: 131_072,
            supports_batching: true,
            supports_distributed: true,
            is_remote_cloud: false,
        }
    }

    fn is_available(&self) -> bool {
        find_in_path("vllm").is_some()
    }
}

/// OpenAI-compatible external HTTP inference adapter.
pub struct OpenAiCompatibleAdapter {
    endpoint: String,
}

impl OpenAiCompatibleAdapter {
    /// Creates an adapter targeting an OpenAI-compatible base URL.
    #[must_use]
    pub fn new(endpoint: impl Into<String>) -> Self {
        Self {
            endpoint: endpoint.into(),
        }
    }

    /// Configured endpoint URL.
    #[must_use]
    pub fn endpoint(&self) -> &str {
        &self.endpoint
    }
}

impl InferenceBackend for OpenAiCompatibleAdapter {
    fn capabilities(&self) -> BackendCapabilities {
        BackendCapabilities {
            id: "openai-compatible".to_owned(),
            display_name: "OpenAI-Compatible Endpoint".to_owned(),
            supported_formats: vec![ModelFormat::OpenAiRemote, ModelFormat::Custom],
            supported_accelerators: vec![
                AcceleratorVendor::CpuOnly,
                AcceleratorVendor::Nvidia,
                AcceleratorVendor::Amd,
                AcceleratorVendor::Apple,
                AcceleratorVendor::Vulkan,
                AcceleratorVendor::Intel,
            ],
            supported_quantizations: vec![
                Quantization::Q4,
                Quantization::Q8,
                Quantization::Fp16,
                Quantization::Fp32,
            ],
            max_context_length: 200_000,
            supports_batching: true,
            supports_distributed: true,
            is_remote_cloud: !self.endpoint.contains("127.0.0.1")
                && !self.endpoint.contains("localhost"),
        }
    }

    fn is_available(&self) -> bool {
        !self.endpoint.is_empty()
    }
}

/// Registry of pluggable AI inference backends.
#[derive(Default)]
pub struct BackendRegistry {
    backends: RwLock<BTreeMap<String, Arc<dyn InferenceBackend>>>,
}

impl BackendRegistry {
    /// Creates a registry pre-populated with all built-in lazy adapters.
    #[must_use]
    pub fn with_builtin_adapters() -> Self {
        let reg = Self::default();
        let _ = reg.register(Arc::new(LlamaCppAdapter));
        let _ = reg.register(Arc::new(OllamaAdapter));
        let _ = reg.register(Arc::new(OnnxRuntimeAdapter));
        let _ = reg.register(Arc::new(VllmAdapter));
        let _ = reg.register(Arc::new(OpenAiCompatibleAdapter::new(
            "http://127.0.0.1:8080/v1",
        )));
        reg
    }

    /// Registers a backend adapter.
    pub fn register(&self, backend: Arc<dyn InferenceBackend>) -> Result<()> {
        let id = backend.capabilities().id;
        let mut guard = self.backends.write().map_err(|_| AiError::LockPoisoned)?;
        guard.insert(id, backend);
        Ok(())
    }

    /// Lists all registered backends and their availability.
    pub fn list(&self) -> Result<Vec<(BackendCapabilities, bool)>> {
        let guard = self.backends.read().map_err(|_| AiError::LockPoisoned)?;
        Ok(guard
            .values()
            .map(|b| (b.capabilities(), b.is_available()))
            .collect())
    }

    /// Validates compatibility for a specific backend ID.
    pub fn verify_compatible(
        &self,
        backend_id: &str,
        format: ModelFormat,
        quant: Quantization,
        hardware: &AiHardwareProfile,
    ) -> Result<BackendCapabilities> {
        let guard = self.backends.read().map_err(|_| AiError::LockPoisoned)?;
        let backend = guard
            .get(backend_id)
            .ok_or_else(|| AiError::NotFound(backend_id.to_owned()))?;
        backend.check_compatibility(format, quant, hardware)?;
        Ok(backend.capabilities())
    }
}
