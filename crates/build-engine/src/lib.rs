//! **VORQEX Universal Build Engine** (`vorqex-build-engine`).
//!
//! Automatically detects project build ecosystems, computes deterministic SHA-256
//! source fingerprints, serves tamper-checked cache hits, runs dependency & build steps,
//! generates SBOM manifests, and optionally signs produced artifacts with Ed25519.

pub mod cache;
pub mod error;
pub mod plan;

use std::fs;
use std::path::{Path, PathBuf};
use std::process::Stdio;
use std::time::{Duration, Instant};

use serde::{Deserialize, Serialize};
use tokio::process::Command;
use tracing::info;
use vorqex_core::{EventBus, PlatformEvent};
use vorqex_runtime_manager::find_in_path;
use vorqex_security::{ArtifactSigner, SbomManifest, SignedArtifact, sha256_hex};

pub use cache::{BuildCache, BuildCacheEntry, BuiltArtifact};
pub use error::{BuildError, Result};
pub use plan::{
    BuildEcosystem, BuildPlan, BuildStep, compute_project_fingerprint, detect_build_ecosystem,
    plan_build,
};

/// Request to build a project directory through [`UniversalBuildEngine`].
pub struct BuildRequest<'a> {
    /// Project root directory.
    pub project_dir: &'a Path,
    /// Run in offline-first mode (skips remote dependency downloads where supported).
    pub offline: bool,
    /// Whether to consult and populate the content-addressed [`BuildCache`].
    pub use_cache: bool,
    /// Maximum timeout per build step.
    pub step_timeout: Duration,
    /// Optional Ed25519 signer to attest every produced artifact.
    pub signer: Option<&'a ArtifactSigner>,
}

/// Completed build outcome including artifacts, SBOM, attestations, and cache status.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct BuildResult {
    /// Detected build ecosystem.
    pub ecosystem: BuildEcosystem,
    /// Deterministic SHA-256 source fingerprint.
    pub fingerprint: String,
    /// `true` if served directly from the verified [`BuildCache`].
    pub cache_hit: bool,
    /// Produced artifacts with SHA-256 digests.
    pub artifacts: Vec<BuiltArtifact>,
    /// Generated SBOM manifest.
    pub sbom: SbomManifest,
    /// Optional Ed25519 signed attestations.
    pub attestations: Vec<SignedArtifact>,
    /// Total build duration in milliseconds.
    pub duration_ms: u64,
}

/// Coordinates multi-ecosystem builds, caching, SBOM generation, and supply-chain signing.
pub struct UniversalBuildEngine {
    cache: BuildCache,
    events: EventBus,
}

impl UniversalBuildEngine {
    /// Creates a new [`UniversalBuildEngine`] with a bounded cache in `cache_dir`.
    #[must_use]
    pub fn new(cache_dir: impl Into<PathBuf>, max_cache_entries: usize, events: EventBus) -> Self {
        Self {
            cache: BuildCache::new(cache_dir, max_cache_entries),
            events,
        }
    }

