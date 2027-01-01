# VORQEX

**One Platform. Every Runtime. Every Server.**  
*Powerful Infrastructure. Minimal Resources.*

VORQEX is an independent, modular, ultra-lightweight universal runtime and infrastructure platform written in Rust. It combines process management, universal language runtimes, container management, build automation, distributed orchestration, and the custom XScript automation language under one unified CLI (`xrun`) and node agent (`vorqex-agent`).

---

## Documentation

- **Master Architecture Specification:** [docs/MASTER_SPEC.md](docs/MASTER_SPEC.md)
- **AI Infrastructure & Enterprise Security Specification:** [docs/AI_SECURITY_MASTER_SPEC.md](docs/AI_SECURITY_MASTER_SPEC.md)
- **Development Roadmap:** [docs/ROADMAP.md](docs/ROADMAP.md)
- **AI Agent Development Rules:** [AGENTS.md](AGENTS.md)
- **Architecture Decision Records:**
  - [ADR-0001: Project Foundation](docs/adr/0001-project-foundation.md)
  - [ADR-0002: Cross-Platform OS Abstraction Layer](docs/adr/0002-cross-platform-os-abstraction.md)
  - [ADR-0003: Core Engine Architecture](docs/adr/0003-core-engine-architecture.md)
  - [ADR-0004: Database Engine Architecture](docs/adr/0004-database-engine.md)
  - [ADR-0005: Security Engine Architecture](docs/adr/0005-security-engine.md)
  - [ADR-0006: Process Engine Architecture](docs/adr/0006-process-engine.md)
  - [ADR-0007: Native Execution Engine Architecture](docs/adr/0007-native-execution-engine.md)
  - [ADR-0008: Universal Runtime Manager & Lazy Loader](docs/adr/0008-runtime-manager.md)
  - [ADR-0009: Native Toolchain Manager Architecture](docs/adr/0009-native-toolchain-manager.md)
  - [ADR-0010: Unified Ecosystem Runtime Crate & .NET Runtime](docs/adr/0010-dotnet-runtime.md)
  - [ADR-0011: JVM Ecosystem Runtime Adapter](docs/adr/0011-jvm-runtime.md)
  - [ADR-0012: Scripting Ecosystem Runtime Adapters](docs/adr/0012-scripting-runtimes.md)
  - [ADR-0013: Additional Runtimes & WebAssembly/WASI](docs/adr/0013-additional-and-wasm-runtimes.md)
  - [ADR-0014: Universal Build Engine & Build Cache](docs/adr/0014-universal-build-engine.md)
  - [ADR-0015: Independent OCI Container Engine](docs/adr/0015-container-engine.md)
  - [ADR-0016: OCI Content-Addressed Image Engine](docs/adr/0016-image-engine.md)
  - [ADR-0017: Cross-Platform Storage Engine](docs/adr/0017-storage-engine.md)
  - [ADR-0018: Application Deployment Engine](docs/adr/0018-deployment-engine.md)
  - [ADR-0019: Networking, Load Balancing & Health Probes](docs/adr/0019-networking-lb-health.md)
  - [ADR-0020: Distributed Orchestration, Scheduling, Auto-Scaling & Auto-Healing](docs/adr/0020-distributed-orchestration.md)
  - [ADR-0021: XScript Language, Automation Engine & Sandboxed Plugin System](docs/adr/0021-xscript-automation-plugins.md)
  - [ADR-0022: Full CLI, Control Plane API, Compatibility & Web Dashboard](docs/adr/0022-cli-control-plane-dashboard-compatibility.md)
  - [ADR-0023: Universal AI Infrastructure, Model Execution & Enterprise Security](docs/adr/0023-ai-infrastructure-and-enterprise-security.md)
  - [ADR-0024: Ultra-Lightweight Resource Optimization Engine & Binary Size Tuning](docs/adr/0024-resource-optimization-engine.md)

---

## Current Status: All 8 Milestones Complete (Phases 1–36)

