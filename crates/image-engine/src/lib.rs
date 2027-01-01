//! **VORQEX Image Engine** (`vorqex-image-engine`).
//!
//! Independent, OCI Image Layout v1.0.0 compatible content-addressed image store supporting
//! blob deduplication, image packing, SHA-256 + Ed25519 integrity verification, path-traversal-safe
//! `rootfs` unpacking, tagging, and unreferenced blob pruning.

pub mod error;
pub mod oci_image;
pub mod reference;

use std::collections::{BTreeMap, BTreeSet};
use std::fs;
use std::path::{Path, PathBuf};

use tracing::info;
use vorqex_core::{CpuArch, EventBus, OsFamily, PlatformEvent};
use vorqex_security::{ArtifactSigner, SbomManifest, sha256_hex, verify_signed_artifact};

pub use error::{ImageError, Result};
pub use oci_image::{
    ImageRecord, ImageRootfs, ImageRuntimeConfig, LayerArchive, LayerFileEntry,
    MEDIA_TYPE_OCI_CONFIG, MEDIA_TYPE_OCI_MANIFEST, MEDIA_TYPE_VORQEX_LAYER, OciDescriptor,
    OciImageConfig, OciImageIndex, OciImageManifest,
};
pub use reference::{DEFAULT_REGISTRY, ImageReference};

/// Request to pack a local directory into a content-addressed OCI image.
pub struct ImagePackRequest<'a> {
    /// Target image reference (e.g., `"local/my-app:v1"`).
    pub reference: &'a str,
    /// Source directory whose files become the image layer.
    pub source_dir: &'a Path,
    /// Default command (`Cmd`).
    pub cmd: Vec<String>,
    /// Default environment (`KEY=VALUE`).
    pub env: Vec<String>,
    /// Default working directory inside the container.
    pub working_dir: String,
    /// Optional Ed25519 signer to sign the OCI manifest.
    pub signer: Option<&'a ArtifactSigner>,
}

/// Content-addressed OCI image store and manager.
pub struct ImageEngine {
    root_dir: PathBuf,
    events: EventBus,
}

