# VORQEX

**One Platform. Every Runtime. Every Server.**  
*Powerful Infrastructure. Minimal Resources.*

VORQEX is an independent, modular, ultra-lightweight universal runtime and infrastructure platform written in Rust. It combines process management, universal language runtimes, container management, build automation, distributed orchestration, and the custom XScript automation language under one unified CLI (`xrun`) and node agent (`vorqex-agent`).

---

## Documentation

- **Master Architecture Specification:** [docs/MASTER_SPEC.md](docs/MASTER_SPEC.md)
- **30-Phase Development Roadmap:** [docs/ROADMAP.md](docs/ROADMAP.md)
- **AI Agent Development Rules:** [AGENTS.md](AGENTS.md)
- **Architecture Decision Records:** [docs/adr/0001-project-foundation.md](docs/adr/0001-project-foundation.md)

---

## Current Status: Phase 1 Complete (Milestone 1: Foundation)

| Workspace Member | Path | Purpose |
|---|---|---|
| `vorqex-core` | `crates/core` | Unified errors, adaptive operating modes (`Nano`–`Enterprise`), zero-dep host & security diagnostics, validated TOML config, structured tracing |
| `xrun` | `binaries/cli` | Unified CLI (`xrun doctor`, `xrun init`, `xrun info`, `xrun --version`) |
| `vorqex-agent` | `binaries/node-agent` | Minimal Tokio node agent with mode-based worker sizing and graceful shutdown |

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
