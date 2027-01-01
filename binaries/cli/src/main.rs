//! `xrun` — Unified CLI for the VORQEX Universal Runtime & Infrastructure Platform.

use std::path::{Path, PathBuf};
use std::process::ExitCode;
use std::sync::Arc;
use std::time::{SystemTime, UNIX_EPOCH};

use clap::{Parser, Subcommand};
use vorqex_ai_engine::{
    AiHardwareProfile, BackendRegistry, Quantization, estimate_model_resources,
};
use vorqex_build_engine::plan_build;
use vorqex_compatibility::{import_kubernetes_json, migrate_pm2_ecosystem, parse_dockerfile};
use vorqex_core::config::PROJECT_CONFIG_FILE;
use vorqex_core::diagnostics::detect_project_languages;
use vorqex_core::{
    CapabilityStatus, LogFormat, OperatingMode, PLATFORM_NAME, ProjectConfig, SystemProfile,
    TAGLINE, VERSION, current_os_adapter, init_tracing,
};
use vorqex_database::{ApplicationRecord, DeploymentRecord, MetadataStore, SqliteStore};
use vorqex_resource_manager::ResourceOptimizationEngine;
use vorqex_runtime::register_ecosystem_adapters;
use vorqex_runtime_manager::{NativeBinaryAdapter, RuntimeAvailability, RuntimeRegistry};
use vorqex_toolchain_manager::register_native_adapters;

const DEFAULT_DATA_DIR: &str = ".vorqex";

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

    /// Directory for local SQLite metadata store.
    #[arg(long, default_value = DEFAULT_DATA_DIR, global = true)]
    db: PathBuf,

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
    /// Initialize a `vorqex.toml` project configuration with automatic runtime detection.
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
        /// Overwrite an existing `vorqex.toml` file.
        #[arg(long)]
        force: bool,
    },
    /// Auto-detect, plan, and register an application deployment.
    Deploy {
        /// Target project directory (defaults to current working directory).
        #[arg(default_value = ".")]
        path: PathBuf,
        /// Desired instance count.
        #[arg(long, default_value_t = 1)]
        instances: u32,
        /// Deployment release version tag.
        #[arg(long, default_value = "v1")]
        version: String,
    },
    /// List registered applications from local metadata store.
    List {
        /// Output as machine-readable JSON.
        #[arg(long)]
        json: bool,
    },
    /// Show status and deployment revisions for an application.
    Status {
        /// Application name.
        app: String,
    },
    /// Scale desired instance count for an application.
    Scale {
        /// Application name.
        app: String,
        /// Desired instance count.
        instances: u32,
    },
    /// Record a restart deployment event for an application.
    Restart {
        /// Application name.
        app: String,
    },
    /// Scale an application to 0 instances (stopped state).
    Stop {
        /// Application name.
        app: String,
    },
    /// Delete an application from local metadata.
    Delete {
        /// Application name.
        app: String,
    },
    /// Display recent audit and deployment log entries for an application.
    Logs {
        /// Application name.
        app: String,
        /// Maximum number of log entries to show.
        #[arg(long, default_value_t = 20)]
        limit: usize,
    },
    /// Display a live host resource and application monitoring snapshot.
    Monitor,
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
    /// Migrate external PM2, Dockerfile, or Kubernetes manifests to VORQEX plans.
    Migrate {
        #[command(subcommand)]
        source: MigrateCommands,
    },
    /// List registered cluster servers.
    Servers,
    /// Inspect cluster status and registered nodes.
    Cluster {
        #[command(subcommand)]
        action: ClusterCommands,
    },
    /// Check platform version and update instructions.
    Update,
    /// Manage AI hardware detection, inference backends, and model resource estimates.
    Ai {
        #[command(subcommand)]
        action: AiCommands,
    },
    /// Run a live resource optimization, pressure, memory-budget, and power analysis pass.
    Optimize {
        /// Output optimization report as machine-readable JSON.
        #[arg(long)]
        json: bool,
    },
}

