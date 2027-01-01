//! **Phase 31 — AI Hardware Detection Engine & Adaptive Execution Modes**.
//!
//! Probes CPU cores, architecture, ISA extensions, RAM, and GPU/accelerator backends
//! (NVIDIA CUDA, AMD `ROCm`, Apple Metal, Vulkan, CPU-only) without assuming any GPU
//! or proprietary driver is installed.

use serde::{Deserialize, Serialize};
use vorqex_core::SystemProfile;
use vorqex_runtime_manager::find_in_path;

/// GPU / accelerator vendor classification.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum AcceleratorVendor {
    /// NVIDIA GPU (CUDA).
    Nvidia,
    /// AMD GPU (`ROCm`).
    Amd,
    /// Intel GPU / NPU.
    Intel,
    /// Apple Silicon GPU (Metal).
    Apple,
    /// Generic Vulkan-capable accelerator.
    Vulkan,
    /// CPU-only execution.
    CpuOnly,
}

/// Detected accelerator device or runtime capability.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct AcceleratorInfo {
    /// Hardware vendor.
    pub vendor: AcceleratorVendor,
    /// Human-readable device or backend name.
    pub name: String,
    /// Estimated VRAM in MiB if discoverable.
    pub vram_mb: Option<u64>,
    /// Driver or toolkit indicator.
    pub driver_hint: Option<String>,
}

/// Adaptive AI operating profiles (AI Master Spec Section 5).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum AiExecutionMode {
    /// CPU-first, small quantized models, single model, aggressive idle unloading.
    Nano,
    /// CPU + compatible GPU, quantized models, on-demand loading.
    Lite,
    /// GPU where available, multiple models, request batching, embeddings.
    Standard,
    /// High-throughput batching, KV-cache optimization, multiple workers.
    Performance,
    /// Multi-GPU, distributed inference, HA load balancing.
    Enterprise,
}

impl AiExecutionMode {
    /// Recommended maximum concurrent loaded models for this profile.
    #[must_use]
    pub const fn max_loaded_models(self) -> usize {
        match self {
            Self::Nano => 1,
            Self::Lite => 2,
            Self::Standard => 4,
            Self::Performance => 8,
            Self::Enterprise => 32,
        }
    }

    /// Idle unload timeout in seconds.
    #[must_use]
    pub const fn idle_unload_secs(self) -> u64 {
        match self {
            Self::Nano => 60,
            Self::Lite => 300,
            Self::Standard => 900,
            Self::Performance => 1800,
            Self::Enterprise => 3600,
        }
    }
}

/// Complete AI hardware capability snapshot.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct AiHardwareProfile {
    /// Operating system identifier.
    pub os: String,
    /// CPU architecture (`x86_64`, `aarch64`, etc.).
    pub arch: String,
    /// Logical CPU cores.
    pub cpu_cores: usize,
    /// Detected CPU SIMD/ISA flags (e.g., `avx2`, `avx512f`, `neon`).
    pub cpu_isa_flags: Vec<String>,
    /// Total system RAM in MiB.
    pub total_ram_mb: u64,
    /// Available system RAM in MiB.
    pub available_ram_mb: u64,
    /// Detected GPU/accelerator devices.
    pub accelerators: Vec<AcceleratorInfo>,
    /// Recommended adaptive AI execution mode.
    pub recommended_mode: AiExecutionMode,
}

impl AiHardwareProfile {
    /// Probes the local machine for CPU, RAM, ISA flags, and accelerators.
    #[must_use]
    pub fn detect() -> Self {
        let sys = SystemProfile::detect();
        let total_ram_mb = sys.total_ram_mb.unwrap_or(2048);
        let available_ram_mb = sys.available_ram_mb.unwrap_or(total_ram_mb / 2);
        let cpu_isa_flags = detect_cpu_isa_flags();
        let accelerators = detect_accelerators(&sys.os, &sys.arch);
        let has_gpu = accelerators
            .iter()
            .any(|a| a.vendor != AcceleratorVendor::CpuOnly);
        let gpu_mem_mb: u64 = accelerators.iter().filter_map(|a| a.vram_mb).sum();

        let recommended_mode = recommend_ai_mode(total_ram_mb, has_gpu, gpu_mem_mb);

        Self {
            os: sys.os,
            arch: sys.arch,
            cpu_cores: sys.cpu_cores,
            cpu_isa_flags,
            total_ram_mb,
            available_ram_mb,
            accelerators,
            recommended_mode,
        }
    }

