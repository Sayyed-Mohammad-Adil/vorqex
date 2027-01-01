# ADR-0003: Core Engine Architecture (Events, State, Lifecycle, Tasks, Policy)

- **Status:** Accepted
- **Date:** 2027-01-01
- **Phase:** Phase 2 — Core Engine

## Context

Domain 1 (Core Platform) requires a unified Core Engine providing an event system, state management, lifecycle management, bounded task execution, and policy enforcement while staying within Nano (<30 MB RSS) and Lite (<60 MB RSS) resource targets.

## Decisions

1. **Bounded Event Bus**: Implemented on `tokio::sync::broadcast` sized from `VorqexConfig.channel_capacity` (validated `1..=65_536`). Slow subscribers receive lagged notifications instead of causing unbounded memory growth.
2. **Bounded Versioned State Store**: Thread-safe `RwLock<BTreeMap<String, StateEntry>>` with monotonic revisions and a configurable maximum entry cap (`max_entries`) to prevent memory exhaustion attacks or leaks.
3. **Ordered Lifecycle Manager**: Components implement `LifecycleComponent` (`name`, `start`, `health_check`, `stop`). Startup runs in registration order; shutdown runs in reverse order with event notifications on every state transition.
4. **Bounded Task Manager**: Uses a `tokio::sync::Semaphore` sized by `OperatingMode` to cap concurrent background tasks, tracks task states, and publishes lifecycle events.
5. **Policy Engine**: Evaluates structured `PolicyContext` against ordered `PolicyRule`s (including rootless-by-default enforcement and OS capability gating) before privileged or platform-dependent actions execute.

## Consequences

- `vorqex-agent` runs the real `CoreEngine` from Phase 2 onward, establishing a clean backbone for Phase 3 (Database Engine), Phase 4 (Security Engine), and Phase 5 (Process Engine).
