//! Integration & security tests for Phase 13: Universal Build Engine.

use std::fs;
use std::path::PathBuf;
use std::time::Duration;

use vorqex_build_engine::{
    BuildEcosystem, BuildRequest, UniversalBuildEngine, detect_build_ecosystem, plan_build,
};
use vorqex_core::EventBus;
use vorqex_security::{ArtifactSigner, verify_signed_artifact};

fn temp_dir(name: &str) -> PathBuf {
    std::env::temp_dir().join(format!("vorqex_build_{name}_{}", std::process::id()))
}

#[test]
fn plans_builds_for_all_supported_ecosystems() {
    for (marker, expected) in [
        ("Cargo.toml", BuildEcosystem::Rust),
        ("go.mod", BuildEcosystem::Go),
        ("App.csproj", BuildEcosystem::DotNet),
        ("pom.xml", BuildEcosystem::JvmMaven),
        ("build.gradle.kts", BuildEcosystem::JvmGradle),
        ("package.json", BuildEcosystem::NodeJs),
        ("pyproject.toml", BuildEcosystem::Python),
        ("CMakeLists.txt", BuildEcosystem::CMake),
        ("Makefile", BuildEcosystem::Make),
    ] {
        let dir = temp_dir(&format!("{expected:?}"));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).expect("mkdir");
        fs::write(dir.join(marker), "stub").expect("write marker");

        assert_eq!(detect_build_ecosystem(&dir), Some(expected));
        let plan = plan_build(&dir, true).expect("plan build");
        assert_eq!(plan.ecosystem, expected);
        assert_eq!(plan.fingerprint.len(), 64);

        let _ = fs::remove_dir_all(&dir);
    }
}

#[tokio::test]
async fn builds_real_rust_project_signs_sbom_caches_and_detects_tampering() {
    let root = temp_dir("real_cargo");
    let _ = fs::remove_dir_all(&root);
    let proj_dir = root.join("hello_app");
    let cache_dir = root.join("cache");
    fs::create_dir_all(proj_dir.join("src")).expect("mkdir src");

    fs::write(
        proj_dir.join("Cargo.toml"),
        "[package]\nname = \"hello_app\"\nversion = \"0.1.0\"\nedition = \"2021\"\n",
    )
    .expect("write Cargo.toml");
    fs::write(
        proj_dir.join("src/main.rs"),
        "fn main() { println!(\"built-by-vorqex\"); }\n",
    )
    .expect("write main.rs");

    let signer = ArtifactSigner::generate("build-engine-test");
    let engine = UniversalBuildEngine::new(&cache_dir, 16, EventBus::new(16));

    // 1. Cold build (offline = true, zero external deps)
    let res1 = engine
        .build(&BuildRequest {
            project_dir: &proj_dir,
            offline: true,
            use_cache: true,
            step_timeout: Duration::from_secs(60),
            signer: Some(&signer),
        })
        .await
        .expect("cold build succeeds");

    assert!(!res1.cache_hit);
    assert_eq!(res1.ecosystem, BuildEcosystem::Rust);
    assert_ne!(res1.artifacts.len(), 0, "expected compiled binary artifact");
    assert_eq!(res1.sbom.components.len(), res1.artifacts.len());
    assert_eq!(res1.attestations.len(), res1.artifacts.len());

    // Verify Ed25519 signature on produced binary
    let first_art = &res1.artifacts[0];
    let first_bytes = fs::read(&first_art.path).expect("read artifact");
    verify_signed_artifact(&res1.attestations[0], &first_bytes, &signer.public_key_b64())
        .expect("Ed25519 signature must verify");

    // 2. Second build with unchanged sources must be a verified cache hit
    let res2 = engine
        .build(&BuildRequest {
            project_dir: &proj_dir,
            offline: true,
            use_cache: true,
            step_timeout: Duration::from_secs(60),
            signer: Some(&signer),
        })
        .await
        .expect("cached build succeeds");
    assert!(res2.cache_hit);
    assert_eq!(res2.fingerprint, res1.fingerprint);

    // 3. Security check: tampering with cached artifact on disk must invalidate the cache hit
    fs::write(&first_art.path, b"TAMPERED_BINARY").expect("tamper artifact");
    let res3 = engine
        .build(&BuildRequest {
            project_dir: &proj_dir,
            offline: true,
            use_cache: true,
            step_timeout: Duration::from_secs(60),
            signer: Some(&signer),
        })
        .await
        .expect("rebuild after tamper succeeds");
    assert!(
        !res3.cache_hit,
        "tampered cached artifact must not be served as a cache hit"
    );

    let _ = fs::remove_dir_all(&root);
}
