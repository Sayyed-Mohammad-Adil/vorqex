# VORQEX Development Roadmap (30 Phases)

Tracks progress against `docs/MASTER_SPEC.md`. Only one phase is developed at a time.

## Milestone 1: Foundation
- [x] **Phase 1: Project Foundation** *(Completed)*
  - Cargo workspace, release/size profiles, lints, Git setup, Master Spec & ADR docs
  - `vorqex-core` foundation: error model, adaptive operating modes (`Nano`..`Enterprise`), hardware/system probing, TOML configuration engine, structured tracing bootstrap
  - `xrun` CLI foundation (`doctor`, `init`, `info`, `--version`)
  - `vorqex-agent` minimal bootstrap with configurable Tokio workers & graceful shutdown
  - Unit tests, integration tests, startup latency & idle RSS measurement script
- [x] **Phase 2: Core Engine** *(Completed)*
  - Cross-Platform Universal OS Abstraction Layer (`vorqex_core::os`): `OsAdapter` trait, `OsCapabilityMatrix`, `LinuxAdapter`, `WindowsAdapter`, `MacOsAdapter`, `BsdAdapter` (FreeBSD/OpenBSD/NetBSD), `AndroidAdapter`, explicit `UnsupportedCapability` errors
  - Core Platform Engine (`vorqex_core::engine`): bounded `EventBus`, versioned bounded `StateStore`, ordered `LifecycleManager`, bounded `TaskManager`, and `PolicyEngine` (rootless default + OS capability gating)
  - `vorqex-agent` wired to `CoreEngine` lifecycle; `xrun doctor` wired to OS Adapter & Capability Matrix
  - Multi-OS CI workflow (`.github/workflows/ci.yml`) for Linux, Windows, and macOS
- [x] **Phase 3: Database Engine** *(Completed)*
  - `vorqex-database` crate (`crates/database`) with bundled SQLite (`rusqlite`), WAL mode, foreign keys, transactional schema migrations (`migrations/sqlite/0001_initial_schema.sql`), and B-tree indexes across all 9 entities
  - Backend-agnostic `MetadataStore` and `CacheStore` traits (`BoundedMemoryCache` offline-first fallback; PostgreSQL & Redis configuration boundaries)
  - Atomic online SQLite backup (`backup_to`) and integrity-verified recovery (`recover_from_backup`)
  - `DatabaseEngine` integrated into `CoreEngine` lifecycle (`vorqex-agent`: zero-DB in Nano mode, automatic SQLite in Lite+ modes)
- [x] **Phase 4: Security Engine** *(Completed — Milestone 1 Complete)*
  - `vorqex-security` crate (`crates/security`): Argon2id password hashing, HMAC-SHA256 bearer tokens with expiration & zeroized keys, least-privilege wildcard RBAC, AES-256-GCM encrypted `SecretVault` with AAD binding & atomic key rotation
  - TLS / mTLS configuration validation (`TlsConfig`), cross-platform `IsolationProfile` & plugin `SandboxPermission` checks validated against `OsCapabilityMatrix`
  - Supply-chain security: SHA-256 digests, Ed25519 artifact signing & verification (`ArtifactSigner`, `verify_signed_artifact`), and `SbomManifest`
  - Dual-path `AuditLogger` (`EventBus` + `MetadataStore`) and `SecurityEngine` integrated into `CoreEngine` & `vorqex-agent`

## Milestone 2: Universal Runtime
- [x] **Phase 5: Process Engine** *(Completed)*
  - `vorqex-process-engine` crate (`crates/process-engine`): cross-platform async child process spawning (`tokio::process`), crash-recovery supervisor with capped exponential backoff (`Never`, `OnFailure`, `Always`), bounded stdout/stderr `LogRingBuffer`, live `ProcessInfo` + `VmRSS` probing, environment isolation by default (`inherit_env = false`), and `IsolationProfile` validation against `OsCapabilityMatrix`
  - Integrated into `CoreEngine` lifecycle and `vorqex-agent` (graceful termination of all child processes on shutdown)