impl ImageEngine {
    /// Opens or initializes an OCI Image Layout store under `root_dir`.
    pub fn open(root_dir: impl Into<PathBuf>, events: EventBus) -> Result<Self> {
        let root_dir = root_dir.into();
        let blobs_dir = root_dir.join("blobs").join("sha256");
        fs::create_dir_all(&blobs_dir).map_err(|e| ImageError::io(&blobs_dir, e))?;

        let layout_file = root_dir.join("oci-layout");
        if !layout_file.exists() {
            fs::write(&layout_file, r#"{"imageLayoutVersion":"1.0.0"}"#)
                .map_err(|e| ImageError::io(&layout_file, e))?;
        }
        Ok(Self { root_dir, events })
    }

    /// Packs `req.source_dir` into a content-addressed OCI image (deduplicating identical blobs),
    /// generates an SBOM, optionally signs the manifest, and registers it in the local catalog.
    pub fn pack_from_dir(&self, req: &ImagePackRequest<'_>) -> Result<ImageRecord> {
        let parsed_ref = ImageReference::parse(req.reference)?;
        let canonical = parsed_ref.canonical_tag();

        let mut files = Vec::new();
        collect_layer_files(req.source_dir, req.source_dir, &mut files)?;
        files.sort_by(|a, b| a.relative_path.cmp(&b.relative_path));

        let mut sbom = SbomManifest::new(&canonical);
        for f in &files {
            sbom.add_component(&f.relative_path, &parsed_ref.tag, sha256_hex(&f.content));
        }

        let layer_bytes = serde_json::to_vec(&LayerArchive { files })?;
        let layer_desc = self.write_blob(&layer_bytes, MEDIA_TYPE_VORQEX_LAYER)?;

        let config = OciImageConfig {
            architecture: CpuArch::current().to_string(),
            os: OsFamily::current().to_string(),
            config: ImageRuntimeConfig {
                cmd: req.cmd.clone(),
                env: req.env.clone(),
                working_dir: req.working_dir.clone(),
                labels: BTreeMap::new(),
            },
            rootfs: ImageRootfs {
                fs_type: "layers".to_owned(),
                diff_ids: vec![layer_desc.digest.clone()],
            },
        };
        let config_bytes = serde_json::to_vec_pretty(&config)?;
        let config_desc = self.write_blob(&config_bytes, MEDIA_TYPE_OCI_CONFIG)?;

        let mut annotations = BTreeMap::new();
        annotations.insert(
            "org.opencontainers.image.ref.name".to_owned(),
            canonical.clone(),
        );

        let manifest = OciImageManifest {
            schema_version: 2,
            media_type: MEDIA_TYPE_OCI_MANIFEST.to_owned(),
            config: config_desc.clone(),
            layers: vec![layer_desc.clone()],
            annotations,
        };
        let manifest_bytes = serde_json::to_vec_pretty(&manifest)?;
        let manifest_desc = self.write_blob(&manifest_bytes, MEDIA_TYPE_OCI_MANIFEST)?;

        let signature = req.signer.map(|s| s.sign(&canonical, &manifest_bytes));
        let total_size_bytes = manifest_desc.size + config_desc.size + layer_desc.size;

        let record = ImageRecord {
            reference: canonical.clone(),
            manifest_digest: manifest_desc.digest,
            total_size_bytes,
            layer_count: 1,
            sbom,
            signature,
        };

        let mut catalog = self.load_catalog()?;
        catalog.insert(canonical.clone(), record.clone());
        self.save_catalog(&catalog)?;
        self.sync_oci_index(&catalog)?;

        self.emit_event("image.packed", &canonical, &record.manifest_digest);
        info!(image = %canonical, digest = %record.manifest_digest, "OCI image packed");
        Ok(record)
    }

    /// Re-verifies every blob (manifest, config, and all layers) against its SHA-256 digest
    /// and optionally verifies an Ed25519 signature against `public_key_b64`.
    pub fn verify_image(
        &self,
        reference: &str,
        public_key_b64: Option<&str>,
    ) -> Result<OciImageManifest> {
        let canonical = ImageReference::parse(reference)?.canonical_tag();
        let catalog = self.load_catalog()?;
        let record = catalog
            .get(&canonical)
            .ok_or_else(|| ImageError::NotFound(canonical.clone()))?;

        let manifest_bytes = self.read_verified_blob(&record.manifest_digest)?;
        if let Some(pk) = public_key_b64 {
            let sig = record.signature.as_ref().ok_or_else(|| {
                ImageError::SignatureFailed("image has no Ed25519 signature".to_owned())
            })?;
            verify_signed_artifact(sig, &manifest_bytes, pk)
                .map_err(|e| ImageError::SignatureFailed(e.to_string()))?;
        }

        let manifest: OciImageManifest = serde_json::from_slice(&manifest_bytes)?;
        let _ = self.read_verified_blob(&manifest.config.digest)?;
        for layer in &manifest.layers {
            let _ = self.read_verified_blob(&layer.digest)?;
        }

        Ok(manifest)
    }

    /// Verifies image integrity and unpacks all layers safely into `target_rootfs`.
    pub fn unpack_to_rootfs(
        &self,
        reference: &str,
        target_rootfs: &Path,
        public_key_b64: Option<&str>,
    ) -> Result<usize> {
        let manifest = self.verify_image(reference, public_key_b64)?;
        fs::create_dir_all(target_rootfs).map_err(|e| ImageError::io(target_rootfs, e))?;

        let mut unpacked_files = 0;
        for layer in &manifest.layers {
            let raw = self.read_verified_blob(&layer.digest)?;
            let archive: LayerArchive = serde_json::from_slice(&raw)?;
            for entry in archive.files {
                validate_safe_rel_path(&entry.relative_path)?;
                let dest = target_rootfs.join(&entry.relative_path);
                if let Some(parent) = dest.parent() {
                    fs::create_dir_all(parent).map_err(|e| ImageError::io(parent, e))?;
                }
                fs::write(&dest, &entry.content).map_err(|e| ImageError::io(&dest, e))?;
                if entry.executable {
                    set_executable_bit(&dest)?;
                }
                unpacked_files += 1;
            }
        }
        Ok(unpacked_files)
    }

    /// Tags an existing image under a new reference (zero blob duplication).
    pub fn tag(&self, source_ref: &str, target_ref: &str) -> Result<ImageRecord> {
        let src_canonical = ImageReference::parse(source_ref)?.canonical_tag();
        let dst_canonical = ImageReference::parse(target_ref)?.canonical_tag();

        let mut catalog = self.load_catalog()?;
        let mut record = catalog
            .get(&src_canonical)
            .cloned()
            .ok_or(ImageError::NotFound(src_canonical))?;
        record.reference.clone_from(&dst_canonical);
        catalog.insert(dst_canonical, record.clone());
        self.save_catalog(&catalog)?;
        self.sync_oci_index(&catalog)?;
        Ok(record)
    }

    /// Lists all locally stored images.
    pub fn list(&self) -> Result<Vec<ImageRecord>> {
        Ok(self.load_catalog()?.into_values().collect())
    }

    /// Removes an image reference from the local catalog.
    pub fn remove(&self, reference: &str) -> Result<()> {
        let canonical = ImageReference::parse(reference)?.canonical_tag();
        let mut catalog = self.load_catalog()?;
        if catalog.remove(&canonical).is_none() {
            return Err(ImageError::NotFound(canonical));
        }
        self.save_catalog(&catalog)?;
        self.sync_oci_index(&catalog)?;
        Ok(())
    }

    /// Deletes all blobs under `blobs/sha256/` not referenced by any indexed image manifest,
    /// returning the count of reclaimed blob files.
    pub fn prune_unreferenced_blobs(&self) -> Result<usize> {
        let catalog = self.load_catalog()?;
        let mut live_digests = BTreeSet::new();

        for rec in catalog.values() {
            live_digests.insert(strip_sha256_prefix(&rec.manifest_digest).to_owned());
            if let Ok(bytes) = self.read_verified_blob(&rec.manifest_digest)
                && let Ok(manifest) = serde_json::from_slice::<OciImageManifest>(&bytes)
            {
                live_digests.insert(strip_sha256_prefix(&manifest.config.digest).to_owned());
                for layer in manifest.layers {
                    live_digests.insert(strip_sha256_prefix(&layer.digest).to_owned());
                }
            }
        }

        let blobs_dir = self.root_dir.join("blobs").join("sha256");
        let mut removed = 0;
        for entry in fs::read_dir(&blobs_dir)
            .map_err(|e| ImageError::io(&blobs_dir, e))?
            .flatten()
        {
            let name = entry.file_name().to_string_lossy().into_owned();
            if !live_digests.contains(&name) {
                let path = entry.path();
                if path.is_file() {
                    fs::remove_file(&path).map_err(|e| ImageError::io(&path, e))?;
                    removed += 1;
                }
            }
        }
        Ok(removed)
    }

    /// Returns the filesystem path of a blob for a `sha256:<hex>` digest.
    #[must_use]
    pub fn blob_path(&self, digest: &str) -> PathBuf {
        self.root_dir
            .join("blobs")
            .join("sha256")
            .join(strip_sha256_prefix(digest))
    }

    fn write_blob(&self, bytes: &[u8], media_type: &str) -> Result<OciDescriptor> {
        let hex = sha256_hex(bytes);
        let digest = format!("sha256:{hex}");
        let path = self.blob_path(&digest);
        // Content-addressed deduplication: skip write if identical blob already exists
        if !path.is_file() {
            fs::write(&path, bytes).map_err(|e| ImageError::io(&path, e))?;
        }
        Ok(OciDescriptor {
            media_type: media_type.to_owned(),
            digest,
            size: u64::try_from(bytes.len()).unwrap_or(u64::MAX),
            annotations: BTreeMap::new(),
        })
    }

    fn read_verified_blob(&self, digest: &str) -> Result<Vec<u8>> {
        let expected_hex = strip_sha256_prefix(digest);
        let path = self.blob_path(digest);
        let bytes = fs::read(&path).map_err(|_| ImageError::IntegrityFailed {
            digest: digest.to_owned(),
            reason: "blob missing from store".to_owned(),
        })?;
        let actual_hex = sha256_hex(&bytes);
        if actual_hex != expected_hex {
            return Err(ImageError::IntegrityFailed {
                digest: digest.to_owned(),
                reason: format!("SHA-256 mismatch (actual sha256:{actual_hex})"),
            });
        }
        Ok(bytes)
    }

    fn catalog_path(&self) -> PathBuf {
        self.root_dir.join("vorqex-catalog.json")
    }

    fn load_catalog(&self) -> Result<BTreeMap<String, ImageRecord>> {
        let path = self.catalog_path();
        if !path.is_file() {
            return Ok(BTreeMap::new());
        }
        let raw = fs::read_to_string(&path).map_err(|e| ImageError::io(&path, e))?;
        Ok(serde_json::from_str(&raw)?)
    }

    fn save_catalog(&self, catalog: &BTreeMap<String, ImageRecord>) -> Result<()> {
        let path = self.catalog_path();
        let encoded = serde_json::to_string_pretty(catalog)?;
        fs::write(&path, encoded).map_err(|e| ImageError::io(&path, e))
    }

    fn sync_oci_index(&self, catalog: &BTreeMap<String, ImageRecord>) -> Result<()> {
        let manifests: Vec<OciDescriptor> = catalog
            .values()
            .map(|rec| {
                let mut ann = BTreeMap::new();
                ann.insert(
                    "org.opencontainers.image.ref.name".to_owned(),
                    rec.reference.clone(),
                );
                let size = fs::metadata(self.blob_path(&rec.manifest_digest))
                    .map_or(0, |m| m.len());
                OciDescriptor {
                    media_type: MEDIA_TYPE_OCI_MANIFEST.to_owned(),
                    digest: rec.manifest_digest.clone(),
                    size,
                    annotations: ann,
                }
            })
            .collect();

        let index = OciImageIndex {
            schema_version: 2,
            manifests,
        };
        let path = self.root_dir.join("index.json");
        let encoded = serde_json::to_string_pretty(&index)?;
        fs::write(&path, encoded).map_err(|e| ImageError::io(&path, e))
    }

    fn emit_event(&self, topic: &str, reference: &str, digest: &str) {
        let payload = serde_json::json!({
            "image": reference,
            "digest": digest,
        })
        .to_string();
        self.events.publish(
            "image-engine",
            PlatformEvent::Custom {
                topic: topic.to_owned(),
                payload,
            },
        );
    }
}

fn strip_sha256_prefix(digest: &str) -> &str {
    digest.strip_prefix("sha256:").unwrap_or(digest)
}

fn validate_safe_rel_path(rel: &str) -> Result<()> {
    if rel.is_empty()
        || rel.starts_with('/')
        || rel.starts_with('\\')
        || rel.contains("..")
        || rel.contains(':')
    {
        return Err(ImageError::UnsafePath(rel.to_owned()));
    }
    Ok(())
}

fn collect_layer_files(root: &Path, current: &Path, out: &mut Vec<LayerFileEntry>) -> Result<()> {
    for entry in fs::read_dir(current)
        .map_err(|e| ImageError::io(current, e))?
        .flatten()
    {
        let path = entry.path();
        if path.is_dir() {
            collect_layer_files(root, &path, out)?;
        } else if path.is_file()
            && let Ok(rel) = path.strip_prefix(root)
        {
            let content = fs::read(&path).map_err(|e| ImageError::io(&path, e))?;
            let executable = is_executable(&path);
            let rel_str = rel.to_string_lossy().replace('\\', "/");
            validate_safe_rel_path(&rel_str)?;
            out.push(LayerFileEntry {
                relative_path: rel_str,
                content,
                executable,
            });
        }
    }
    Ok(())
}

fn is_executable(path: &Path) -> bool {
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        fs::metadata(path).is_ok_and(|m| (m.permissions().mode() & 0o111) != 0)
    }
    #[cfg(not(unix))]
    {
        let _ = path;
        false
    }
}

#[allow(clippy::unnecessary_wraps)]
fn set_executable_bit(path: &Path) -> Result<()> {
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        let mut perms = fs::metadata(path)
            .map_err(|e| ImageError::io(path, e))?
            .permissions();
        perms.set_mode(0o755);
        fs::set_permissions(path, perms).map_err(|e| ImageError::io(path, e))?;
    }
    #[cfg(not(unix))]
    {
        let _ = path;
    }
    Ok(())
}
