# VORQEX
## Universal Runtime & Infrastructure Platform
### FINAL MASTER ARCHITECTURE & DEVELOPMENT DIRECTIVE

**Tagline:** One Platform. Every Runtime. Every Server.

**Core Philosophy:** Powerful Infrastructure. Minimal Resources.

---

# 1. PROJECT VISION

Develop VORQEX, an independent, universal, lightweight and high-performance runtime and infrastructure platform.

VORQEX must combine the capabilities of:

- Process managers such as PM2.
- Container platforms such as Docker and Podman.
- Orchestration platforms such as Kubernetes.
- Universal application runtime managers.
- Build and dependency management systems.
- Infrastructure automation platforms.
- Distributed server management systems.

VORQEX must provide one unified interface for building, executing, isolating, deploying, monitoring, scaling and managing applications written in different programming languages.

The platform must work on low-end hardware as well as enterprise-grade servers.

**Fundamental requirement:** Never sacrifice lightweight performance for unnecessary complexity. Never sacrifice security or reliability for lightweight performance.

# 2. CORE TECHNOLOGY STACK

| Component | Technology |
|---|---|
| Core language | Rust |
| Async runtime | Tokio |
| Backend framework | Axum |
| CLI | Clap |
| Frontend | React + TypeScript |
| Styling | Tailwind CSS |
| Primary database | PostgreSQL |
| Local database | SQLite |
| Optional cache | Redis |
| Communication | REST + WebSocket |
| Serialization | Serde |
| Logging and tracing | tracing |
| Scripting language | Custom XScript |
| Testing | Cargo Test |
| Build system | Cargo |

Use stable and production-ready versions. Prefer minimal dependencies and actively maintained libraries.

# 3. UNIVERSAL LANGUAGE AND RUNTIME SUPPORT

Support the following ecosystems through specialized runtime and toolchain adapters.

### Native languages
- C — GCC / Clang
- C++ — GCC / Clang
- Assembly — NASM / GAS
- Rust — rustc / Cargo
- Go — Go toolchain
- Objective-C — Clang

### .NET ecosystem
- C#
- F#
- VB.NET
- ASP.NET Core
- .NET SDK and runtime

### JVM ecosystem
- Java
- Kotlin
- Scala
- Groovy
- Clojure

### Scripting ecosystems
- JavaScript — Node.js / Deno / Bun
- TypeScript — Node.js / Deno / Bun
- Python — CPython / PyPy
- PHP
- Ruby
- Lua
- Perl
- R
- Julia
- Haskell
- OCaml

### Additional runtimes
- Swift
- Dart
- Elixir
- Erlang

### Other execution formats
- WebAssembly
- WASI
- Native Linux executables
- Shared libraries
- Static binaries
- Custom runtimes

Implement a common runtime interface while maintaining specialized internal execution engines.

Do not attempt to recreate every compiler or runtime. Integrate existing toolchains through reliable adapters.

# 4. EIGHT MAJOR ARCHITECTURAL DOMAINS

## Domain 1: Core Platform
- Core engine
- Event system
- State management
- Lifecycle management
- Task management
- Database engine
- Security engine
- Configuration engine
- Secrets management
- Policy engine

## Domain 2: Universal Execution
- Native execution engine
- Process management engine
- Process supervision
- Runtime manager
- Runtime registry
- Universal execution API
- Application lifecycle manager
- WASM execution engine
- Resource isolation

## Domain 3: Build and Package
- Universal build engine
- Dependency manager
- Native toolchain manager
- Artifact engine
- Build cache
- Package registry
- Image registry
- SBOM generation
- Image signing and verification

## Domain 4: Container Infrastructure
- Independent container engine
- OCI compatibility
- Image engine
- Storage engine
- Volume management
- Snapshot management
- Networking engine
- DNS
- Rootless execution
- Linux namespaces
- cgroups v2
- Seccomp
- AppArmor / SELinux integration

