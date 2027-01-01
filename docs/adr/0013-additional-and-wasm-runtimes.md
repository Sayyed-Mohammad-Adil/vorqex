# ADR-0013: Additional Runtimes (Swift, Dart, Elixir, Erlang) & WebAssembly/WASI Adapter

- **Status:** Accepted
- **Date:** 2027-01-01
- **Phase:** Phase 12 — Additional Runtimes (Milestone 2: Universal Runtime)

## Context

Completing universal language runtime coverage (Section 3 of `docs/MASTER_SPEC.md`) requires adapters for Swift, Dart, Elixir, Erlang, and WebAssembly/WASI while preserving minimal binary size and zero unnecessary dependencies.

## Decisions

1. **Additional Ecosystems (`vorqex_runtime::additional`)**:
   - Data-driven `AdditionalRuntimeAdapter` covering Swift (`Package.swift` / `swift`), Dart (`pubspec.yaml` / `dart`), Elixir (`mix.exs` / `elixir` & `mix`), and Erlang (`rebar.config` / `escript` & `erl`).

2. **WebAssembly / WASI Adapter (`vorqex_runtime::wasm`)**:
   - Pre-validates `.wasm` module headers (`\0asm` magic + version 1) before launching.
   - Lazily discovers host WASI runtimes in priority order (`wasmtime`, `wasmer`, `wazero`, `wasm3`) and builds sandboxed WASI launch plans with explicit directory preopens rather than embedding a multi-megabyte JIT engine into the 1.5 MB `xrun` / 2.6 MB `vorqex-agent` binaries.

## Consequences

- Zero new external crate dependencies added.
- All 25 universal language & execution format adapters are now registered lazily in `RuntimeRegistry` and visible in `xrun runtime list`.