#[derive(Debug, Subcommand)]
enum AiCommands {
    /// Detect host CPU/ISA/RAM/GPU accelerators and recommended AI execution mode.
    Hardware {
        /// Output as machine-readable JSON.
        #[arg(long)]
        json: bool,
    },
    /// List registered AI inference backends and lazy availability.
    Backends,
    /// Estimate disk, RAM, and VRAM requirements for a model before downloading.
    Estimate {
        /// Model parameter count in billions (e.g., 3.0, 7.0, 70.0).
        params_b: f64,
        /// Context length in tokens.
        #[arg(long, default_value_t = 4096)]
        context: u32,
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
        /// Runtime ID (e.g., `native`, `rust`, `python`).
        id: String,
    },
}

#[derive(Debug, Subcommand)]
enum MigrateCommands {
    /// Import a PM2 `ecosystem.config.json` file.
    Pm2 {
        /// Path to PM2 JSON file.
        path: PathBuf,
    },
    /// Parse a Docker/Podman `Dockerfile` into a rootless VORQEX plan.
    Dockerfile {
        /// Path to Dockerfile.
        path: PathBuf,
    },
    /// Import a Kubernetes Deployment JSON manifest.
    K8s {
        /// Path to Kubernetes JSON file.
        path: PathBuf,
    },
}

#[derive(Debug, Subcommand)]
enum ClusterCommands {
    /// Show cluster node count and status.
    Status,
}

fn main() -> ExitCode {
    let cli = Cli::parse();
    let _ = init_tracing(&cli.log_level, LogFormat::Compact);

    match run(cli.command, &cli.db) {
        Ok(()) => ExitCode::SUCCESS,
        Err(err) => {
            eprintln!("error: {err}");
            ExitCode::FAILURE
        }
    }
}

fn run(command: Commands, db_path: &Path) -> vorqex_core::Result<()> {
    match command {
        Commands::Doctor { json } => cmd_doctor(json),
        Commands::Init {
            path,
            name,
            runtime,
            force,
        } => cmd_init(&path, name, runtime, force),
        Commands::Deploy {
            path,
            instances,
            version,
        } => cmd_deploy(&path, instances, &version, db_path),
        Commands::List { json } => cmd_list(db_path, json),
        Commands::Status { app } => cmd_status(&app, db_path),
        Commands::Scale { app, instances } => cmd_scale(&app, instances, db_path),
        Commands::Restart { app } => cmd_restart(&app, db_path),
        Commands::Stop { app } => cmd_scale(&app, 0, db_path),
        Commands::Delete { app } => cmd_delete(&app, db_path),
        Commands::Logs { app, limit } => cmd_logs(&app, limit, db_path),
        Commands::Monitor => {
            cmd_monitor(db_path);
            Ok(())
        }
        Commands::Info => {
            cmd_info();
            Ok(())
        }
        Commands::Runtime { action } => cmd_runtime(action),
        Commands::Run { script, json } => cmd_run_xscript(&script, json),
        Commands::Migrate { source } => cmd_migrate(source),
        Commands::Servers | Commands::Cluster { action: ClusterCommands::Status } => {
            cmd_servers(db_path)
        }
        Commands::Update => {
            println!("{PLATFORM_NAME} v{VERSION} — up to date (offline-first local build).");
            Ok(())
        }
        Commands::Ai { action } => cmd_ai(&action),
        Commands::Optimize { json } => cmd_optimize(json),
    }
}

fn cmd_optimize(json: bool) -> vorqex_core::Result<()> {
    let profile = SystemProfile::detect();
    let mut engine = ResourceOptimizationEngine::for_mode(profile.recommended_mode);
    let report = engine.run_pass();

    if json {
        let out = serde_json::to_string_pretty(&report)
            .map_err(|e| vorqex_core::VorqexError::Init(e.to_string()))?;
        println!("{out}");
        return Ok(());
    }

    println!("{PLATFORM_NAME} v{VERSION} — Resource Optimization Report");
    println!("  Operating Mode:       {}", report.operating_mode);
    println!(
        "  Memory Budget:        soft={} MiB / hard={} MiB",
        report.memory_budget.soft_limit_kb / 1024,
        report.memory_budget.hard_limit_kb / 1024
    );
    println!(
        "  Host Memory Used:     {:.1}% (pressure={:?})",
        report.telemetry.pressure.memory_used_pct, report.telemetry.pressure.level
    );
    if let Some(psi) = report.telemetry.pressure.psi_memory_avg10 {
        println!("  Linux PSI Mem avg10:  {psi:.2}%");
    }
    if let Some(fds) = report.telemetry.open_fds {
        println!("  Open FDs:             {fds}");
    }
    if let Some(load) = report.telemetry.load_avg_1m {
        println!("  1m Load Average:      {load:.2}");
    }
    println!(
        "  Power Profile:        {:?} (source={:?}, poll={}ms, workers={})",
        report.power.profile,
        report.power.source,
        report.power.monitor_interval_ms,
        report.recommended_tokio_workers
    );
    println!("  Advisories:");
    for note in &report.advisories {
        println!("    - {note}");
    }
    Ok(())
}

