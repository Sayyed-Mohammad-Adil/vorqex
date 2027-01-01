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
- [ ] **Phase 3: Database Engine** *(Next)*
- [ ] **Phase 4: Security Engine**

## Milestone 2: Universal Runtime
- [ ] **Phase 5: Process Engine**
- [ ] **Phase 6: Native Execution Engine**
- [ ] **Phase 7: Runtime Manager**
- [ ] **Phase 8: Native Toolchain Manager**
- [ ] **Phase 9: .NET Runtime**
- [ ] **Phase 10: JVM Runtime**
- [ ] **Phase 11: Scripting Runtimes**
- [ ] **Phase 12: Additional Runtimes**
- [ ] **Phase 13: Universal Build Engine**

## Milestone 3: Container Infrastructure
- [ ] **Phase 14: Container Engine**
- [ ] **Phase 15: Image Engine**
- [ ] **Phase 16: Storage Engine**

## Milestone 4: Application Management
- [ ] **Phase 17: Deployment Engine**
- [ ] **Phase 18: Networking Engine**
- [ ] **Phase 19: Load Balancing**
- [ ] **Phase 20: Application Health**

## Milestone 5: Distributed Infrastructure
- [ ] **Phase 21: Node Agent**
- [ ] **Phase 22: Orchestration Engine**
- [ ] **Phase 23: Scheduler Engine**
- [ ] **Phase 24: Auto Scaling**
- [ ] **Phase 25: Auto Healing**

## Milestone 6: Scripting and Automation
- [ ] **Phase 26: XScript Language**
- [ ] **Phase 27: Automation Engine**
- [ ] **Phase 28: Plugin System**

## Milestone 7: User Experience and Release
- [ ] **Phase 29: CLI and Dashboard**
- [ ] **Phase 30: Production Release**
