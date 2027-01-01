# ADR-0019: Networking Engine, Load Balancer & Application Health Probes (Milestone 4)

- **Status:** Accepted
- **Date:** 2027-01-01
- **Phase:** Phases 18, 19 & 20 — Networking, Load Balancing & Application Health

## Context

Completing Milestone 4 (Application Management) requires:
- **Phase 18 (Networking Engine)**: Virtual service networks, internal DNS service discovery, port allocation, and default-deny network policies.
- **Phase 19 (Load Balancing)**: Multi-backend load balancing pools supporting Round-Robin, Weighted Round-Robin, Least-Connections, and health-aware failover.
- **Phase 20 (Application Health)**: Real asynchronous TCP socket probes, HTTP/1.1 health probes, and command probes with configurable timeouts and healthy/unhealthy thresholds.

## Decisions

1. **Cohesive `vorqex-networking` Crate (`crates/networking`)**:
   - Avoids unnecessary crate fragmentation by organizing `network` (Phase 18), `load_balancer` (Phase 19), and `health` (Phase 20) as clean modules inside `vorqex-networking` with zero new external crates (pure `tokio::net::TcpStream` + `tokio::io`).
2. **Default-Deny Network Policy**:
   - `NetworkPolicyEngine` defaults to denying cross-service traffic unless an explicit allow rule matches `(source_service, target_service, port)`.
3. **Health-Aware Load Balancing**:
   - `LoadBalancer` tracks active connections and health state per backend and skips unhealthy endpoints automatically, returning an explicit error only when zero healthy backends remain.

## Consequences

- Zero new external crate dependencies added; `unsafe_code = "forbid"`.
- Completes **Milestone 4: Application Management (Phases 17–20)**.
