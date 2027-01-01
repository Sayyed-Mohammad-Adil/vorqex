# ADR-0015: Independent OCI-Compatible Cross-Platform Container Engine

- **Status:** Accepted
- **Date:** 2027-01-01
- **Phase:** Phase 14 — Container Engine (Milestone 3: Container Infrastructure)

## Context

VORQEX must provide an independent, rootless-by-default container engine supporting OCI runtime specifications, Linux namespaces/cgroups v2/seccomp where supported, and graceful capability-driven execution across Windows, macOS, BSD, and Android without requiring Docker or Podman daemons.

## Decisions

1. **Native OCI Runtime Spec v1.2 Bundle Generation (`vorqex-container-engine`)**:
   - Generates standards-compliant OCI `config.json` bundles (`ociVersion = "1.2.0"`) with `noNewPrivileges: true`, dropped Linux capabilities, rootless UID/GID mappings, read-only rootfs defaults, and cgroups v2 memory/CPU limits.

2. **Capability-Driven Backend Selection**:
   - Selects native isolation mechanisms according to `vorqex_core::OsCapabilityMatrix` and delegates process supervision, crash recovery, and bounded log capture to `vorqex_process_engine::ProcessEngine`.
   - Rejects unsupported OS isolation requests (e.g., Linux seccomp on Windows) with explicit security/capability errors.

3. **Zero New External Crates & `unsafe_code = "forbid"`**:
   - Keeps the container engine lightweight, portable, and memory-safe across all supported OS targets.

## Consequences

- Clean OCI bundle foundation ready for Phase 15 (Image Engine) and Phase 16 (Storage Engine) to unpack image layers and mount persistent volumes directly into `<bundle>/rootfs`.