    /// Returns `true` if at least one non-CPU accelerator is available.
    #[must_use]
    pub fn has_gpu(&self) -> bool {
        self.accelerators
            .iter()
            .any(|a| a.vendor != AcceleratorVendor::CpuOnly)
    }

    /// Total reported VRAM across all accelerators in MiB.
    #[must_use]
    pub fn total_vram_mb(&self) -> u64 {
        self.accelerators.iter().filter_map(|a| a.vram_mb).sum()
    }
}

/// Recommends an adaptive [`AiExecutionMode`] from RAM and GPU resources.
#[must_use]
pub const fn recommend_ai_mode(
    total_ram_mb: u64,
    has_gpu: bool,
    gpu_mem_mb: u64,
) -> AiExecutionMode {
    if total_ram_mb >= 32_768 && gpu_mem_mb >= 24_576 {
        AiExecutionMode::Enterprise
    } else if total_ram_mb >= 16_384 && has_gpu && gpu_mem_mb >= 12_288 {
        AiExecutionMode::Performance
    } else if total_ram_mb >= 8_192 && has_gpu {
        AiExecutionMode::Standard
    } else if total_ram_mb >= 4_096 {
        AiExecutionMode::Lite
    } else {
        AiExecutionMode::Nano
    }
}

fn detect_cpu_isa_flags() -> Vec<String> {
    let mut flags = Vec::new();
    if let Ok(cpuinfo) = std::fs::read_to_string("/proc/cpuinfo") {
        if let Some(line) = cpuinfo
            .lines()
            .find(|l| l.starts_with("flags") || l.starts_with("Features"))
        {
            for candidate in ["avx2", "avx512f", "fma", "f16c", "neon", "asimd", "sve"] {
                if line.split_whitespace().any(|tok| tok == candidate) {
                    flags.push(candidate.to_owned());
                }
            }
        }
    }
    flags
}

fn detect_accelerators(os: &str, arch: &str) -> Vec<AcceleratorInfo> {
    let mut found = Vec::new();

    if find_in_path("nvidia-smi").is_some() {
        found.push(AcceleratorInfo {
            vendor: AcceleratorVendor::Nvidia,
            name: "NVIDIA CUDA Accelerator".to_owned(),
            vram_mb: None,
            driver_hint: Some("nvidia-smi detected".to_owned()),
        });
    }

    if find_in_path("rocminfo").is_some() || find_in_path("rocm-smi").is_some() {
        found.push(AcceleratorInfo {
            vendor: AcceleratorVendor::Amd,
            name: "AMD ROCm Accelerator".to_owned(),
            vram_mb: None,
            driver_hint: Some("rocm tools detected".to_owned()),
        });
    }

    if os == "macos" && arch == "aarch64" {
        found.push(AcceleratorInfo {
            vendor: AcceleratorVendor::Apple,
            name: "Apple Silicon Metal GPU".to_owned(),
            vram_mb: None,
            driver_hint: Some("Metal unified memory".to_owned()),
        });
    }

    if find_in_path("vulkaninfo").is_some() {
        found.push(AcceleratorInfo {
            vendor: AcceleratorVendor::Vulkan,
            name: "Vulkan Compute Device".to_owned(),
            vram_mb: None,
            driver_hint: Some("vulkaninfo detected".to_owned()),
        });
    }

    if found.is_empty() {
        found.push(AcceleratorInfo {
            vendor: AcceleratorVendor::CpuOnly,
            name: format!("CPU Fallback ({arch})"),
            vram_mb: None,
            driver_hint: None,
        });
    }

    found
}
