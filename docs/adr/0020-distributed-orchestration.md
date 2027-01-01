# ADR-0020: Distributed Orchestration, Intelligent Scheduler, Auto-Scaling & Auto-Healing (Milestone 5)

- **Status:** Accepted
- **Date:** 2027-01-01
- **Phase:** Phases 21–25 — Distributed Infrastructure

## Context

VORQEX must scale seamlessly from single-node Lite deployments to multi-node Enterprise clusters supporting node registration/heartbeats, leader election, intelligent scheduling, desired-state reconciliation, auto-scaling, and auto-healing.

## Decisions

1. **Cohesive `vorqex-orchestration` Crate (`crates/orchestration`)**:
   - `node`: `NodeRegistry`, `NodeHeartbeat`, resource accounting, and heartbeat timeout detection.
   - `scheduler`: `IntelligentScheduler` supporting OS/label affinity, capacity filtering, and `LeastLoaded` / `BinPack` placement scoring.
   - `reconciler`: `StateReconciler` diffing desired vs. actual placements and `LeaderElector` providing lease-based leader election with monotonic fencing tokens.
   - `autoscaler`: `AutoScaler` evaluating CPU/memory utilization against `min`/`max` replica bounds and cooldown windows.
   - `healer`: `AutoHealer` detecting dead nodes and unhealthy workloads with flap-protected recovery actions.

## Consequences

- Zero new external crate dependencies added; `unsafe_code = "forbid"`.
- Completes **Milestone 5: Distributed Infrastructure (Phases 21–25)**.
