# ADR-0009: Native Toolchain Manager & Native Language Runtime Adapters

- **Status:** Accepted
- **Date:** 2027-01-01
- **Phase:** Phase 8 — Native Toolchain Manager (Milestone 2: Universal Runtime)

## Context

VORQEX must integrate existing native toolchains (C/GCC/Clang, C++/G++/Clang++, Assembly/NASM/GAS, Rust/rustc/Cargo, Go, Objective-C/Clang) through reliable adapters without recreating compilers or bloating the core binaries.

## Decisions

1. **Lazy Toolchain Discovery & Bounded Compilation (`vorqex-toolchain-manager`)**:
   - `NativeToolchainManager` discovers compilers on demand via `vorqex_runtime_manager::find_in_path` and `probe_version` (supporting `go version` as well as `--version`).
   - `compile()` executes real host compilers with timeout protection, returns the compiled artifact path + SHA-256 digest (`vorqex_security::sha256_hex`), and preserves full stderr diagnostics on failure.

2. **Pluggable `RuntimeAdapter` Implementations**:
   - Provides `RustRuntimeAdapter`, `GoRuntimeAdapter`, `CCppRuntimeAdapter`, `AssemblyRuntimeAdapter`, and `ObjectiveCRuntimeAdapter` implementing `vorqex_runtime_manager::RuntimeAdapter`.
   - `register_native_adapters(&RuntimeRegistry)` wires all native ecosystems into `RuntimeManager` and `xrun runtime list` lazily.

## Consequences

- Zero new external crate dependencies added.
- End-to-end compile-verify-execute pipeline verified: `NativeToolchainManager` -> `NativeExecutionEngine` -> `ProcessEngine`.
