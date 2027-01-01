//! `vorqex-agent` — Ultra-lightweight VORQEX Node Agent powered by `CoreEngine`.
//!
//! Configures Tokio worker threads based on the active [`OperatingMode`], uses a single-threaded
//! runtime in Nano mode to minimize idle RAM, initializes the cross-platform [`CoreEngine`],
//! and shuts down cleanly on SIGINT/SIGTERM.

use std::process::ExitCode;
use std::sync::Arc;
use std::time::Instant;

use clap::Parser;
use tokio::runtime::Builder;
use tracing::{error, info, warn};
use vorqex_core::diagnostics::read_self_rss_kb;
use vorqex_core::{
    CoreEngine, LogFormat, OperatingMode, PLATFORM_NAME, SystemProfile, VERSION, VorqexConfig,
    init_tracing,
};
use vorqex_database::{DatabaseConfig, DatabaseEngine};
use vorqex_process_engine::ProcessEngine;
use vorqex_security::{IsolationProfile, SecurityEngine, TlsConfig};

#[derive(Debug, Parser)]
#[command(
    name = "vorqex-agent",
    version = VERSION,
    about = "VORQEX Lightweight Node Agent"
)]
struct AgentArgs {
    /// Operating mode (`auto`, `nano`, `lite`, `standard`, `full`, `enterprise`).
    #[arg(long, default_value = "auto")]
    mode: String,

    /// Override Tokio worker thread count (defaults to mode-appropriate count).
    #[arg(long)]
    workers: Option<usize>,

    /// Log level filter (e.g., error, warn, info, debug).
    #[arg(long, default_value = "info")]
    log_level: String,

    /// Start `CoreEngine`, print startup metrics, shut down cleanly, and exit.
    #[arg(long)]
    once: bool,
}

fn main() -> ExitCode {
    let started = Instant::now();
    let args = AgentArgs::parse();

    if let Err(err) = init_tracing(&args.log_level, LogFormat::Compact) {
        eprintln!("failed to initialize tracing: {err}");
        return ExitCode::FAILURE;
    }

    let profile = SystemProfile::detect();
    let mode = if args.mode.eq_ignore_ascii_case("auto") {
        profile.recommended_mode
    } else {
        match args.mode.parse::<OperatingMode>() {
            Ok(m) => m,
            Err(err) => {
                eprintln!("error: {err}");
                return ExitCode::FAILURE;
            }
        }
    };

    let mut config = VorqexConfig::for_mode(mode);
    config.tokio_workers = args.workers;
    config.log_level.clone_from(&args.log_level);

    if let Err(err) = config.validate() {
        eprintln!("invalid agent configuration: {err}");
        return ExitCode::FAILURE;
    }

    let workers = config.effective_tokio_workers(profile.cpu_cores);

    let runtime = if workers == 1 {
        Builder::new_current_thread().enable_all().build()
    } else {
        Builder::new_multi_thread()
            .worker_threads(workers)
            .enable_all()
            .build()
    };

    let runtime = match runtime {
        Ok(rt) => rt,
        Err(err) => {
            eprintln!("failed to build Tokio runtime: {err}");
            return ExitCode::FAILURE;
        }
    };

    let exit_ok = runtime.block_on(run_agent(config, profile, workers, started, args.once));

    if exit_ok {
        ExitCode::SUCCESS
    } else {
        ExitCode::FAILURE
    }
}

async fn run_agent(
    config: VorqexConfig,
    profile: SystemProfile,
    workers: usize,
    started: Instant,
    once: bool,
) -> bool {
    let db_cfg = DatabaseConfig::for_mode(config.mode, &config.data_dir);
    let db_engine = match DatabaseEngine::new(db_cfg) {
        Ok(db) => Arc::new(db),
        Err(err) => {
            error!(error = %err, "failed to construct DatabaseEngine");
            return false;
        }
    };

    let engine = match CoreEngine::new(config) {
        Ok(e) => e,
        Err(err) => {
            error!(error = %err, "failed to construct CoreEngine");
            return false;
        }
    };

    if let Err(err) = engine
        .register_component(Arc::clone(&db_engine) as Arc<dyn vorqex_core::LifecycleComponent>)
        .await
    {
        error!(error = %err, "failed to register DatabaseEngine");
        return false;
    }

    let sec_engine = match SecurityEngine::new(
        TlsConfig::default(),
        IsolationProfile::strict_rootless(),
        engine.os().capabilities(),
        engine.events().clone(),
        db_engine.store(),
    ) {
        Ok(sec) => Arc::new(sec),
        Err(err) => {
            error!(error = %err, "failed to construct SecurityEngine");
            return false;
        }
    };

    if let Err(err) = engine.register_component(sec_engine).await {
        error!(error = %err, "failed to register SecurityEngine");
        return false;
    }

    let proc_engine = Arc::new(ProcessEngine::for_mode(
        engine.config().mode,
        engine.os().capabilities(),
        engine.events().clone(),
    ));
    if let Err(err) = engine.register_component(proc_engine).await {
        error!(error = %err, "failed to register ProcessEngine");
        return false;
    }

    if let Err(err) = engine.start().await {
        error!(error = %err, "failed to start CoreEngine");
        return false;
    }

    let startup_ms = started.elapsed().as_secs_f64() * 1000.0;
    let rss_kb = read_self_rss_kb().unwrap_or(0);

    if !profile.security.rootless {
        warn!("agent is running as root; rootless execution is recommended by default");
    }

    info!(
        platform = PLATFORM_NAME,
        version = VERSION,
        mode = %engine.config().mode,
        os_adapter = engine.os().adapter_name(),
        tokio_workers = workers,
        channel_capacity = engine.config().channel_capacity,
        rootless = profile.security.rootless,
        startup_ms = format_args!("{startup_ms:.2}"),
        rss_kb = rss_kb,
        "vorqex-agent CoreEngine started"
    );

    if once {
        println!(
            "mode={} os_adapter={} workers={} startup_ms={startup_ms:.2} rss_kb={rss_kb}",
            engine.config().mode,
            engine.os().adapter_name(),
            workers
        );
        return engine.shutdown().await.is_ok();
    }

    wait_for_shutdown().await;
    info!("shutdown signal received; stopping CoreEngine gracefully");
    if let Err(err) = engine.shutdown().await {
        error!(error = %err, "CoreEngine shutdown encountered errors");
        return false;
    }
    true
}

async fn wait_for_shutdown() {
    #[cfg(unix)]
    {
        use tokio::signal::unix::{SignalKind, signal};
        let mut sigterm = signal(SignalKind::terminate()).ok();
        tokio::select! {
            _ = tokio::signal::ctrl_c() => {}
            () = async {
                if let Some(ref mut s) = sigterm {
                    s.recv().await;
                } else {
                    std::future::pending::<()>().await;
                }
            } => {}
        }
    }
    #[cfg(not(unix))]
    {
        let _ = tokio::signal::ctrl_c().await;
    }
}
