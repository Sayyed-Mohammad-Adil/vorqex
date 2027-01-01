# ADR-0022: Full `xrun` CLI, Control Plane API, Compatibility Adapters & Web Dashboard

- **Status:** Accepted
- **Date:** 2027-01-01
- **Milestone:** 7 (Phases 29–30 — User Experience & Production Release)

## Context
Master Spec Sections 9, 10, 11, and 16 define:
1. A simple, unified `xrun` CLI (`init`, `deploy`, `list`, `status`, `restart`, `stop`, `delete`, `logs`, `scale`, `monitor`, `runtime`, `run`, `servers`, `cluster`, `doctor`, `update`) with automatic project detection.
2. Compatibility adapters for PM2, Docker/Podman (`Dockerfile`), and Kubernetes without compromising VORQEX's independent architecture.
3. A lightweight REST Control Plane API (`vorqex-control-plane`) and an independently deployable React + TypeScript + Tailwind CSS Web Dashboard (`dashboard/`).

## Decision
- Implemented `vorqex-compatibility` (`crates/compatibility`) with zero new external dependencies for PM2 `ecosystem.config.json` migration, `Dockerfile` rootless plan parsing, and Kubernetes JSON manifest import.
- Implemented `vorqex-control-plane` (`binaries/control-plane`) directly over `tokio::net::TcpListener` serving HTTP/1.1 JSON endpoints (`/health`, `/api/v1/system`, `/api/v1/runtimes`, `/api/v1/apps`, `/api/v1/cluster/status`) with CORS support, keeping binary size and idle RAM minimal.
- Expanded `xrun` (`binaries/cli`) to cover the full lifecycle command set backed by local SQLite `MetadataStore` (`.vorqex/vorqex.db`) and `vorqex-build-engine`.
- Created an independently deployable React + TypeScript + Tailwind CSS SPA in `dashboard/` covering all 19 core platform sections plus AI & Security management views.
