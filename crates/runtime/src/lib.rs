//! **VORQEX Universal Runtime Adapters** (`vorqex-runtime`).
//!
//! Houses modular language ecosystem [`RuntimeAdapter`](vorqex_runtime_manager::RuntimeAdapter)
//! implementations plugged lazily into [`RuntimeRegistry`](vorqex_runtime_manager::RuntimeRegistry).

pub mod dotnet;
pub mod jvm;

use std::sync::Arc;

use vorqex_runtime_manager::RuntimeRegistry;

pub use dotnet::{
    DotNetLanguage, DotNetProjectInfo, DotNetRuntimeAdapter, DotNetRuntimeEntry,
    inspect_dotnet_project, list_host_dotnet_runtimes, parse_dotnet_runtimes_list,
};
pub use jvm::{JvmBuildTool, JvmLanguage, JvmProjectInfo, JvmRuntimeAdapter, inspect_jvm_project};

/// Lazily registers all ecosystem runtime adapters into `registry`.
pub fn register_ecosystem_adapters(registry: &RuntimeRegistry) {
    let _ = registry.register(Arc::new(DotNetRuntimeAdapter::new()));
    let _ = registry.register(Arc::new(JvmRuntimeAdapter::new()));
}
