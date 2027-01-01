# ADR-0018: Application Deployment Engine (Secret Injection, Revisions & Rollback)

- **Status:** Accepted
- **Date:** 2027-01-01
- **Phase:** Phase 17 — Deployment Engine (Milestone 4: Application Management)

## Context

VORQEX needs a unified deployment engine that orchestrates multi-replica application rollouts, injects encrypted secrets from `vorqex_security::SecretVault` without persisting plaintext credentials, records revision history in `vorqex_database::MetadataStore`, and supports deterministic one-step rollback.

## Decisions

1. **Multi-Replica Rollout & Revision History (`vorqex-deployment-engine`)**:
   - Launches `1..=N` supervised instances via `ProcessEngine` with per-instance IDs (`<app>-r<rev>-<i>`) and swaps out previous revision instances after the new revision starts cleanly.
   - Tracks ordered revisions per application so `rollback(app_name)` deterministically redeploys the last known-good revision.
2. **Just-In-Time Secret Injection**:
   - `DeploymentSpec.secret_env` maps environment variable names to `SecretVault` keys; secrets are decrypted only in memory when building `ProcessSpec` and never written to disk or `DeploymentRecord`.

## Consequences

- Zero new external crate dependencies added.
- Clean backbone for `xrun deploy .`, `xrun scale`, and Phase 19/20 Load Balancing & Health Checks.
