//! `vorqex-agent` — Ultra-lightweight VORQEX Node Agent bootstrap.
//!
//! Configures Tokio worker threads based on the active [`OperatingMode`], uses a single-threaded
//! runtime in Nano mode to minimize idle RAM, and shuts down cleanly on SIGINT/SIGTERM.

use std::process::ExitCode;
use std::time::Instant;

use clap::Parser;
use tokio::runtime::Builder;
use tracing::{info, warn};
use vorqex_core::diagnostics::read_self_rss_kb;
use vorqex_core::{
    LogFormat, OperatingMode, PLATFORM_NAME, SystemProfile, VERSION, VorqexConfig, init_tracing,
};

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

    /// Print startup metrics and exit immediately (useful for benchmarks and health probes).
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

    runtime.block_on(async move {
        let startup_ms = started.elapsed().as_secs_f64() * 1000.0;
        let rss_kb = read_self_rss_kb().unwrap_or(0);

        if !profile.security.rootless {
            warn!("agent is running as root; rootless execution is recommended by default");
        }

        info!(
            platform = PLATFORM_NAME,
            version = VERSION,
            mode = %config.mode,
            tokio_workers = workers,
            channel_capacity = config.channel_capacity,
            rootless = profile.security.rootless,
            startup_ms = format_args!("{startup_ms:.2}"),
            rss_kb = rss_kb,
            "vorqex-agent started"
        );

        if args.once {
            println!(
                "mode={} workers={} startup_ms={startup_ms:.2} rss_kb={rss_kb}",
                config.mode, workers
            );
            return;
        }

        wait_for_shutdown().await;
        info!("shutdown signal received; stopping vorqex-agent gracefully");
    });

    ExitCode::SUCCESS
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