fn cmd_ai(action: &AiCommands) -> vorqex_core::Result<()> {
    match *action {
        AiCommands::Hardware { json } => {
            let hw = AiHardwareProfile::detect();
            if json {
                let out = serde_json::to_string_pretty(&hw)
                    .map_err(|e| vorqex_core::VorqexError::Init(e.to_string()))?;
                println!("{out}");
            } else {
                println!("{PLATFORM_NAME} AI Hardware Profile");
                println!("  OS / Arch:         {}/{}", hw.os, hw.arch);
                println!("  CPU Cores:         {}", hw.cpu_cores);
                println!("  CPU ISA Flags:     {:?}", hw.cpu_isa_flags);
                println!(
                    "  Memory:            {} MiB avail / {} MiB total",
                    hw.available_ram_mb, hw.total_ram_mb
                );
                println!("  Recommended Mode:  {:?}", hw.recommended_mode);
                println!("  Accelerators:");
                for acc in &hw.accelerators {
                    println!("    - {:?}: {}", acc.vendor, acc.name);
                }
            }
            Ok(())
        }
        AiCommands::Backends => {
            let reg = BackendRegistry::with_builtin_adapters();
            let items = reg
                .list()
                .map_err(|e| vorqex_core::VorqexError::Init(e.to_string()))?;
            println!("{PLATFORM_NAME} AI Inference Backends");
            for (caps, avail) in items {
                println!(
                    "  - {:<18} {:<26} available={} cloud={}",
                    caps.id, caps.display_name, avail, caps.is_remote_cloud
                );
            }
            Ok(())
        }
        AiCommands::Estimate { params_b, context } => {
            let hw = AiHardwareProfile::detect();
            let est = estimate_model_resources(params_b, Quantization::Q4, context, &hw);
            println!(
                "Estimate (Q4, {params_b}B params, ctx={context}): disk~{} MiB, ram~{} MiB, vram~{} MiB, fits={}",
                est.estimated_disk_mb, est.estimated_ram_mb, est.estimated_vram_mb, est.fits_hardware
            );
            println!("  Advisory: {}", est.advisory);
            Ok(())
        }
    }
}

fn open_store(data_dir: &Path) -> vorqex_core::Result<SqliteStore> {
    SqliteStore::open(&data_dir.join("vorqex.db"))
        .map_err(|e| vorqex_core::VorqexError::Init(e.to_string()))
}

fn now_ms() -> i64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |d| i64::try_from(d.as_millis()).unwrap_or(i64::MAX))
}

fn cmd_deploy(
    dir: &Path,
    instances: u32,
    version: &str,
    db_path: &Path,
) -> vorqex_core::Result<()> {
    let canonical = dir.canonicalize().unwrap_or_else(|_| dir.to_path_buf());
    let detected = detect_project_languages(&canonical);
    let project_name = canonical
        .file_name()
        .map(|n| sanitize_project_name(&n.to_string_lossy()))
        .filter(|s| !s.is_empty())
        .unwrap_or_else(|| "vorqex-app".to_owned());
    let runtime = detected
        .first()
        .map_or_else(|| "auto".to_owned(), |d| d.runtime.clone());

    let plan = plan_build(&canonical, true).ok();

    let store = open_store(db_path)?;
    let app_id = format!("app-{project_name}");
    let app_rec = ApplicationRecord {
        id: app_id.clone(),
        name: project_name.clone(),
        runtime: runtime.clone(),
        desired_instances: instances,
        config_json: serde_json::json!({
            "project_dir": canonical,
            "build_ecosystem": plan.as_ref().map(|p| format!("{:?}", p.ecosystem)),
        })
        .to_string(),
        created_at_ms: now_ms(),
    };
    store
        .upsert_application(&app_rec)
        .map_err(|e| vorqex_core::VorqexError::Init(e.to_string()))?;

    let dep = DeploymentRecord {
        id: format!("dep-{project_name}-{}", now_ms()),
        application_id: app_id,
        server_id: None,
        version: version.to_owned(),
        status: "active".to_owned(),
        deployed_at_ms: now_ms(),
    };
    store
        .record_deployment(&dep)
        .map_err(|e| vorqex_core::VorqexError::Init(e.to_string()))?;

    println!(
        "Deployed '{project_name}' (runtime={runtime}, instances={instances}, version={version})"
    );
    if let Some(p) = plan {
        println!(
            "  Build Plan: {:?} ({} build step(s))",
            p.ecosystem,
            p.build_steps.len()
        );
    }
    Ok(())
}

