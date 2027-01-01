# ADR-0016: OCI-Compatible Content-Addressed Image Engine

- **Status:** Accepted
- **Date:** 2027-01-01
- **Phase:** Phase 15 — Image Engine (Milestone 3: Container Infrastructure)

## Context

VORQEX requires an independent, OCI-compatible image engine capable of parsing image references, storing deduplicated content-addressed blobs (`blobs/sha256/<digest>`), generating OCI Image Layout manifests, verifying cryptographic integrity and Ed25519 signatures, unpacking layers safely into container `rootfs` directories, and garbage-collecting unreferenced blobs without requiring Docker or Podman daemons.

## Decisions

1. **Standard OCI Image Layout (`vorqex-image-engine`)**:
   - Uses standard OCI media types (`application/vnd.oci.image.manifest.v1+json`, `application/vnd.oci.image.config.v1+json`, `application/vnd.oci.image.index.v1+json`) and stores all blobs under `blobs/sha256/<hex>` with automatic cross-image deduplication.

2. **Pre-Unpack Integrity & Signature Verification**:
   - `verify_image()` recomputes SHA-256 on every config and layer blob on disk before allowing `unpack_to_rootfs()`.
   - Optional Ed25519 attestations (`vorqex_security::ArtifactSigner`) sign the OCI manifest digest.
   - `unpack_to_rootfs()` rejects any relative `..` or absolute path entries to prevent Zip-Slip / Tar-Slip style path traversal.

3. **Reference-Counted Blob Pruning**:
   - `prune_unreferenced_blobs()` computes the reachable digest set across all indexed manifests and safely reclaims orphaned blobs on low-storage nodes.

## Consequences

- Zero new external crate dependencies added.
- Plugs directly into Phase 14 (`ContainerEngine`) `rootfs` directories and Phase 16 (`Storage Engine`).
