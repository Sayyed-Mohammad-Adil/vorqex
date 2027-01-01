# ADR-0017: Cross-Platform Storage Engine (Named Volumes, Quotas & Verified Snapshots)

- **Status:** Accepted
- **Date:** 2027-01-01
- **Phase:** Phase 16 — Storage Engine (Milestone 3 Completion)

## Context

VORQEX requires persistent volume management and point-in-time snapshot/restore capabilities for containers and native applications across Linux, Windows, macOS, BSD, and Android without requiring root privileges or OS-specific filesystems (LVM/ZFS/Btrfs).

## Decisions

1. **Rootless Portable Volume Store (`vorqex-storage`)**:
   - Manages named volumes under `<root>/volumes/<name>/data/` with JSON metadata, optional byte-quota checks (`quota_mb`), live disk usage calculation (`volume_usage_bytes`), and strict ASCII volume name validation.
2. **SHA-256 Verified Point-in-Time Snapshots**:
   - `create_snapshot(volume, snap_id)` copies volume data to `<root>/snapshots/<volume>/<snap_id>/` and records a SHA-256 manifest of every file.
   - `restore_snapshot(volume, snap_id)` verifies every snapshot file's SHA-256 digest before atomically replacing the target volume's contents, rejecting tampered snapshots.

## Consequences

- Zero new external crate dependencies added; `unsafe_code = "forbid"`.
- Completes **Milestone 3: Container Infrastructure (Phases 14–16)**.