## Domain 5: Application Deployment
- Deployment engine
- Application configuration
- Environment management
- Secret injection
- TLS certificate management
- API gateway
- Load balancing
- Health checks
- Deployment rollback
- Backup and recovery

## Domain 6: Distributed Infrastructure
- Control plane
- Node agent
- Cluster management
- Node communication
- Service discovery
- Orchestration engine
- Intelligent scheduler
- State reconciliation
- Leader election
- Distributed coordination
- Distributed locking
- Auto scaling
- Auto healing
- Resource quotas

## Domain 7: Automation
- XScript language
- XScript interpreter
- Automation engine
- Event-driven execution
- Scheduled tasks
- Job queue
- Plugin system
- Plugin permissions
- Infrastructure automation
- Policy-based automation

## Domain 8: Management and Developer Experience
- CLI
- Web dashboard
- Monitoring
- Logging
- Metrics
- Distributed tracing
- Alerts
- Compatibility APIs
- Docker integration
- Podman integration
- Kubernetes integration
- PM2 migration and compatibility

# 5. ULTRA-LIGHTWEIGHT ARCHITECTURE

This is a primary differentiator of VORQEX.

VORQEX must support low-end hardware that conventional heavyweight infrastructure platforms may not comfortably support.

### Hardware compatibility targets

| Available RAM | Intended operating mode |
|---|---|
| 1 GB | Nano agent and lightweight native processes |
| 2 GB | Lite single-node operation |
| 4 GB | Standard application and container workloads |
| 8 GB | Full local platform |
| 16 GB | Advanced infrastructure workloads |
| 32 GB+ | Enterprise and distributed workloads |

These are target hardware classes, not guarantees that every workload will run within those limits.

### Five adaptive operating modes

**Nano Mode**
- Minimal node agent.
- Native process management.
- Essential monitoring.
- Extremely low idle resource consumption.
- No mandatory database server.

**Lite Mode**
- Lightweight API.
- Process engine.
- Selected runtime adapters.
- SQLite metadata.
- On-demand components.

**Standard Mode**
- Container support.
- Build engine.
- Local deployments.
- Optional Redis and database services.

**Full Mode**
- Dashboard.
- Multiple runtimes.
- Advanced monitoring.
- Automation.
- Local infrastructure management.

**Enterprise Mode**
- Distributed control plane.
- Multi-node orchestration.
- High availability.
- Advanced scheduling.
- Cluster monitoring.

### Resource optimization requirements

Implement:

1. Resource Optimization Engine.
2. Memory Manager.
3. Adaptive Scheduler.
4. Lazy Runtime Loader.
5. Binary Optimization Engine.
6. Lightweight Monitoring Engine.
7. Intelligent Cache Manager.
8. Background Task Manager.
9. Resource Pressure Manager.
10. Power Management.

### Performance engineering rules

- Tokio worker count must be configurable.
- Use bounded channels and queues.
- Avoid unbounded memory allocation.
- Use asynchronous I/O where appropriate.
- Optimize serialization and data structures.
- Use zero-copy techniques where beneficial.
- Implement memory pooling only when profiling justifies it.
- Avoid unnecessary background daemons.
- Keep dashboard separate from the core agent.
- Install language runtimes only when required.
- Make PostgreSQL and Redis optional for standalone deployments.
- Use SQLite for lightweight local metadata.
- Support low-bandwidth and offline environments.
- Profile memory and CPU usage continuously.

Initial benchmark targets:

- Nano agent idle RAM: under 30 MB.
- Lite agent idle RAM: under 60 MB.
- Agent startup: under 1 second.
- Unnecessary idle CPU consumption: near zero.

These are engineering targets to validate through real benchmarks.

# 6. SECURITY ARCHITECTURE

Security must be integrated from the beginning.

Implement:

- Authentication.
- RBAC.
- Secure secret storage.
- Encryption at rest where applicable.
- TLS and mutual TLS.
- Linux namespaces.
- cgroups v2.
- Seccomp.
- AppArmor / SELinux.
- Linux capabilities management.
- Rootless execution by default.
- Filesystem isolation.
- Network isolation.
- Resource limits.
- Audit logging.
- Supply-chain security.
- SBOM.
- Signed artifacts.
- Runtime verification.
- Plugin sandboxing.
- Vulnerability scanning.

