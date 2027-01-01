# ADR-0008: Universal Runtime Manager & Lazy Runtime Loader

- **Status:** Accepted
- **Date:** 2027-01-01
- **Phase:** Phase 7 — Runtime Manager (Milestone 2: Universal Runtime)

## Context

VORQEX must support dozens of language ecosystems (Native, .NET, JVM, Scripting, Additional runtimes, WASM) through one unified execution API while obeying the Ultra-Lightweight Architecture rule: *install and load language runtimes only when required* (Lazy Runtime Loader).

## Decisions

1. **Common `RuntimeAdapter` Trait (`vorqex-runtime-manager`)**:
   - Every runtime ecosystem implements `RuntimeAdapter` (`descriptor`, `detect_project`, `probe_availability`, `prepare_launch`).
   - Phases 8–12 (Native Toolchain, .NET, JVM, Scripting, Additional Runtimes) plug directly into `RuntimeRegistry` without altering `RuntimeManager` or `ProcessEngine`.

2. **Lazy On-Demand Probing & Caching**:
   - `RuntimeRegistry` stores adapter metadata without probing the host filesystem or spawning `--version` checks at startup, keeping Nano/Lite startup under 10 ms and idle RAM under 5 MB.
   - Availability probes run on demand and are cached until explicitly refreshed.

3. **Cross-Platform `PATH` Discovery (`find_in_path`)**:
   - Uses `std::env::split_paths` and `.exe` suffix handling on Windows with zero external crates and `unsafe_code = "forbid"`.

4. **CLI Integration (`xrun runtime list` / `xrun runtime check`)**:
   - Exposes registered runtimes and lazy availability directly through `xrun`.

## Consequences

- Zero new external crate dependencies added.
- Establishes the Universal Execution API (`RuntimeManager::execute_app`) that turns `"auto"` project detection into supervised process execution.