    /// Plans and executes a build for `req`, returning artifacts, SBOM, and optional signatures.
    pub async fn build(&self, req: &BuildRequest<'_>) -> Result<BuildResult> {
        let started = Instant::now();
        let plan = plan_build(req.project_dir, req.offline)?;

        if req.use_cache
            && let Some(cached) = self.cache.lookup_verified(&plan.fingerprint)?
        {
            let duration_ms = u64::try_from(started.elapsed().as_millis()).unwrap_or(u64::MAX);
            info!(
                ecosystem = ?cached.ecosystem,
                fingerprint = %cached.fingerprint,
                "serving verified build cache hit"
            );
            return Ok(BuildResult {
                ecosystem: cached.ecosystem,
                fingerprint: cached.fingerprint,
                cache_hit: true,
                artifacts: cached.artifacts,
                sbom: cached.sbom,
                attestations: cached.attestations,
                duration_ms,
            });
        }

        for step in plan
            .dependency_steps
            .iter()
            .chain(plan.build_steps.iter())
        {
            run_build_step(step, &plan.project_dir, req.step_timeout).await?;
        }

        let artifacts = collect_artifacts(&plan.project_dir, &plan.artifact_dirs)?;
        let project_name = plan
            .project_dir
            .file_name()
            .map_or_else(|| "vorqex-app".to_owned(), |n| n.to_string_lossy().into_owned());

        let mut sbom = SbomManifest::new(project_name);
        let mut attestations = Vec::new();
        for art in &artifacts {
            sbom.add_component(&art.name, &plan.fingerprint[..12], &art.sha256);
            if let Some(signer) = req.signer {
                let bytes = fs::read(&art.path).map_err(|e| BuildError::io(&art.path, e))?;
                attestations.push(signer.sign(&art.name, &bytes));
            }
        }

        let final_fingerprint =
            compute_project_fingerprint(&plan.project_dir).unwrap_or_else(|_| plan.fingerprint.clone());

        if req.use_cache {
            let entry = BuildCacheEntry {
                fingerprint: final_fingerprint.clone(),
                ecosystem: plan.ecosystem,
                artifacts: artifacts.clone(),
                sbom: sbom.clone(),
                attestations: attestations.clone(),
                cached_at_ms: 0,
            };
            let _ = self.cache.store(entry.clone());
            if final_fingerprint != plan.fingerprint {
                let mut pre_entry = entry;
                pre_entry.fingerprint.clone_from(&plan.fingerprint);
                let _ = self.cache.store(pre_entry);
            }
        }

        let duration_ms = u64::try_from(started.elapsed().as_millis()).unwrap_or(u64::MAX);
        let payload = serde_json::json!({
            "ecosystem": plan.ecosystem,
            "fingerprint": final_fingerprint,
            "artifacts": artifacts.len(),
            "duration_ms": duration_ms,
        })
        .to_string();
        self.events.publish(
            "build-engine",
            PlatformEvent::Custom {
                topic: "build.completed".to_owned(),
                payload,
            },
        );

        Ok(BuildResult {
            ecosystem: plan.ecosystem,
            fingerprint: final_fingerprint,
            cache_hit: false,
            artifacts,
            sbom,
            attestations,
            duration_ms,
        })
    }
}

async fn run_build_step(step: &BuildStep, project_dir: &Path, timeout: Duration) -> Result<()> {
    let bin = find_in_path(&step.program).ok_or_else(|| BuildError::ToolNotInstalled {
        tool: step.program.clone(),
        install_hint: step.install_hint.clone(),
    })?;

    let mut cmd = Command::new(&bin);
    cmd.args(&step.args)
        .current_dir(project_dir)
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .kill_on_drop(true);
    for (k, v) in &step.env {
        cmd.env(k, v);
    }

    let output = tokio::time::timeout(timeout, cmd.output())
        .await
        .map_err(|_| BuildError::Timeout {
            step: step.name.clone(),
            timeout_ms: u64::try_from(timeout.as_millis()).unwrap_or(u64::MAX),
        })?
        .map_err(|e| BuildError::io(&bin, e))?;

    if !output.status.success() {
        return Err(BuildError::StepFailed {
            step: step.name.clone(),
            exit_code: output.status.code(),
            stderr: String::from_utf8_lossy(&output.stderr).trim().to_owned(),
        });
    }

    Ok(())
}

fn collect_artifacts(project_dir: &Path, artifact_dirs: &[PathBuf]) -> Result<Vec<BuiltArtifact>> {
    let mut found = Vec::new();
    for rel_dir in artifact_dirs {
        let dir = project_dir.join(rel_dir);
        if !dir.is_dir() {
            continue;
        }
        let entries = fs::read_dir(&dir).map_err(|e| BuildError::io(&dir, e))?;
        for entry in entries.flatten() {
            let path = entry.path();
            if !path.is_file() {
                continue;
            }
            let name = entry.file_name().to_string_lossy().into_owned();
            // Skip Cargo dep-info (.d) and lockfiles when collecting top-level artifacts
            if path
                .extension()
                .is_some_and(|ext| ext.eq_ignore_ascii_case("d"))
                || name.starts_with('.')
            {
                continue;
            }
            let bytes = fs::read(&path).map_err(|e| BuildError::io(&path, e))?;
            found.push(BuiltArtifact {
                name,
                size_bytes: u64::try_from(bytes.len()).unwrap_or(u64::MAX),
                sha256: sha256_hex(&bytes),
                path,
            });
        }
    }
    found.sort_by(|a, b| a.name.cmp(&b.name));
    Ok(found)
}
