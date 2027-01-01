# ADR-0023: Universal AI Infrastructure, Model Execution & Enterprise Security Engine

- **Status:** Accepted
- **Date:** 2027-01-01
- **Milestone:** 8 (Phases 31–36 — `docs/AI_SECURITY_MASTER_SPEC.md`)

## Context
`docs/AI_SECURITY_MASTER_SPEC.md` specifies a unified, lightweight, local-first AI infrastructure and enterprise security ecosystem integrated into VORQEX without forcing mandatory GPU, cloud, PostgreSQL, or Redis dependencies.

## Decision
Implemented `vorqex-ai-engine` (`crates/ai-engine`) with zero new external dependencies across six cohesive modules:
1. **`hardware`**: Probes CPU cores, architecture, SIMD/ISA flags (`/proc/cpuinfo`), RAM, and accelerators (NVIDIA CUDA, AMD ROCm, Apple Metal, Vulkan, CPU-only fallback) and recommends an adaptive `AiExecutionMode` (`Nano`..`Enterprise`).
2. **`models`**: Real magic-byte format detection (`GGUF`, `SafeTensors`, `ONNX`, `PyTorch`), transparent pre-install resource estimation (`is_estimate: true`), `RepositoryTrustPolicy` (allowlist/blocklist, license validation, never executes repo scripts), strict RAM budget enforcement on load, and explicit distinction between `ChecksumOnly` (SHA-256) and `PublisherSigned` (Ed25519).
3. **`backends`**: Pluggable `InferenceBackend` adapters (`llama.cpp`, `Ollama`, `ONNX Runtime`, `vLLM`, `OpenAI-compatible`) with lazy availability discovery and explicit hardware/format compatibility validation before launch.
4. **`services`**: `AiServiceManager`, OpenAI-compatible request contracts, privacy-preserving `ModelRouter` (never routes `Private`/`Restricted` data to cloud without explicit `allow_cloud_egress`), and bounded priority `BoundedAiQueue` with backpressure and dead-lettering.
5. **`agents_rag`**: Multi-agent `AgentCoordinator` preventing privilege inheritance across delegated tool calls, lightweight `RagEngine` with document-level ACLs and `<untrusted_document>` prompt-injection framing, and optional LoRA/QLoRA `validate_training_job` hardware preflight.
6. **`security`**: All 10 `AiTrustBoundary` definitions, `AiActionLevel` (Levels 0–4 — AI can never self-elevate), `PromptSecurityGuard` (injection detection, tool allowlist, secret redaction), and `ThreatResponseEngine` (controlled alert, quarantine, network isolation, credential revocation, forensic preservation — never blindly restarts compromised workloads).