| Workspace Member | Path | Purpose |
|---|---|---|
| `vorqex-core` | `crates/core` | Unified errors, adaptive operating modes (`Nano`–`Enterprise`), Cross-Platform OS Abstraction Layer (Linux, Windows, macOS, BSD, Android), Core Engine (`EventBus`, `StateStore`, `LifecycleManager`, `TaskManager`, `PolicyEngine`), validated TOML config, tracing |
| `vorqex-database` | `crates/database` | Embedded SQLite metadata store (WAL, migrations, 9 indexed entities, atomic online backup & verified recovery), `MetadataStore` & `CacheStore` traits, `BoundedMemoryCache`, `CoreEngine` lifecycle integration |
| `vorqex-security` | `crates/security` | Argon2id auth, HMAC-SHA256 tokens, RBAC, AES-256-GCM `SecretVault` with key rotation, TLS/mTLS validation, cross-platform `IsolationProfile`, Ed25519 artifact signing & SBOM, dual-path `AuditLogger` |
| `vorqex-process-engine` | `crates/process-engine` | Independent cross-platform process manager & supervisor: crash recovery with exponential backoff, bounded stdout/stderr log ring buffers, env isolation by default, live RSS telemetry, graceful shutdown |
| `vorqex-native-engine` | `crates/native-engine` | Cross-OS native binary inspection (ELF, PE, Mach-O, WASM detection, scripts), SHA-256 & Ed25519 pre-execution runtime verification, supervised native execution & bounded `run_once` |
| `vorqex-runtime-manager` | `crates/runtime-manager` | Common `RuntimeAdapter` trait, Lazy Runtime Loader & `RuntimeRegistry`, cross-platform `PATH`/version probing, Universal Execution API (`execute_app` with `"auto"` detection) |
| `vorqex-toolchain-manager` | `crates/toolchain-manager` | Native toolchain discovery, bounded compilation with SHA-256 hashing, and `RuntimeAdapter`s for Rust, Go, C/C++, Assembly, and Objective-C |
| `vorqex-runtime` | `crates/runtime` | Modular language ecosystem runtime adapters: .NET, JVM, Scripting (12 runtimes), Additional (Swift, Dart, Elixir, Erlang), and WebAssembly/WASI |
| `vorqex-build-engine` | `crates/build-engine` | Multi-ecosystem build planning (9 ecosystems), deterministic SHA-256 fingerprinting, tamper-checked `BuildCache`, SBOM generation, and Ed25519 signing |
| `vorqex-container-engine` | `crates/container-engine` | Independent, rootless-by-default OCI Runtime Spec v1.2 container engine with cross-OS capability enforcement and `ProcessEngine` supervision |
| `vorqex-image-engine` | `crates/image-engine` | OCI Image Layout v1.0.0 content-addressed image store: deduplicated blobs, SBOM & Ed25519 manifest signing, integrity verification, safe `rootfs` unpacking, and blob pruning |
| `vorqex-storage` | `crates/storage` | Rootless named persistent volumes, quota tracking, and SHA-256 verified point-in-time snapshots & restores |
| `vorqex-deployment-engine` | `crates/deployment-engine` | Multi-replica rollouts, just-in-time `SecretVault` injection, scaling, revision persistence, and one-step rollback |
| `vorqex-networking` | `crates/networking` | Virtual networks, internal DNS (`*.vorqex.local`), default-deny network policies, health-aware `LoadBalancer`, and real TCP/HTTP/Command health probes |
| `vorqex-orchestration` | `crates/orchestration` | Multi-node registry, intelligent scheduler, desired-state reconciliation, leader election, auto-scaling, and auto-healing |
| `vorqex-xscript` | `crates/xscript` | Complete XScript lexer, AST, recursive-descent parser, and sandboxed interpreter with step-budget DoS protection |
| `vorqex-automation` | `crates/automation` | Bounded job queue with dead-lettering, event/schedule automation engine, and Ed25519-verified sandboxed plugin registry |
| `vorqex-compatibility` | `crates/compatibility` | Migration & compatibility adapters for PM2 `ecosystem.config.json`, `Dockerfile` (rootless), and Kubernetes JSON |
| `vorqex-ai-engine` | `crates/ai-engine` | AI hardware detection, GGUF/SafeTensors/ONNX compatibility, lazy backends (`llama.cpp`, `Ollama`, `ONNX`, `vLLM`, `OpenAI`), privacy-first router, ACL RAG, multi-agent guard, AI Action Levels 0–4 & threat response |
| `vorqex-resource-manager` | `crates/resource-manager` | Ultra-lightweight resource optimization: mode-aware `MemoryManager`, Linux PSI `ResourcePressureManager`, pressure-shrinking `IntelligentCacheManager`, `PowerManager`, and zero-daemon `LightweightMonitor` |
| `xrun` | `binaries/cli` | Unified CLI (`deploy`, `list`, `status`, `scale`, `restart`, `stop`, `delete`, `logs`, `monitor`, `optimize`, `runtime`, `run`, `migrate`, `ai`, `servers`, `cluster`, `doctor`, `init`, `info`, `update`) |
| `vorqex-control-plane` | `binaries/control-plane` | Lightweight HTTP/1.1 JSON control plane REST API server for CLI and Web Dashboard |
| `vorqex-agent` | `binaries/node-agent` | Lightweight Tokio node agent powered by `CoreEngine` + `DatabaseEngine` + `SecurityEngine` + `ProcessEngine` |
| `dashboard` | `dashboard/` | Independently deployable React + TypeScript + Tailwind CSS Web Dashboard (19 core + AI & Security views) |

---

## Quick Start

```bash
# Build and run tests
cargo test --workspace

# Build optimized release binaries
cargo build --release

# Inspect host hardware, recommended operating mode, and Linux isolation readiness
./target/release/xrun doctor

# Initialize a vorqex.toml in a project directory with automatic runtime detection
./target/release/xrun init .

# Run the lightweight node agent in Nano mode
./target/release/vorqex-agent --mode nano

# Run Phase 1 baseline benchmark (binary sizes, startup latency, idle RSS)
./benchmarks/phase1_baseline.sh
```

---

## Phase 1 Baseline Measurements (Linux x86_64)

| Metric | Measured | Specification Target |
|---|---|---|
| `vorqex-agent` release binary | 1.4 MB | Lightweight |
| `xrun` release binary | 1.3 MB | Lightweight |
| Nano mode startup latency | ~1.38 ms | < 1,000 ms |
| Nano mode idle RSS | ~3.13 MB (3,204 KiB) | < 30 MB |
| Lite mode idle RSS | ~3.11 MB (3,188 KiB) | < 60 MB |
