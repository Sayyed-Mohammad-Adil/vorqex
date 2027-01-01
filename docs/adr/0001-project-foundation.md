# ADR-0001: Project Foundation & Minimal Workspace Strategy

- **Status:** Accepted
- **Date:** 2027-01-01
- **Phase:** Phase 1 — Project Foundation

## Context

VORQEX is a 30-phase universal runtime and infrastructure platform targeting everything from 1 GB RAM Nano edge nodes to 32 GB+ Enterprise clusters. Creating all 28+ crates upfront as empty stubs would introduce unnecessary crate fragmentation, slow Cargo builds, and invite placeholder implementations.

## Decisions

1. **Incremental Cargo Workspace**: Start with a clean Cargo workspace (`edition = "2024"`, Rust 1.98+) containing only the crates and binaries required for Phase 1:
   - `crates/core` (`vorqex-core`): shared error hierarchy, adaptive `OperatingMode` (`Nano`, `Lite`, `Standard`, `Full`, `Enterprise`), zero-dependency Linux/portable host hardware probing, TOML configuration (`VorqexConfig`, `ProjectConfig`), and structured `tracing` initialization.
   - `binaries/cli` (`xrun`): user-facing CLI built with `clap`, delivering `xrun doctor`, `xrun init`, and `xrun info`.
   - `binaries/node-agent` (`vorqex-agent`): minimal asynchronous agent built on `tokio` with configurable worker threads (defaulting to 1 worker in Nano mode), bounded shutdown signaling, and near-zero idle CPU/RAM overhead.

2. **Lightweight Release Profile**: Configure `[profile.release]` with `lto = "thin"`, `codegen-units = 1`, and `strip = "symbols"` so release binaries stay compact and fast to start (<1 s startup, <30 MB idle RSS in Nano mode).

3. **Zero-Overhead Hardware & Security Probing**: Read `/proc/meminfo`, `/proc/self/status`, `/sys/fs/cgroup/cgroup.controllers`, and `/proc/sys/kernel/unprivileged_userns_clone` directly via standard filesystem I/O rather than pulling in heavyweight system-info crates.

4. **Strict Security & Safety Lints**: Enable workspace-level `unsafe_code = "forbid"` in `vorqex-core` (and selectively allow only where low-level Linux syscalls require it in future isolation crates), plus strict Clippy lints.

## Consequences

- Every phase remains independently buildable and testable.
- Baseline memory and startup measurements can be benchmarked from Phase 1 onward and regression-tested as new engines are added.
- Future phases add new workspace crates only when their interfaces and dependencies are ready.