fn cmd_list(db_path: &Path, json: bool) -> vorqex_core::Result<()> {
    let store = open_store(db_path)?;
    let apps = store
        .list_applications()
        .map_err(|e| vorqex_core::VorqexError::Init(e.to_string()))?;
    if json {
        let encoded = serde_json::to_string_pretty(&apps)
            .map_err(|e| vorqex_core::VorqexError::Init(e.to_string()))?;
        println!("{encoded}");
        return Ok(());
    }
    if apps.is_empty() {
        println!("No applications registered.");
        return Ok(());
    }
    println!("{PLATFORM_NAME} — Applications");
    for app in apps {
        println!(
            "  - {:<20} runtime={:<10} instances={}",
            app.name, app.runtime, app.desired_instances
        );
    }
    Ok(())
}

fn cmd_status(name: &str, db_path: &Path) -> vorqex_core::Result<()> {
    let store = open_store(db_path)?;
    let app = store
        .get_application_by_name(name)
        .map_err(|e| vorqex_core::VorqexError::Init(e.to_string()))?
        .ok_or_else(|| vorqex_core::VorqexError::Init(format!("application '{name}' not found")))?;
    let deps = store
        .list_deployments(&app.id, 10)
        .map_err(|e| vorqex_core::VorqexError::Init(e.to_string()))?;
    println!("Application: {}", app.name);
    println!("  ID:        {}", app.id);
    println!("  Runtime:   {}", app.runtime);
    println!("  Instances: {}", app.desired_instances);
    println!("  Revisions: {}", deps.len());
    for d in deps.iter().take(5) {
        println!("    - {} [{}] version={}", d.id, d.status, d.version);
    }
    Ok(())
}

fn cmd_scale(name: &str, instances: u32, db_path: &Path) -> vorqex_core::Result<()> {
    let store = open_store(db_path)?;
    let mut app = store
        .get_application_by_name(name)
        .map_err(|e| vorqex_core::VorqexError::Init(e.to_string()))?
        .ok_or_else(|| vorqex_core::VorqexError::Init(format!("application '{name}' not found")))?;
    app.desired_instances = instances;
    store
        .upsert_application(&app)
        .map_err(|e| vorqex_core::VorqexError::Init(e.to_string()))?;
    println!("Scaled '{name}' to {instances} instance(s).");
    Ok(())
}

fn cmd_restart(name: &str, db_path: &Path) -> vorqex_core::Result<()> {
    let store = open_store(db_path)?;
    let app = store
        .get_application_by_name(name)
        .map_err(|e| vorqex_core::VorqexError::Init(e.to_string()))?
        .ok_or_else(|| vorqex_core::VorqexError::Init(format!("application '{name}' not found")))?;
    let dep = DeploymentRecord {
        id: format!("restart-{name}-{}", now_ms()),
        application_id: app.id,
        server_id: None,
        version: "restart".to_owned(),
        status: "active".to_owned(),
        deployed_at_ms: now_ms(),
    };
    store
        .record_deployment(&dep)
        .map_err(|e| vorqex_core::VorqexError::Init(e.to_string()))?;
    println!("Restarted '{name}'.");
    Ok(())
}