- [x] **Phase 6: Native Execution Engine** *(Completed)*
  - `vorqex-native-engine` crate (`crates/native-engine`): zero-dependency cross-OS binary inspector (`ELF`, `PE`, `Mach-O`, `WASM` detection, shebang scripts), SHA-256 pinning, Ed25519 `SignedArtifact` runtime verification before spawn, supervised execution via `ProcessEngine`, and timeout-bounded `run_once` execution
- [x] **Phase 7: Runtime Manager** *(Completed)*
  - `vorqex-runtime-manager` crate (`crates/runtime-manager`): common `RuntimeAdapter` trait, Lazy Runtime Loader & `RuntimeRegistry` with cached availability probing, cross-platform `find_in_path` / `probe_version`, built-in `NativeBinaryAdapter`, Universal Execution API (`RuntimeManager::execute_app` with `"auto"` detection & `runtime_configs` persistence), and `xrun runtime list` / `xrun runtime check` CLI commands
- [x] **Phase 8: Native Toolchain Manager** *(Completed)*
  - `vorqex-toolchain-manager` crate (`crates/toolchain-manager`): lazy discovery and bounded-timeout compilation for C (GCC/Clang), C++ (G++/Clang++), Assembly (NASM/GAS), Rust (`rustc`/Cargo), Go, and Objective-C (Clang) with SHA-256 artifact hashing
  - `RuntimeAdapter` implementations (`RustRuntimeAdapter`, `GoRuntimeAdapter`, `CCppRuntimeAdapter`, `AssemblyRuntimeAdapter`, `ObjectiveCRuntimeAdapter`) registered into `xrun runtime list`
- [x] **Phase 9: .NET Runtime** *(Completed)*
  - `vorqex-runtime` crate (`crates/runtime`): `.NET` ecosystem module (`dotnet.rs`) supporting C# (`.csproj`), F# (`.fsproj`), VB.NET (`.vbproj`), Solution (`.sln`), ASP.NET Core (`Microsoft.NET.Sdk.Web`) & `<TargetFramework>` detection, `dotnet --list-runtimes` parsing, runtime-only `.dll` launch and SDK `dotnet run` launch plans, registered lazily into `xrun runtime list`
- [x] **Phase 10: JVM Runtime** *(Completed)*
  - `vorqex_runtime::jvm`: detects Java (Maven/Gradle), Kotlin (`build.gradle.kts`), Scala (`build.sbt`), Groovy, Clojure (`deps.edn`/`project.clj`), and standalone `.jar` artifacts; lazily probes `java -version`; launches with memory-aware flags (`-XX:+UseContainerSupport`, `-XX:MaxRAMPercentage=75.0`); registered into `xrun runtime list`
- [x] **Phase 11: Scripting Runtimes** *(Completed)*
  - `vorqex_runtime::scripting`: data-driven `ScriptingRuntimeAdapter` covering all 12 scripting runtimes (`nodejs`, `deno`, `bun`, `python`, `php`, `ruby`, `lua`, `perl`, `r`, `julia`, `haskell`, `ocaml`) with Python `.venv` auto-resolution, Node.js `package.json` `"main"` detection, Deno/Bun `run` prefixing, and live `xrun runtime list` integration
- [x] **Phase 12: Additional Runtimes** *(Completed)*
  - `vorqex_runtime::additional`: lazy adapters for Swift (with `python-swiftclient` disambiguation), Dart, Elixir (BEAM/Mix), and Erlang/OTP
  - `vorqex_runtime::wasm`: WebAssembly / WASI adapter (`wasmtime`, `wasmer`, `wazero`, `wasm3`) with pre-execution `\0asm` binary header validation and sandboxed `--dir=.` preopens
  - All 25 universal language & execution format adapters registered lazily in `xrun runtime list`
- [x] **Phase 13: Universal Build Engine** *(Completed — Milestone 2 Complete)*
  - `vorqex-build-engine` crate (`crates/build-engine`): multi-ecosystem build planning (`Rust`, `Go`, `.NET`, `Maven`, `Gradle`, `Node.js`, `Python`, `CMake`, `Make`), deterministic SHA-256 source fingerprinting, tamper-checked bounded `BuildCache`, automated `SbomManifest` generation, and Ed25519 `ArtifactSigner` attestations
  - Preserved `docs/AI_SECURITY_MASTER_SPEC.md` as companion Master Specification for AI Infrastructure & Enterprise Security

