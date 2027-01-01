//! OCI Image Layout v1.0.0 manifest, config, descriptor, and portable layer bundle schemas.

use std::collections::BTreeMap;

use serde::{Deserialize, Serialize};
use vorqex_security::{SbomManifest, SignedArtifact};

/// Standard OCI media type for an image manifest.
pub const MEDIA_TYPE_OCI_MANIFEST: &str = "application/vnd.oci.image.manifest.v1+json";
/// Standard OCI media type for an image config.
pub const MEDIA_TYPE_OCI_CONFIG: &str = "application/vnd.oci.image.config.v1+json";
/// VORQEX portable file-tree layer media type (cross-platform, zero external tar/gzip deps).
pub const MEDIA_TYPE_VORQEX_LAYER: &str = "application/vnd.vorqex.image.layer.v1+json";

/// OCI content descriptor pointing to a blob in `blobs/sha256/<hex>`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct OciDescriptor {
    /// Media type of the target blob.
    pub media_type: String,
    /// Content digest (`sha256:<64 hex chars>`).
    pub digest: String,
    /// Blob size in bytes.
    pub size: u64,
    /// Optional annotations (e.g., `org.opencontainers.image.ref.name`).
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub annotations: BTreeMap<String, String>,
}

/// OCI Image Index (`index.json`).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct OciImageIndex {
    /// OCI schema version (`2`).
    pub schema_version: u32,
    /// Indexed image manifests.
    pub manifests: Vec<OciDescriptor>,
}

/// OCI Image Manifest referencing config and ordered layers.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct OciImageManifest {
    /// OCI schema version (`2`).
    pub schema_version: u32,
    /// Manifest media type.
    pub media_type: String,
    /// Config blob descriptor.
    pub config: OciDescriptor,
    /// Ordered layer blob descriptors.
    pub layers: Vec<OciDescriptor>,
    /// Optional annotations.
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub annotations: BTreeMap<String, String>,
}

/// OCI Image Config blob describing OS, architecture, runtime entrypoint, and rootfs diff IDs.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct OciImageConfig {
    /// Target CPU architecture (`amd64` / `arm64` / `x86_64` / `aarch64`).
    pub architecture: String,
    /// Target OS (`linux`, `windows`, `darwin`, etc.).
    pub os: String,
    /// Container execution defaults.
    pub config: ImageRuntimeConfig,
    /// Rootfs layer diff IDs.
    pub rootfs: ImageRootfs,
}

/// Default runtime configuration embedded in an OCI image config.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "PascalCase")]
pub struct ImageRuntimeConfig {
    /// Default command/entrypoint.
    pub cmd: Vec<String>,
    /// Default environment variables (`KEY=VALUE`).
    pub env: Vec<String>,
    /// Default working directory.
    pub working_dir: String,
    /// Optional labels.
    #[serde(default)]
    pub labels: BTreeMap<String, String>,
}

/// OCI rootfs layer list.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ImageRootfs {
    /// Always `"layers"`.
    #[serde(rename = "type")]
    pub fs_type: String,
    /// Ordered layer digests.
    pub diff_ids: Vec<String>,
}

/// Portable file entry stored inside a VORQEX layer blob.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct LayerFileEntry {
    /// Relative path inside rootfs (validated to contain no `..` or leading `/`).
    pub relative_path: String,
    /// Raw file bytes.
    pub content: Vec<u8>,
    /// Whether executable permission bit should be set on Unix.
    pub executable: bool,
}

/// Portable layer payload serialized into a content-addressed blob.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct LayerArchive {
    /// Ordered file entries in this layer.
    pub files: Vec<LayerFileEntry>,
}

/// Summary metadata for an image stored in the local [`crate::ImageEngine`].
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ImageRecord {
    /// Canonical image reference (`registry/repository:tag`).
    pub reference: String,
    /// Manifest digest (`sha256:...`).
    pub manifest_digest: String,
    /// Total size of manifest, config, and layer blobs in bytes.
    pub total_size_bytes: u64,
    /// Number of layers.
    pub layer_count: usize,
    /// Generated SBOM manifest for the image.
    pub sbom: SbomManifest,
    /// Optional Ed25519 signature over the manifest blob.
    pub signature: Option<SignedArtifact>,
}
