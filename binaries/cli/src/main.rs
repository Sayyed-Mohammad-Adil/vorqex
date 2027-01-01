//! `xrun` — Unified CLI for the VORQEX Universal Runtime & Infrastructure Platform.

use std::path::{Path, PathBuf};
use std::process::ExitCode;
use std::sync::Arc;

use clap::{Parser, Subcommand};
use vorqex_core::config::PROJECT_CONFIG_FILE;
use vorqex_core::diagnostics::detect_project_languages;
use vorqex_core::{
    CapabilityStatus, LogFormat, OperatingMode, PLATFORM_NAME, ProjectConfig, SystemProfile,
    TAGLINE, VERSION, current_os_adapter, init_tracing,
};
use vorqex_runtime::register_ecosystem_adapters;
use vorqex_runtime_manager::{NativeBinaryAdapter, RuntimeAvailability, RuntimeRegistry};
use vorqex_toolchain_manager::register_native_adapters;

#[derive(Debug, Parser)]
#[command(
    name = "xrun",
    version = VERSION,
    about = "VORQEX — Universal Runtime & Infrastructure Platform CLI",
    long_about = "One Platform. Every Runtime. Every Server."
)]
struct Cli {
    /// Log level filter (e.g., error, warn, info, debug).
    #[arg(long, default_value = "warn", global = true)]
    log_level: String,

    #[command(subcommand)]
    command: Commands,
}

#[derive(Debug, Subcommand)]
enum Commands {
    /// Inspect host hardware, operating mode recommendation, and security isolation readiness.
    Doctor {
        /// Output diagnostics as machine-readable JSON.
        #[arg(long)]
        json: bool,
    },
    /// Initialize a vorqex.toml project configuration with automatic runtime detection.
    Init {
        /// Target project directory (defaults to current working directory).
        #[arg(default_value = ".")]
        path: PathBuf,
        /// Explicit application name (defaults to directory name).
        #[arg(long)]
        name: Option<String>,
        /// Explicit runtime override (defaults to detected runtime or "auto").
        #[arg(long)]
        runtime: Option<String>,
        /// Overwrite an existing vorqex.toml file.
        #[arg(long)]
        force: bool,
    },
    /// Display platform version and adaptive operating mode summary.
    Info,
    /// Manage and inspect universal language runtimes.
    Runtime {
        #[command(subcommand)]
        action: RuntimeCommands,
    },
    /// Parse and execute an `XScript` (`.xs`) automation script in the sandbox.
    Run {
        /// Path to the `.xs` script file.
        script: PathBuf,
        /// Output execution summary as JSON.
        #[arg(long)]
        json: bool,
    },
}

#[derive(Debug, Subcommand)]
enum RuntimeCommands {
    /// List registered runtimes and lazily probe availability.
    List {
        /// Output as machine-readable JSON.
        #[arg(long)]
        json: bool,
    },
    /// Probe availability of a specific runtime by ID.
    Check {
        /// Runtime ID (e.g., `native`).
        id: String,
    },
}

fn main() -> ExitCode {
    let cli = Cli::parse();
    let _ = init_tracing(&cli.log_level, LogFormat::Compact);

    match run(cli.command) {
        Ok(()) => ExitCode::SUCCESS,
        Err(err) => {
            eprintln!("error: {err}");
            ExitCode::FAILURE
        }
    }
}

fn run(command: Commands) -> vorqex_core::Result<()> {
    match command {
        Commands::Doctor { json } => cmd_doctor(json),
        Commands::Init {
            path,
            name,
            runtime,
            force,
        } => cmd_init(&path, name, runtime, force),
        Commands::Info => {
            cmd_info();
            Ok(())
        }
        Commands::Runtime { action } => cmd_runtime(action),
        Commands::Run { script, json } => cmd_run_xscript(&script, json),
    }
}

fn cmd_run_xscript(path: &Path, json: bool) -> vorqex_core::Result<()> {
    let source =
        std::fs::read_to_string(path).map_err(|e| vorqex_core::VorqexError::io(path, e))?;
    let output = vorqex_xscript::run_source(&source)
        .map_err(|e| vorqex_core::VorqexError::Init(e.to_string()))?;

    if json {
        let encoded = serde_json::to_string_pretty(&output)
            .map_err(|e| vorqex_core::VorqexError::Init(e.to_string()))?;
        println!("{encoded}");
    } else {
        println!(
            "XScript v{} executed {} (steps={}, projects={}, handlers={}, actions={})",
            vorqex_xscript::XSCRIPT_VERSION,
            path.display(),
            output.steps_executed,
            output.projects.len(),
            output.registered_handlers.len(),
            output.actions.len()
        );
        for act in &output.actions {
            println!("  -> {}({:?})", act.action, act.args);
        }
    }
    Ok(())
}

fn build_cli_registry() -> RuntimeRegistry {
    let reg = RuntimeRegistry::new();
    let _ = reg.register(Arc::new(NativeBinaryAdapter::new()));
    register_native_adapters(&reg);
    register_ecosystem_adapters(&reg);
    reg
}