fn cmd_delete(name: &str, db_path: &Path) -> vorqex_core::Result<()> {
    let store = open_store(db_path)?;
    let mut app = store
        .get_application_by_name(name)
        .map_err(|e| vorqex_core::VorqexError::Init(e.to_string()))?
        .ok_or_else(|| vorqex_core::VorqexError::Init(format!("application '{name}' not found")))?;
    app.desired_instances = 0;
    store
        .upsert_application(&app)
        .map_err(|e| vorqex_core::VorqexError::Init(e.to_string()))?;
    let dep = DeploymentRecord {
        id: format!("delete-{name}-{}", now_ms()),
        application_id: app.id,
        server_id: None,
        version: "deleted".to_owned(),
        status: "deleted".to_owned(),
        deployed_at_ms: now_ms(),
    };
    store
        .record_deployment(&dep)
        .map_err(|e| vorqex_core::VorqexError::Init(e.to_string()))?;
    println!("Marked application '{name}' as deleted (instances=0).");
    Ok(())
}

fn cmd_logs(name: &str, limit: usize, db_path: &Path) -> vorqex_core::Result<()> {
    let store = open_store(db_path)?;
    let records = store
        .list_recent_audits(limit)
        .map_err(|e| vorqex_core::VorqexError::Init(e.to_string()))?;
    let matched: Vec<_> = records
        .into_iter()
        .filter(|r| r.target.contains(name) || r.details_json.contains(name))
        .collect();
    if matched.is_empty() {
        println!("No recent audit logs found for '{name}'.");
    } else {
        for r in matched {
            println!(
                "[{}] actor={} action={} target={} outcome={}",
                r.timestamp_ms, r.actor, r.action, r.target, r.outcome
            );
        }
    }
    Ok(())
}

fn cmd_monitor(db_path: &Path) {
    let profile = SystemProfile::detect();
    let app_count = open_store(db_path)
        .and_then(|s| {
            s.list_applications()
                .map_err(|e| vorqex_core::VorqexError::Init(e.to_string()))
        })
        .map_or(0, |a| a.len());
    println!("{PLATFORM_NAME} v{VERSION} — Live Monitor Snapshot");
    println!("  OS/Arch:      {}/{}", profile.os, profile.arch);
    println!("  CPU Cores:    {}", profile.cpu_cores);
    println!(
        "  Memory (MiB): {:?} avail / {:?} total",
        profile.available_ram_mb, profile.total_ram_mb
    );
    println!("  Mode:         {}", profile.recommended_mode);
    println!("  Applications: {app_count}");
}

fn cmd_servers(db_path: &Path) -> vorqex_core::Result<()> {
    let store = open_store(db_path)?;
    let servers = store
        .list_servers()
        .map_err(|e| vorqex_core::VorqexError::Init(e.to_string()))?;
    println!("{PLATFORM_NAME} Cluster — {} registered server(s)", servers.len());
    for s in servers {
        println!(
            "  - {} ({}/{}) mode={} status={}",
            s.hostname, s.os_family, s.cpu_arch, s.operating_mode, s.status
        );
    }
    Ok(())
}

fn cmd_migrate(source: MigrateCommands) -> vorqex_core::Result<()> {
    match source {
        MigrateCommands::Pm2 { path } => {
            let content = std::fs::read_to_string(&path)
                .map_err(|e| vorqex_core::VorqexError::io(&path, e))?;
            let plans = migrate_pm2_ecosystem(&content)
                .map_err(|e| vorqex_core::VorqexError::Init(e.to_string()))?;
            let out = serde_json::to_string_pretty(&plans)
                .map_err(|e| vorqex_core::VorqexError::Init(e.to_string()))?;
            println!("{out}");
        }
        MigrateCommands::Dockerfile { path } => {
            let content = std::fs::read_to_string(&path)
                .map_err(|e| vorqex_core::VorqexError::io(&path, e))?;
            let plan = parse_dockerfile(&content)
                .map_err(|e| vorqex_core::VorqexError::Init(e.to_string()))?;
            let out = serde_json::to_string_pretty(&plan)
                .map_err(|e| vorqex_core::VorqexError::Init(e.to_string()))?;
            println!("{out}");
        }
        MigrateCommands::K8s { path } => {
            let content = std::fs::read_to_string(&path)
                .map_err(|e| vorqex_core::VorqexError::io(&path, e))?;
            let plan = import_kubernetes_json(&content)
                .map_err(|e| vorqex_core::VorqexError::Init(e.to_string()))?;
            let out = serde_json::to_string_pretty(&plan)
                .map_err(|e| vorqex_core::VorqexError::Init(e.to_string()))?;
            println!("{out}");
        }
    }
    Ok(())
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
