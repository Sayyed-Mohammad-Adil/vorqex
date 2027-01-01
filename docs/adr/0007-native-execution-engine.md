# ADR-0007: Native Execution Engine & Pre-Execution Binary Verification

- **Status:** Accepted
- **Date:** 2027-01-01
- **Phase:** Phase 6 — Native Execution Engine (Milestone 2: Universal Runtime)

## Context

VORQEX must execute native binaries across Linux, Windows, macOS, BSD, and Android while enforcing runtime verification (format/architecture compatibility, SHA-256 pinning, and Ed25519 signature verification) and delegating supervision to `ProcessEngine`.

## Decisions

1. **Zero-Dependency Cross-OS Binary Inspection (`BinaryInspector`)**:
   - Inspects ELF (32/64-bit, `x86_64`/`aarch64`/`arm`/`x86`, executable vs shared object), PE/COFF (Windows `.exe`/`.dll`), Mach-O / Universal Fat (macOS), WebAssembly (`\0asm`), and shebang scripts (`#!`) directly from binary headers with `unsafe_code = "forbid"`.
   - Identifies WebAssembly modules explicitly so callers route them to the WASM runtime rather than attempting native OS execution.

2. **Supply-Chain Runtime Verification Before Spawn**:
   - `NativeExecutionEngine::verify_binary` checks host OS/architecture compatibility, executable permission bits on Unix, optional SHA-256 digest pinning, and optional Ed25519 `SignedArtifact` attestations via `vorqex-security` *before* spawning any process.

3. **Composition Over Duplication**:
   - Supervised long-running native binaries delegate directly to `vorqex_process_engine::ProcessEngine` for crash recovery, bounded logs, and `CoreEngine` graceful shutdown, while `run_once` provides bounded-timeout one-shot execution.

## Consequences

- Zero new external crate dependencies added to the workspace.
- Prevents accidental or malicious execution of tampered, wrong-architecture, or non-executable binaries before OS `exec`.