Security must be tested independently for every execution and infrastructure engine.

# 7. DATABASE ARCHITECTURE

### PostgreSQL
Centralized platform database.

Store:
- Users.
- Servers.
- Applications.
- Deployments.
- Runtime configurations.
- Permissions.
- Audit records.
- Historical metrics.
- Cluster metadata.

### SQLite
Local metadata and standalone deployments.

### Redis
Optional caching, queues and temporary state.

Actual running process and container state must be retrieved from the respective execution engines.

Implement database migrations, indexing, backup, recovery and schema versioning.

# 8. XSCRIPT — CUSTOM PROGRAMMING LANGUAGE

Develop XScript as an infrastructure automation and application lifecycle language.

It must support:

- Variables.
- Types.
- Functions.
- Conditions.
- Loops.
- Async execution.
- Event handling.
- Scheduling.
- Error handling.
- Modules.
- Plugin integration.
- Sandboxed execution.
- Infrastructure operations.
- Application lifecycle management.

Example:

```javascript
project "my-application" {

    runtime: "auto"

    instances: 3

    resources {
        cpu: "2"
        memory: "2GB"
    }

    restart: true

    health_check {
        enabled: true
    }

    scaling {
        min: 2
        max: 10
        cpu: 75
    }
}

on crash {
    recover()
}

on deployment_failed {
    rollback()
}

deploy()
```

Develop a complete lexer, parser, AST, interpreter, runtime and standard library.

Maintain language versioning and backward compatibility.

# 9. CLI DESIGN

The CLI must remain extremely simple.

```bash
xrun init

xrun deploy .

xrun list

xrun status myapp

xrun restart myapp

xrun stop myapp

xrun delete myapp

xrun logs myapp

xrun scale myapp 5

xrun monitor

xrun runtime list

xrun runtime install dotnet

xrun run deploy.xs

xrun servers

xrun cluster status

xrun doctor

xrun update
```

Automatically detect project languages, build requirements, runtime requirements and deployment configuration wherever possible.

Advanced configuration must remain optional.

# 10. WEB DASHBOARD

Develop a modern React + TypeScript dashboard.

Sections:

1. Overview.
2. Applications.
3. Processes.
4. Containers.
5. Images.
6. Runtimes.
7. Toolchains.
8. Deployments.
9. Servers.
10. Clusters.
11. Networking.
12. Storage.
13. Monitoring.
14. Logs.
15. Automation.
16. XScript Editor.
17. Plugins.
18. Security.
19. Settings.

The dashboard must be independently deployable and must not be required for core execution.

# 11. COMPATIBILITY

Provide integration adapters for:

| Existing technology | Compatibility |
|---|---|
| Docker | API and image compatibility |
| Podman | API and rootless compatibility |
| Kubernetes | External cluster integration |
| PM2 | Process migration and compatibility |
| OCI | Image standards |
| .NET | Runtime and SDK integration |
| JVM | Java ecosystem |
| WASM | WebAssembly execution |

Compatibility must not compromise VORQEX's independent architecture.

# 12. DEVELOPMENT ROADMAP — 30 PHASES

All original phases must be developed systematically.

### Milestone 1: Foundation
1. Project Foundation.
2. Core Engine.
3. Database Engine.
4. Security Engine.

### Milestone 2: Universal Runtime
5. Process Engine.
6. Native Execution Engine.
7. Runtime Manager.
8. Native Toolchain Manager.
9. .NET Runtime.
10. JVM Runtime.
11. Scripting Runtimes.
12. Additional Runtimes.
13. Universal Build Engine.

### Milestone 3: Container Infrastructure
14. Container Engine.
15. Image Engine.
16. Storage Engine.

### Milestone 4: Application Management
17. Deployment Engine.
18. Networking Engine.
19. Load Balancing.
20. Application Health.

