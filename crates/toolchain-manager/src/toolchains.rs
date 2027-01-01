//! Native compiler discovery and bounded-timeout compilation for C, C++, Assembly, Rust, Go, and Objective-C.

use std::fs;
use std::path::PathBuf;
use std::process::Stdio;
use std::time::Duration;

use serde::{Deserialize, Serialize};
use tokio::process::Command;
use tracing::info;
use vorqex_runtime_manager::{find_in_path, probe_version};
use vorqex_security::sha256_hex;

use crate::error::{Result, ToolchainError};

/// Native compiled programming languages supported by VORQEX.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum NativeLanguage {
    /// C (GCC / Clang).
    C,
    /// C++ (G++ / Clang++).
    Cpp,
    /// Assembly (NASM / GAS).
    Assembly,
    /// Rust (`rustc` / Cargo).
    Rust,
    /// Go (`go`).
    Go,
    /// Objective-C (Clang).
    ObjectiveC,
}

impl NativeLanguage {
    /// All supported native languages.
    pub const ALL: [Self; 6] = [
        Self::C,
        Self::Cpp,
        Self::Assembly,
        Self::Rust,
        Self::Go,
        Self::ObjectiveC,
    ];

    /// Candidate compiler binaries probed in priority order.
    #[must_use]
    pub const fn candidate_compilers(self) -> &'static [&'static str] {
        match self {
            Self::C => &["gcc", "clang", "cc"],
            Self::Cpp => &["g++", "clang++", "c++"],
            Self::Assembly => &["nasm", "as"],
            Self::Rust => &["rustc"],
            Self::Go => &["go"],
            Self::ObjectiveC => &["clang"],
        }
    }

    /// Version flag(s) used to query the compiler version.
    #[must_use]
    pub const fn version_args(self) -> &'static [&'static str] {
        match self {
            Self::Go => &["version"],
            Self::C | Self::Cpp | Self::Assembly | Self::Rust | Self::ObjectiveC => &["--version"],
        }
    }

    /// Canonical lowercase identifier.
    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::C => "c",
            Self::Cpp => "cpp",
            Self::Assembly => "assembly",
            Self::Rust => "rust",
            Self::Go => "go",
            Self::ObjectiveC => "objc",
        }
    }

    /// Actionable installation hint if not present on the host.
    #[must_use]
    pub const fn install_hint(self) -> &'static str {
        match self {
            Self::C | Self::Cpp => "install gcc/g++ or clang via your OS package manager",
            Self::Assembly => "install nasm or binutils (gas) via your OS package manager",
            Self::Rust => "install Rust via https://rustup.rs",
            Self::Go => "install Go via https://go.dev/dl",
            Self::ObjectiveC => "install clang with Objective-C runtime support",
        }
    }
}

/// Discovered native compiler metadata.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ToolchainInfo {
    /// Target native language.
    pub language: NativeLanguage,
    /// Compiler binary name that was found (if installed).
    pub compiler_name: Option<String>,
    /// Resolved executable path on the host (if installed).
    pub binary_path: Option<PathBuf>,
    /// Reported version string (if installed).
    pub version: Option<String>,
    /// Whether the toolchain is installed and ready.
    pub available: bool,
}

/// Request to compile a native source file into an executable artifact.
#[derive(Debug, Clone)]
pub struct CompileRequest {
    /// Target native language.
    pub language: NativeLanguage,
    /// Source file path (e.g., `main.rs`, `main.c`, `main.go`).
    pub source_path: PathBuf,
    /// Desired output binary path.
    pub output_path: PathBuf,
    /// Additional compiler flags (e.g., `["-O2"]`).
    pub extra_flags: Vec<String>,
    /// Compilation timeout.
    pub timeout: Duration,
}

/// Compiled native artifact output and SHA-256 digest.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct CompileArtifact {
    /// Language compiled.
    pub language: NativeLanguage,
    /// Compiler binary used.
    pub compiler_used: String,
    /// Output binary path.
    pub output_path: PathBuf,
    /// Lowercase hex SHA-256 digest of the compiled output binary.
    pub sha256: String,
    /// Output file size in bytes.
    pub size_bytes: u64,
}