## Milestone 3: Container Infrastructure
- [x] **Phase 14: Container Engine** *(Completed)*
  - `vorqex-container-engine` crate (`crates/container-engine`): OCI Runtime Spec v1.2 (`config.json` + `rootfs/`) bundle generator with rootless UID/GID mappings, dropped capabilities, `noNewPrivileges: true`, read-only rootfs defaults, and cgroups v2 memory/CPU limits
  - Cross-platform `ContainerEngine` (`create`, `start`, `stop`, `remove`, `inspect`, `list`, `logs`, `oci_config`) backed by `ProcessEngine` supervision, `OsCapabilityMatrix` enforcement, and `CoreEngine` lifecycle shutdown
- [x] **Phase 15: Image Engine** *(Completed)*
  - `vorqex-image-engine` crate (`crates/image-engine`): OCI Image Layout v1.0.0 (`oci-layout`, `index.json`, `blobs/sha256/*`), canonical image reference parser, content-addressed blob deduplication, `pack_from_dir` with SBOM + Ed25519 manifest signing, SHA-256 + signature `verify_image`, path-traversal-safe `unpack_to_rootfs`, zero-copy `tag`, and `prune_unreferenced_blobs`
- [x] **Phase 16: Storage Engine** *(Completed — Milestone 3 Complete)*
  - `vorqex-storage` crate (`crates/storage`): rootless named persistent volumes, quota tracking (`check_quota`), and SHA-256 verified point-in-time snapshots & restores (`create_snapshot`, `restore_snapshot`)

## Milestone 4: Application Management
- [x] **Phase 17: Deployment Engine** *(Completed)*
  - `vorqex-deployment-engine` crate (`crates/deployment-engine`): multi-replica rollouts, just-in-time `SecretVault` injection, scaling, `MetadataStore` revision persistence, and one-step `rollback`
- [x] **Phase 18: Networking Engine** *(Completed)*
  - `vorqex_networking::network`: virtual networks, internal DNS (`*.vorqex.local`), and default-deny cross-service `NetworkPolicyRule` enforcement
- [x] **Phase 19: Load Balancing** *(Completed)*
  - `vorqex_networking::load_balancer`: health-aware `LoadBalancer` pools (`RoundRobin`, `WeightedRoundRobin`, `LeastConnections`) with active connection tracking and automatic failover
- [x] **Phase 20: Application Health** *(Completed — Milestone 4 Complete)*
  - `vorqex_networking::health`: async `Tcp`, `Http` (HTTP/1.1), and `Command` health probes with strict timeouts and `HealthTracker` consecutive-threshold state machine

## Milestone 5: Distributed Infrastructure
- [x] **Phase 21: Node Agent** *(Completed)*
  - `vorqex-orchestration` (`crates/orchestration`): `NodeRegistry`, `NodeRegistration`, `NodeResources`, heartbeat tracking, cordoning, and offline node detection
- [x] **Phase 22: Orchestration Engine** *(Completed)*
  - Desired-state `reconcile_workload` loop computing `ReconciliationPlan` (`to_launch`, `to_stop`, `unschedulable`), Raft-style `LeaderElector` with term fencing and lease renewal
- [x] **Phase 23: Scheduler Engine** *(Completed)*
  - `IntelligentScheduler` with CPU/memory/label/status filtering and spread/binpack scoring across cluster nodes
- [x] **Phase 24: Auto Scaling** *(Completed)*
  - `AutoScalePolicy` & `evaluate_autoscaling` with scale-up/scale-down thresholds, min/max bounds, and hysteresis cooldown
- [x] **Phase 25: Auto Healing** *(Completed — Milestone 5 Complete)*
  - `AutoHealer` detecting failed/offline nodes and emitting deterministic rescheduling actions

## Milestone 6: Scripting and Automation
- [x] **Phase 26: XScript Language** *(Completed)*
  - `vorqex-xscript` (`crates/xscript`): complete Lexer, AST, Recursive-Descent Parser, and Sandboxed Interpreter (`max_steps` DoS budget) supporting `project "..." { ... }`, `on <event> { ... }`, `let`, `if`/`else`, `while`, `fn`, stdlib infrastructure actions, and `xrun run <script.xs>` CLI execution
