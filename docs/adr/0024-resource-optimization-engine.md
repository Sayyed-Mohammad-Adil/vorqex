# ADR-0024: Ultra-Lightweight Resource Optimization Engine & Binary Size Tuning

- **Status:** Accepted
- **Date:** 2027-01-01
- **Specification:** Master Spec Section 5 (Ultra-Lightweight Architecture)

## Context
Master Spec Section 5 requires dedicated engines for memory budgeting, resource pressure shedding, intelligent caching, power management, lightweight zero-daemon monitoring, and binary optimization so VORQEX runs smoothly on 1–2 GB RAM hardware while scaling to enterprise clusters.

## Decision
1. Implemented `vorqex-resource-manager` (`crates/resource-manager`) with zero new external dependencies:
   - `MemoryManager`: mode-aware soft/hard KiB watermarks (`Nano` 20/30 MiB, `Lite` 45/60 MiB, etc.).
   - `ResourcePressureManager`: live memory utilization + Linux PSI (`/proc/pressure/memory`, `/proc/pressure/cpu`) with graceful cross-OS fallback and deterministic load-shedding actions (`TrimCaches`, `UnloadIdleModels`, `ThrottleBackgroundTasks`, `PauseNonCriticalWorkers`).
   - `IntelligentCacheManager`: byte-bounded LRU + TTL cache that automatically shrinks under `Elevated`, `High`, and `Critical` pressure.
   - `PowerManager`: detects AC vs battery (`/sys/class/power_supply`) and switches to `PowerSaver` intervals/worker ceilings on battery.
   - `LightweightMonitor`: bounded ring-buffer telemetry (RSS, open FDs, 1m loadavg) with zero background daemon.
2. Tuned workspace `[profile.release]` to `opt-level = "z"` + `lto = "fat"` + `codegen-units = 1` + `strip = "symbols"` + `panic = "abort"`, verified with real before/after binary size, startup latency, and RSS measurements.
3. Exposed live optimization analysis via `xrun optimize` and `GET /api/v1/optimize`.