/// Discovers native compilers on demand and invokes them with timeout and digest verification.
#[derive(Debug, Default, Clone, Copy)]
pub struct NativeToolchainManager;

impl NativeToolchainManager {
    /// Lazily discovers the best available compiler for `language` on `PATH`.
    #[must_use]
    pub fn discover(&self, language: NativeLanguage) -> ToolchainInfo {
        for &bin in language.candidate_compilers() {
            if let Some(path) = find_in_path(bin) {
                let version = probe_version(&path, language.version_args());
                return ToolchainInfo {
                    language,
                    compiler_name: Some(bin.to_owned()),
                    binary_path: Some(path),
                    version,
                    available: true,
                };
            }
        }
        ToolchainInfo {
            language,
            compiler_name: None,
            binary_path: None,
            version: None,
            available: false,
        }
    }

    /// Discovers availability for all 6 native language toolchains.
    #[must_use]
    pub fn discover_all(&self) -> Vec<ToolchainInfo> {
        NativeLanguage::ALL
            .into_iter()
            .map(|lang| self.discover(lang))
            .collect()
    }

    /// Compiles a native source file using the discovered host compiler and hashes the output.
    pub async fn compile(&self, req: &CompileRequest) -> Result<CompileArtifact> {
        if !req.source_path.is_file() {
            return Err(ToolchainError::InvalidSource(req.source_path.clone()));
        }

        let info = self.discover(req.language);
        let (Some(compiler_path), Some(compiler_name)) = (info.binary_path, info.compiler_name)
        else {
            return Err(ToolchainError::NotInstalled {
                toolchain: req.language.as_str().to_owned(),
                install_hint: req.language.install_hint().to_owned(),
            });
        };

        if let Some(parent) = req.output_path.parent()
            && !parent.as_os_str().is_empty()
        {
            fs::create_dir_all(parent).map_err(|e| ToolchainError::io(parent, e))?;
        }

        let mut cmd = Command::new(&compiler_path);
        cmd.stdin(Stdio::null())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .kill_on_drop(true);

        match req.language {
            NativeLanguage::Rust
            | NativeLanguage::C
            | NativeLanguage::Cpp
            | NativeLanguage::Assembly => {
                cmd.arg(&req.source_path)
                    .arg("-o")
                    .arg(&req.output_path)
                    .args(&req.extra_flags);
            }
            NativeLanguage::ObjectiveC => {
                cmd.arg(&req.source_path)
                    .arg("-lobjc")
                    .arg("-o")
                    .arg(&req.output_path)
                    .args(&req.extra_flags);
            }
            NativeLanguage::Go => {
                cmd.arg("build")
                    .arg("-o")
                    .arg(&req.output_path)
                    .args(&req.extra_flags)
                    .arg(&req.source_path);
            }
        }

        let output = tokio::time::timeout(req.timeout, cmd.output())
            .await
            .map_err(|_| ToolchainError::Timeout {
                toolchain: compiler_name.clone(),
                timeout_ms: u64::try_from(req.timeout.as_millis()).unwrap_or(u64::MAX),
            })?
            .map_err(|e| ToolchainError::io(&compiler_path, e))?;

        if !output.status.success() {
            return Err(ToolchainError::CompileFailed {
                toolchain: compiler_name,
                exit_code: output.status.code(),
                stderr: String::from_utf8_lossy(&output.stderr).trim().to_owned(),
            });
        }

        let bytes = fs::read(&req.output_path).map_err(|e| ToolchainError::io(&req.output_path, e))?;
        let size_bytes = u64::try_from(bytes.len()).unwrap_or(u64::MAX);
        let sha256 = sha256_hex(&bytes);

        info!(
            language = req.language.as_str(),
            compiler = %compiler_name,
            output = %req.output_path.display(),
            size_bytes = size_bytes,
            "native artifact compiled successfully"
        );

        Ok(CompileArtifact {
            language: req.language,
            compiler_used: compiler_name,
            output_path: req.output_path.clone(),
            sha256,
            size_bytes,
        })
    }
}
