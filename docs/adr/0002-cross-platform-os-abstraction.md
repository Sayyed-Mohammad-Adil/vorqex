# ADR-0002: Cross-Platform Universal OS Abstraction Layer

- **Status:** Accepted
- **Date:** 2027-01-01
- **Phase:** Phase 2 — Core Engine & OS Abstraction Layer

## Context

VORQEX must operate natively across Linux, Windows, macOS, BSD (FreeBSD, OpenBSD, NetBSD), and Android on `x86_64`, `aarch64`, and `arm` without assuming Linux-only APIs (`/proc`, namespaces, cgroups v2).

## Decisions

1. **Capability-Driven `OsAdapter` Trait (`vorqex_core::os`)**:
   - All OS-specific probing and capabilities sit behind the `OsAdapter` trait and `OsCapabilityMatrix`.
   - Every capability (`Namespaces`, `CgroupsV2`, `Seccomp`, `Systemd`, `AppArmorOrSelinux`, `WindowsJobObjects`, `WindowsServices`, `HyperVIsolation`, `Launchd`, `MacOsAppSandbox`, `FreeBsdJails`, `RootlessExecution`, `NativeProcessSignals`, `HardwareMemoryProbe`) reports `Supported`, `Unavailable(reason)`, or `UnsupportedOnOs`.
   - Requesting an unsupported capability returns `VorqexError::UnsupportedCapability { os, capability, reason }` rather than failing with opaque OS errors or panicking.

2. **Five Specialized Platform Adapters**:
   - `LinuxAdapter`, `WindowsAdapter`, `MacOsAdapter`, `BsdAdapter`, and `AndroidAdapter` are compiled cleanly on all targets so their capability matrices and contracts can be unit-tested everywhere, while `current_os_adapter()` selects the host's native adapter at runtime.

3. **Multi-OS CI Matrix**:
   - Provide `.github/workflows/ci.yml` running builds and tests across Linux (`ubuntu-latest`), Windows (`windows-latest`), and macOS (`macos-latest`).

## Consequences

- Upper engines (Process Engine, Container Engine, Deployment Engine, Node Agent) depend only on `OsAdapter` and `OsCapabilityMatrix`.
- Adding native Windows Job Object or macOS `launchd` implementations in later phases plugs directly into the existing adapter contracts without changing higher-level APIs.
