# ADR-0014: Universal Build Engine, Content-Addressed Build Cache & Reproducible Artifacts

- **Status:** Accepted
- **Date:** 2027-01-01
- **Phase:** Phase 13 — Universal Build Engine (Milestone 2 Completion)

## Context

Completing Milestone 2 (Universal Runtime) requires a Universal Build Engine capable of detecting project build systems across Rust, Go, .NET, JVM (Maven/Gradle), Node.js, Python, CMake, and Make, running builds with deterministic fingerprinting, caching outputs safely, generating SBOMs, and signing artifacts with Ed25519.

## Decisions

1. **Deterministic Content Fingerprinting (`vorqex-build-engine`)**:
   - `compute_project_fingerprint` walks the project directory (skipping build output dirs like `target/`, `node_modules/`, `.git/`, `bin/`, `obj/`) in sorted lexical order and hashes relative paths + file contents with SHA-256.

2. **Tamper-Resistant Content-Addressed Build Cache**:
   - `BuildCache` stores a bounded JSON index mapping `fingerprint -> BuildCacheEntry` (default cap 256 entries).
   - Before returning any cache hit, `BuildCache` re-verifies every cached artifact's SHA-256 digest on disk; any tampering or missing file automatically invalidates the entry.

3. **Integrated Supply-Chain Security (SBOM + Ed25519)**:
   - Every build generates a `vorqex_security::SbomManifest` listing all produced artifacts with SHA-256 digests and optionally signs each artifact using `vorqex_security::ArtifactSigner`.

## Consequences

- Zero new external crate dependencies added.
- Completes Milestone 2 (Universal Runtime: Phases 5–13) with a clean, reproducible build-to-run pipeline.
