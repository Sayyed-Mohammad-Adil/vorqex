//! Integration & security tests for Phase 15: Image Engine (OCI Image Layout, Signing, Unpacking, Pruning).

use std::fs;
use std::path::PathBuf;

use vorqex_core::EventBus;
use vorqex_image_engine::{ImageEngine, ImageError, ImagePackRequest};
use vorqex_security::ArtifactSigner;

fn temp_dir(name: &str) -> PathBuf {
    std::env::temp_dir().join(format!("vorqex_img_{name}_{}", std::process::id()))
}

#[test]
fn packs_signs_verifies_unpacks_tags_and_prunes_oci_images() {
    let root = temp_dir("full");
    let _ = fs::remove_dir_all(&root);
    let src_dir = root.join("src_app");
    let store_dir = root.join("oci_store");
    let rootfs_dir = root.join("unpacked_rootfs");

    fs::create_dir_all(src_dir.join("bin")).expect("mkdir bin");
    fs::write(src_dir.join("bin/app"), b"#!/bin/sh\necho hi\n").expect("write app");
    fs::write(src_dir.join("config.toml"), b"port = 8080\n").expect("write config");

    let engine = ImageEngine::open(&store_dir, EventBus::new(16)).expect("open ImageEngine");
    assert!(store_dir.join("oci-layout").is_file());

    let signer = ArtifactSigner::generate("img-release-key");
    let rec = engine
        .pack_from_dir(&ImagePackRequest {
            reference: "localhost:5000/my-api:v1",
            source_dir: &src_dir,
            cmd: vec!["/bin/app".to_owned()],
            env: vec!["APP_ENV=prod".to_owned()],
            working_dir: "/".to_owned(),
            signer: Some(&signer),
        })
        .expect("pack image");

    assert_eq!(rec.reference, "localhost:5000/my-api:v1");
    assert_eq!(rec.layer_count, 1);
    assert_eq!(rec.sbom.components.len(), 2);
    assert!(rec.signature.is_some());
    assert!(store_dir.join("index.json").is_file());

    // Verify manifest, config, layer SHA-256 digests, and Ed25519 signature
    let manifest = engine
        .verify_image("localhost:5000/my-api:v1", Some(&signer.public_key_b64()))
        .expect("verify image");
    assert_eq!(manifest.layers.len(), 1);

    // Tag without duplicating blobs
    let tagged = engine
        .tag("localhost:5000/my-api:v1", "localhost:5000/my-api:latest")
        .expect("tag");
    assert_eq!(tagged.manifest_digest, rec.manifest_digest);
    assert_eq!(engine.list().expect("list").len(), 2);

    // Unpack safely to container rootfs
    let count = engine
        .unpack_to_rootfs(
            "localhost:5000/my-api:latest",
            &rootfs_dir,
            Some(&signer.public_key_b64()),
        )
        .expect("unpack");
    assert_eq!(count, 2);
    assert_eq!(
        fs::read_to_string(rootfs_dir.join("config.toml")).expect("read unpacked"),
        "port = 8080\n"
    );

    // Security check: tampering with the layer blob on disk must fail integrity verification
    let layer_blob_path = engine.blob_path(&manifest.layers[0].digest);
    fs::write(&layer_blob_path, b"CORRUPTED_LAYER_DATA").expect("tamper blob");
    let err = engine
        .verify_image("localhost:5000/my-api:v1", None)
        .expect_err("tampered layer must fail verify");
    assert!(matches!(err, ImageError::IntegrityFailed { .. }));

    // Remove both image tags and prune all unreferenced blobs
    engine.remove("localhost:5000/my-api:v1").expect("rm v1");
    engine
        .remove("localhost:5000/my-api:latest")
        .expect("rm latest");
    let reclaimed = engine.prune_unreferenced_blobs().expect("prune");
    assert_eq!(reclaimed, 3, "expected manifest + config + layer blobs reclaimed");

    let _ = fs::remove_dir_all(&root);
}
