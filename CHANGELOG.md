# Changelog — VORQEX

All notable changes to VORQEX are documented in this file.

## [0.1.0] — Milestone 1–7 Core Platform Release

### Milestone 1: Foundation (Phases 1–4)
- Rust 2024 workspace with `unsafe_code = "forbid"`, Clippy pedantic enforcement, and size-optimized release builds.
- Cross-Platform OS Abstraction Layer (`LinuxAdapter`, `WindowsAdapter`, `MacOsAdapter`, `BsdAdapter`, `AndroidAdapter`) and capability matrix.
- `CoreEngine` (`EventBus`, `StateStore`, `LifecycleManager`, `TaskManager`, `PolicyEngine`).
- `vorqex-database` embedded SQLite engine (WAL, foreign keys, 9 indexed entities, atomic backup & integrity-verified recovery) and `BoundedMemoryCache`.
- `vorqex-security` (Argon2id, HMAC-SHA256 tokens, wildcard RBAC, AES-256-GCM `SecretVault` with key rotation, TLS/mTLS validation, `IsolationProfile`, Ed25519 artifact signing, SBOM, dual-path `AuditLogger`).

### Milestone 2: Universal Runtime (Phases 5–13)
- `vorqex-process-engine`: cross-platform async process supervision, exponential backoff restarts, bounded log ring buffers, env isolation by default.
- `vorqex-native-engine`: ELF/PE/Mach-O/WASM binary inspection, SHA-256 & Ed25519 pre-execution verification.
- `vorqex-runtime-manager`, `vorqex-toolchain-manager`, `vorqex-runtime`: 25 universal runtimes lazily probed across Native, .NET, JVM, Scripting (12), Additional (Swift/Dart/Elixir/Erlang), and WebAssembly/WASI.
- `vorqex-build-engine`: 9-ecosystem build planner, deterministic SHA-256 fingerprinting, tamper-checked `BuildCache`, SBOM + Ed25519 signing.

### Milestone 3: Container Infrastructure (Phases 14–16)
- `vorqex-container-engine`: rootless-by-default OCI Runtime Spec v1.2 bundle generator & supervised runtime.
- `vorqex-image-engine`: OCI Image Layout v1.0.0 content-addressed store, SBOM/Ed25519 verification, path-traversal-safe unpacking, blob pruning.
- `vorqex-storage`: rootless named volumes, quotas, SHA-256 verified snapshots & restores.

### Milestone 4: Application Management (Phases 17–20)
- `vorqex-deployment-engine`: multi-replica rollouts, just-in-time `SecretVault` injection, scaling, revision persistence, rollback.
- `vorqex-networking`: virtual networks, `*.vorqex.local` DNS, default-deny policies, health-aware `LoadBalancer`, async TCP/HTTP/Command health probes.

### Milestone 5: Distributed Infrastructure (Phases 21–25)
- `vorqex-orchestration`: `NodeRegistry`, `IntelligentScheduler`, desired-state reconciliation, Raft-style `LeaderElector`, `AutoScaler`, and `AutoHealer`.

### Milestone 6: Scripting & Automation (Phases 26–28)
- `vorqex-xscript`: complete XScript lexer, AST, parser, and sandboxed interpreter (`max_steps` DoS guard).
- `vorqex-automation`: bounded job queue with dead-lettering, event/schedule automation, and Ed25519-verified sandboxed `PluginRegistry`.

### Milestone 7: User Experience & Release (Phases 29–30)
- `vorqex-compatibility`: PM2 `ecosystem.config.json`, `Dockerfile`, and Kubernetes JSON import adapters.
- `vorqex-control-plane`: lightweight HTTP/1.1 JSON control plane API server.
- Full `xrun` CLI lifecycle commands and independently deployable React + TypeScript + Tailwind CSS Web Dashboard (`dashboard/`).