### Milestone 5: Distributed Infrastructure
21. Node Agent.
22. Orchestration Engine.
23. Scheduler Engine.
24. Auto Scaling.
25. Auto Healing.

### Milestone 6: Scripting and Automation
26. XScript Language.
27. Automation Engine.
28. Plugin System.

### Milestone 7: User Experience and Release
29. CLI and Dashboard.
30. Production Release.

Integrate the additional engines and capabilities defined in this specification into their appropriate phases. Do not remove or silently skip any requirement.

# 13. PROJECT STRUCTURE

```text
vorqex/
├── Cargo.toml
├── crates/
│   ├── core/
│   ├── runtime/
│   ├── process-engine/
│   ├── native-engine/
│   ├── runtime-manager/
│   ├── toolchain-manager/
│   ├── build-engine/
│   ├── artifact-engine/
│   ├── container-engine/
│   ├── image-engine/
│   ├── registry-engine/
│   ├── deployment-engine/
│   ├── orchestration/
│   ├── scheduler/
│   ├── auto-healing/
│   ├── auto-scaling/
│   ├── networking/
│   ├── load-balancer/
│   ├── storage/
│   ├── monitoring/
│   ├── security/
│   ├── database/
│   ├── automation/
│   ├── resource-manager/
│   ├── state-reconciliation/
│   ├── plugin-system/
│   ├── compatibility/
│   └── xscript/
│       ├── lexer/
│       ├── parser/
│       ├── ast/
│       ├── interpreter/
│       ├── runtime/
│       └── stdlib/
├── binaries/
│   ├── control-plane/
│   ├── node-agent/
│   └── cli/
├── dashboard/
├── migrations/
├── examples/
├── tests/
├── benchmarks/
├── docs/
└── scripts/
```

The actual workspace must evolve according to module dependencies. Avoid unnecessary crate fragmentation.

# 14. NON-NEGOTIABLE ENGINEERING PRINCIPLES

1. Rust-based core.
2. Universal language and runtime support.
3. Native and container execution.
4. Rootless execution by default.
5. Independent process manager.
6. Independent container management engine.
7. Independent orchestration engine.
8. Custom XScript language.
9. Multi-server support.
10. Automatic recovery and scaling.
11. Built-in monitoring.
12. GUI and CLI.
13. Docker, Podman, Kubernetes and PM2 compatibility.
14. PostgreSQL, SQLite and optional Redis.
15. Security from day one.
16. Low-end hardware first-class support.
17. Lightweight installation by default.
18. Modular architecture.
19. On-demand runtime installation.
20. Adaptive CPU and memory management.
21. Minimal idle resource consumption.
22. Offline-first local operation.
23. Graceful resource-pressure handling.
24. Reproducible builds and deployments.
25. High availability for enterprise control planes.
26. Backward-compatible APIs and configuration.
27. Complete testing and documentation.
28. No unnecessary mandatory dependencies.

# 15. DEVELOPMENT RULES FOR AI CODING AGENTS

Act as a principal systems architect and senior Rust infrastructure engineer.

Follow these rules throughout development:

1. Read the complete architecture before writing code.
2. Do not start all 30 phases simultaneously.
3. Develop one phase at a time.
4. Define module interfaces before implementation.
5. Check the existing codebase before creating files.
6. Never overwrite working code without understanding its dependencies.
7. Use production-quality Rust.
8. Avoid unnecessary dependencies.
9. Never use placeholder implementations while claiming a feature is complete.
10. Never claim tests passed without executing them.
11. Add unit tests for every engine.
12. Add integration tests for engine communication.
13. Add security tests for isolation boundaries.
14. Add performance and memory benchmarks.
15. Test on resource-constrained hardware or equivalent constrained environments.
16. Document architecture decisions.
17. Maintain backward compatibility.
18. Keep all phases independently buildable.
19. Update project documentation after each completed phase.
20. Do not begin the next phase until the current phase's acceptance criteria are satisfied.

### Mandatory phase completion report

After every phase, provide:

- What was implemented.
- Files and modules created or modified.
- Architecture decisions.
- Dependencies introduced.
- Tests executed.
- Actual test results.
- Performance and memory measurements.
- Security considerations.
- Known limitations.
- Acceptance criteria status.

Never mark a phase complete if mandatory tests are failing.

# 16. FINAL PRODUCT EXPERIENCE

The ultimate developer experience must be:

```bash
xrun deploy .
```

VORQEX automatically:

1. Detects programming language.
2. Identifies the required compiler and runtime.
3. Resolves dependencies.
4. Builds the application.
5. Selects the appropriate execution environment.
6. Applies security and resource isolation.
7. Deploys the application.
8. Manages CPU, memory and storage.
9. Monitors application health.
10. Recovers from failures.
11. Scales when resources permit.
12. Reports status through CLI and dashboard.

The same platform must operate on a low-end machine in Nano or Lite mode and scale into an enterprise-grade distributed infrastructure platform.

# 17. CROSS-PLATFORM UNIVERSAL OS ARCHITECTURE

VORQEX must be designed as an OS-independent infrastructure platform.

Linux must not be the only supported operating system.

### Primary OS targets
- Linux distributions: Ubuntu, Debian, Fedora, RHEL, Rocky Linux, AlmaLinux, Arch Linux, openSUSE and Alpine.
- Microsoft Windows 10 and 11.
- Windows Server.
- macOS on Intel and Apple Silicon.

### Extended OS targets
- FreeBSD.
- OpenBSD.
- NetBSD.
- Android, where platform permissions and execution restrictions allow.

### Mandatory Cross-Platform Architecture

Develop an independent OS Abstraction Layer using Rust.

Create specialized platform adapters for:
- Linux.
- Windows.
- macOS.
- BSD.
- Android.

The abstraction layer must provide common interfaces for:
- Process creation and supervision.
- Process termination and signals.
- Filesystem operations.
- Networking.
- Hardware detection.
- CPU and memory monitoring.
- Resource management.
- Service management.
- Security and permissions.
- Application lifecycle management.

### Platform-Specific Infrastructure

Use appropriate native mechanisms:

**Linux:**
- namespaces.
- cgroups v2.
- seccomp.
- systemd integration.
- AppArmor / SELinux.

**Windows:**
- Windows Job Objects.
- Windows Services.
- Windows process APIs.
- Windows containers and Hyper-V isolation where supported.
- Windows security mechanisms.

**macOS:**
- launchd.
- Native process APIs.
- App Sandbox where applicable.
- VM-backed container execution where required.

**BSD:**
- Native process APIs.
- FreeBSD Jails where applicable.
- Native filesystem and networking mechanisms.

**Android:**
- Android-compatible process execution.
- Platform permission restrictions.
- Application sandbox compatibility.

### Important Requirements

1. Do not assume Linux APIs exist on other operating systems.
2. Never expose platform-specific implementation details through the universal API unless explicitly required.
3. Provide graceful feature detection.
4. Maintain a capability matrix for every OS.
5. Unsupported features must return clear capability errors.
6. Use native OS mechanisms instead of unnecessarily emulating them.
7. Keep the core lightweight and portable.
8. Build and test on real supported operating systems.
9. Support cross-compilation where practical.
10. Maintain separate CI pipelines for each supported OS and architecture.

### CPU Architecture Support

Target:
- x86_64.
- ARM64 / AArch64.
- ARM architectures where practical.

### Universal Developer Experience

The following command must work consistently across supported operating systems:

`xrun deploy .`

The internal implementation may differ by OS, but the developer-facing experience should remain consistent.

VORQEX must be OS-agnostic, modular, lightweight and capability-driven.

# FINAL MISSION

VORQEX is not intended to be another Docker clone, PM2 replacement or Kubernetes wrapper.

It is an independent, modular, universal runtime and infrastructure ecosystem.

**VORQEX = Universal Runtime + Process Manager + Container Engine + Build System + Distributed Orchestration + Automation + XScript.**

**Build Anything. Run Everything. Manage Everything.**