fn cmd_runtime(action: RuntimeCommands) -> vorqex_core::Result<()> {
    let registry = build_cli_registry();
    match action {
        RuntimeCommands::List { json } => {
            let summaries = registry
                .list(true)
                .map_err(|e| vorqex_core::VorqexError::Init(e.to_string()))?;
            if json {
                let output = serde_json::to_string_pretty(&summaries)
                    .map_err(|e| vorqex_core::VorqexError::Init(e.to_string()))?;
                println!("{output}");
                return Ok(());
            }
            println!("{PLATFORM_NAME} v{VERSION} — Registered Runtimes");
            for item in summaries {
                let status = match item.availability {
                    Some(RuntimeAvailability::Installed { version, .. }) => {
                        format!("installed ({})", version.unwrap_or_else(|| "ready".to_owned()))
                    }
                    Some(RuntimeAvailability::NotInstalled { .. }) => "not installed".to_owned(),
                    Some(RuntimeAvailability::Unavailable { reason }) => {
                        format!("unavailable ({reason})")
                    }
                    None => "not probed".to_owned(),
                };
                println!(
                    "  - {:<12} {:<24} [{:?}] -> {}",
                    item.descriptor.id, item.descriptor.display_name, item.descriptor.ecosystem, status
                );
            }
            Ok(())
        }
        RuntimeCommands::Check { id } => {
            let avail = registry
                .check_availability(&id)
                .map_err(|e| vorqex_core::VorqexError::Init(e.to_string()))?;
            println!("{id}: {avail:?}");
            Ok(())
        }
    }
}

fn cmd_doctor(json: bool) -> vorqex_core::Result<()> {
    let profile = SystemProfile::detect();
    let adapter = current_os_adapter();
    let capabilities = adapter.capabilities();

    if json {
        let payload = serde_json::json!({
            "system": profile,
            "os_adapter": adapter.adapter_name(),
            "service_manager": adapter.service_manager_name(),
            "capabilities": capabilities,
        });
        let output = serde_json::to_string_pretty(&payload)
            .map_err(|e| vorqex_core::VorqexError::Init(e.to_string()))?;
        println!("{output}");
        return Ok(());
    }

    println!("{PLATFORM_NAME} v{VERSION} — System Diagnostics");
    println!("  OS / Arch:         {}/{}", profile.os, profile.arch);
    println!("  OS Adapter:        {}", adapter.adapter_name());
    println!(
        "  Service Manager:   {}",
        adapter.service_manager_name().unwrap_or("none")
    );
    println!("  CPU Cores:         {}", profile.cpu_cores);
    match (profile.total_ram_mb, profile.available_ram_mb) {
        (Some(total), Some(avail)) => {
            println!("  Memory:            {avail} MiB available / {total} MiB total");
        }
        (Some(total), None) => println!("  Memory:            {total} MiB total"),
        _ => println!("  Memory:            unavailable"),
    }
    if let Some(rss) = profile.process_rss_kb {
        println!("  CLI Process RSS:   {rss} KiB");
    }
    println!("  Recommended Mode:  {}", profile.recommended_mode);
    println!(
        "  Rootless:          {} (euid: {})",
        if profile.security.rootless { "yes" } else { "no (running as root)" },
        profile
            .security
            .effective_uid
            .map_or_else(|| "unknown".to_owned(), |u| u.to_string())
    );
    println!("  OS Capabilities:");
    for (cap, status) in &capabilities.entries {
        let label = match status {
            CapabilityStatus::Supported => "supported".to_owned(),
            CapabilityStatus::Unavailable(reason) => format!("unavailable ({reason})"),
            CapabilityStatus::UnsupportedOnOs => "unsupported".to_owned(),
        };
        println!("    - {:<22} {label}", cap.as_str());
    }

    Ok(())
}

fn cmd_init(
    dir: &Path,
    explicit_name: Option<String>,
    explicit_runtime: Option<String>,
    force: bool,
) -> vorqex_core::Result<()> {
    let canonical = dir.canonicalize().unwrap_or_else(|_| dir.to_path_buf());
    let detected = detect_project_languages(&canonical);

    let project_name = explicit_name.unwrap_or_else(|| {
        canonical
            .file_name()
            .map(|n| sanitize_project_name(&n.to_string_lossy()))
            .filter(|s| !s.is_empty())
            .unwrap_or_else(|| "vorqex-app".to_owned())
    });

    let runtime = explicit_runtime.unwrap_or_else(|| {
        detected
            .first()
            .map_or_else(|| "auto".to_owned(), |d| d.runtime.clone())
    });

    let config = ProjectConfig::new(project_name, runtime);
    let target = dir.join(PROJECT_CONFIG_FILE);
    config.save_to_file(&target, force)?;

    println!("Initialized {} for project '{}'", target.display(), config.name);
    if detected.is_empty() {
        println!("  Runtime: {} (no language markers detected)", config.runtime);
    } else {
        let markers: Vec<String> = detected
            .iter()
            .map(|d| format!("{} ({})", d.runtime, d.marker))
            .collect();
        println!("  Detected: {}", markers.join(", "));
        println!("  Selected Runtime: {}", config.runtime);
    }
    Ok(())
}

fn sanitize_project_name(raw: &str) -> String {
    raw.chars()
        .map(|c| {
            if c.is_ascii_alphanumeric() || c == '-' || c == '_' {
                c.to_ascii_lowercase()
            } else {
                '-'
            }
        })
        .collect::<String>()
        .trim_matches('-')
        .to_owned()
}

fn cmd_info() {
    println!("{PLATFORM_NAME} v{VERSION}");
    println!("{TAGLINE}");
    println!();
    println!("Adaptive Operating Modes:");
    for mode in [
        OperatingMode::Nano,
        OperatingMode::Lite,
        OperatingMode::Standard,
        OperatingMode::Full,
        OperatingMode::Enterprise,
    ] {
        let target = mode
            .target_idle_ram_mb()
            .map_or_else(|| "adaptive".to_owned(), |mb| format!("<{mb} MB idle"));
        println!(
            "  - {:<10} | channel_cap={:<4} | idle_target={}",
            mode.as_str(),
            mode.default_channel_capacity(),
            target
        );
    }
}