- [x] **Phase 27: Automation Engine** *(Completed)*
  - `vorqex-automation` (`crates/automation`): bounded job queue with backpressure, event-driven trigger dispatch, scheduled tasks, and dead-letter handling
- [x] **Phase 28: Plugin System** *(Completed — Milestone 6 Complete)*
  - `PluginRegistry` enforcing explicit `SandboxPermission` allowlists and Ed25519 manifest signature verification before plugin activation

## Milestone 7: User Experience and Release
- [x] **Phase 29: CLI and Dashboard** *(Completed)*
  - `vorqex-compatibility` (`crates/compatibility`): PM2 `ecosystem.config.json`, `Dockerfile` (rootless), and Kubernetes JSON manifest import adapters
  - `vorqex-control-plane` (`binaries/control-plane`): lightweight HTTP/1.1 JSON REST API (`/health`, `/api/v1/system`, `/api/v1/runtimes`, `/api/v1/apps`, `/api/v1/cluster/status`)
  - Full `xrun` CLI (`deploy`, `list`, `status`, `scale`, `restart`, `stop`, `delete`, `logs`, `monitor`, `servers`, `cluster status`, `migrate`, `runtime`, `run`, `doctor`, `init`, `info`, `update`)
  - Independently deployable React + TypeScript + Tailwind CSS Web Dashboard (`dashboard/`) covering all 19 core sections plus AI & Security views
- [x] **Phase 30: Production Release** *(Completed — Milestone 7 Complete)*
  - `CHANGELOG.md`, `docs/RELEASE.md`, ADR-0022, verified release binaries, and baseline benchmarks

## Milestone 8: AI Infrastructure & Enterprise Security (`docs/AI_SECURITY_MASTER_SPEC.md`)
- [x] **Phase 31: AI Engine, Hardware Detection & Model Compatibility (GGUF/SafeTensors/ONNX)** *(Completed)*
  - `vorqex-ai-engine` (`crates/ai-engine`): `AiHardwareProfile` (CPU/ISA/RAM/CUDA/ROCm/Metal/Vulkan/CPU-only), `AiExecutionMode` (`Nano`..`Enterprise`), and magic-byte `detect_model_format` (`GGUF`, `SafeTensors`, `ONNX`, `PyTorch`)
- [x] **Phase 32: AI Inference Backends (llama.cpp, Ollama, ONNX Runtime, vLLM, OpenAI-Compatible)** *(Completed)*
  - `BackendRegistry` & lazy adapters with explicit format, quantization, and accelerator compatibility checks
- [x] **Phase 33: Model Lifecycle, Registry, Optimization & Adaptive Execution Modes** *(Completed)*
  - `estimate_model_resources` (explicit `is_estimate: true` advisories), `RepositoryTrustPolicy` (allowlist/blocklist, license check, `forbid_remote_code`), strict RAM budget enforcement, and `ChecksumOnly` vs `PublisherSigned` (Ed25519) verification + quarantine
- [x] **Phase 34: AI Services, Universal AI API Gateway, Model Router & Task Queues** *(Completed)*
  - `AiServiceManager`, OpenAI-compatible contracts, privacy-preserving `ModelRouter` (blocks unauthorized cloud egress for `Private`/`Restricted` data), and bounded priority `BoundedAiQueue` with dead-lettering
- [x] **Phase 35: Multi-Agent, RAG Engine, AI Assistant & Optional Fine-Tuning** *(Completed)*
  - `AgentCoordinator` (zero privilege inheritance), `RagEngine` (chunking, trigram embeddings, cosine similarity, document-level ACLs, `<untrusted_document>` framing), and optional LoRA/QLoRA `validate_training_job`
- [x] **Phase 36: AI Security (Trust Boundaries, Prompt/Tool Defense, Action Levels 0–4) & Enterprise Threat Detection** *(Completed — All 36 Phases Complete)*
  - 10 `AiTrustBoundary` definitions, `PromptSecurityGuard` (injection detection, tool allowlist, secret redaction), `authorize_ai_action` (Levels 0–4, no self-elevation), `ThreatResponseEngine` (controlled quarantine/forensics, no blind restart), `xrun ai hardware/backends/estimate`, and `/api/v1/ai/*` endpoints
