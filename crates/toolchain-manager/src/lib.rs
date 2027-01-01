//! **VORQEX Native Toolchain Manager** (`vorqex-toolchain-manager`).
//!
//! Discovers and invokes existing native compilers (C, C++, Assembly, Rust, Go, Objective-C)
//! and registers their [`RuntimeAdapter`](vorqex_runtime_manager::RuntimeAdapter) implementations
//! into [`RuntimeRegistry`](vorqex_runtime_manager::RuntimeRegistry).

pub mod adapters;
pub mod error;
pub mod toolchains;

pub use adapters::{
    AssemblyRuntimeAdapter, CCppRuntimeAdapter, GoRuntimeAdapter, ObjectiveCRuntimeAdapter,
    RustRuntimeAdapter, register_native_adapters,
};
pub use error::{Result, ToolchainError};
pub use toolchains::{
    CompileArtifact, CompileRequest, NativeLanguage, NativeToolchainManager, ToolchainInfo,
};
