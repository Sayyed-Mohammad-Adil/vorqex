# ADR-0006: Independent Cross-Platform Process Engine & Supervision

- **Status:** Accepted
- **Date:** 2027-01-01
- **Phase:** Phase 5 — Process Engine (Milestone 2: Universal Runtime)

## Context

VORQEX must provide an independent, cross-platform process manager and supervisor (PM2-grade lifecycle, crash recovery, log capture, and resource telemetry) without adding heavy dependencies or leaking memory under noisy workloads on 1 GB Nano nodes.

## Decisions

1. **Zero New External Crates**:
   - Enable `tokio`'s built-in `process` and `io-util` features rather than adding third-party process wrapper crates.
   - Maintain `unsafe_code = "forbid"` across the entire workspace.

2. **Bounded Ring-Buffer Log Capture**:
   - Each managed process streams `stdout` and `stderr` asynchronously into a bounded `LogRingBuffer` (`max_log_lines`, default 1,000 lines), preventing OOM on low-RAM nodes.

3. **Environment Isolation by Default**:
   - `ProcessSpec.inherit_env` defaults to `false` (`Command::env_clear()`) so child processes only receive explicitly declared environment variables unless inheritance is intentionally enabled.
   - Every process launch validates `IsolationProfile` against the host's `OsCapabilityMatrix` before spawning.

4. **Exponential Backoff Supervision & Clean Shutdown**:
   - Supports `RestartPolicy::Never`, `OnFailure`, and `Always` with configurable `max_restarts`, `backoff_ms`, and `max_backoff_ms`.
   - `ProcessEngine` implements `vorqex_core::LifecycleComponent`, guaranteeing all supervised child processes are stopped cleanly on `CoreEngine::shutdown()`.

## Consequences

- Real process spawning, supervision, crash recovery, and log tailing work identically on Linux, Windows, macOS, BSD, and Android.
- Provides the execution foundation for Phase 6 (Native Execution Engine) and Phases 7–12 (Universal Language Runtimes).
