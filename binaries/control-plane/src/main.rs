//! `vorqex-control-plane` — Lightweight HTTP/JSON REST Control Plane API for VORQEX.
//!
//! Serves live platform diagnostics, registered runtimes, deployed applications,
//! cluster node topology, and security posture to the `xrun` CLI and Web Dashboard
//! without adding heavy web-framework overhead.

use std::net::SocketAddr;
use std::path::PathBuf;
use std::process::ExitCode;
use std::sync::Arc;

use clap::Parser;
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::net::TcpListener;
use vorqex_ai_engine::{AiHardwareProfile, BackendRegistry};
use vorqex_core::{LogFormat, OperatingMode, PLATFORM_NAME, SystemProfile, VERSION, init_tracing};
use vorqex_database::{MetadataStore, SqliteStore};
use vorqex_orchestration::NodeRegistry;
use vorqex_resource_manager::ResourceOptimizationEngine;
use vorqex_runtime::register_ecosystem_adapters;
use vorqex_runtime_manager::{NativeBinaryAdapter, RuntimeRegistry};
use vorqex_toolchain_manager::register_native_adapters;

#[derive(Debug, Parser)]
#[command(
    name = "vorqex-control-plane",
    version = VERSION,
    about = "VORQEX Control Plane HTTP/JSON API Server"
)]
struct Args {
    /// Listen address (e.g., 127.0.0.1:7443).
    #[arg(long, default_value = "127.0.0.1:7443")]
    bind: SocketAddr,

    /// Operating mode.
    #[arg(long, default_value = "lite")]
    mode: String,

    /// Data directory for SQLite database.
    #[arg(long, default_value = ".vorqex")]
    data_dir: PathBuf,

    /// Initialize and exit immediately (smoke test mode).
    #[arg(long)]
    once: bool,
}

fn main() -> ExitCode {
    let args = Args::parse();
    let _ = init_tracing("info", LogFormat::Compact);

    let mode: OperatingMode = match args.mode.parse() {
        Ok(m) => m,
        Err(e) => {
            eprintln!("error: {e}");
            return ExitCode::FAILURE;
        }
    };

    let rt = match tokio::runtime::Builder::new_multi_thread()
        .worker_threads(2)
        .enable_all()
        .build()
    {
        Ok(rt) => rt,
        Err(e) => {
            eprintln!("error: failed to start runtime: {e}");
            return ExitCode::FAILURE;
        }
    };

    match rt.block_on(run_server(args, mode)) {
        Ok(()) => ExitCode::SUCCESS,
        Err(e) => {
            eprintln!("error: {e}");
            ExitCode::FAILURE
        }
    }
}

async fn run_server(args: Args, mode: OperatingMode) -> std::result::Result<(), String> {
    let db = Arc::new(
        SqliteStore::open(&args.data_dir.join("vorqex.db"))
            .map_err(|e| format!("database open failed: {e}"))?,
    );
    let runtimes = Arc::new(RuntimeRegistry::new());
    let _ = runtimes.register(Arc::new(NativeBinaryAdapter::new()));
    register_native_adapters(&runtimes);
    register_ecosystem_adapters(&runtimes);

    let nodes = Arc::new(NodeRegistry::new());
    let listener = TcpListener::bind(args.bind)
        .await
        .map_err(|e| format!("bind {} failed: {e}", args.bind))?;
    let local_addr = listener
        .local_addr()
        .map_err(|e| format!("local_addr failed: {e}"))?;

    println!(
        "vorqex-control-plane v{VERSION} listening on http://{local_addr} (mode={})",
        mode.as_str()
    );

    if args.once {
        return Ok(());
    }

    loop {
        tokio::select! {
            _ = tokio::signal::ctrl_c() => {
                tracing::info!("vorqex-control-plane shutting down gracefully");
                break;
            }
            accept = listener.accept() => {
                let Ok((mut stream, _peer)) = accept else {
                    continue;
                };
                let db_ref = Arc::clone(&db);
                let rt_ref = Arc::clone(&runtimes);
                let nodes_ref = Arc::clone(&nodes);
                tokio::spawn(async move {
                    let mut buf = [0u8; 4096];
                    let Ok(n) = stream.read(&mut buf).await else {
                        return;
                    };
                    if n == 0 {
                        return;
                    }
                    let req = String::from_utf8_lossy(&buf[..n]);
                    let first_line = req.lines().next().unwrap_or("");
                    let mut parts = first_line.split_whitespace();
                    let method = parts.next().unwrap_or("GET");
                    let path = parts.next().unwrap_or("/");

                    let (status, body) = handle_route(method, path, mode, &db_ref, &rt_ref, &nodes_ref);
                    let response = format!(
                        "HTTP/1.1 {status}\r\n\
                         Content-Type: application/json\r\n\
                         Access-Control-Allow-Origin: *\r\n\
                         Access-Control-Allow-Methods: GET, POST, OPTIONS\r\n\
                         Access-Control-Allow-Headers: Authorization, Content-Type\r\n\
                         Content-Length: {}\r\n\
                         Connection: close\r\n\r\n\
                         {body}",
                        body.len()
                    );
                    let _ = stream.write_all(response.as_bytes()).await;
                });
            }
        }
    }

    Ok(())
}

fn handle_route(
    method: &str,
    path: &str,
    mode: OperatingMode,
    db: &SqliteStore,
    runtimes: &RuntimeRegistry,
    nodes: &NodeRegistry,
) -> (&'static str, String) {
    if method == "OPTIONS" {
        return ("204 No Content", String::new());
    }

    match (method, path) {
        ("GET", "/health") => (
            "200 OK",
            serde_json::json!({
                "status": "ok",
                "platform": PLATFORM_NAME,
                "version": VERSION,
                "mode": mode.as_str(),
            })
            .to_string(),
        ),
        ("GET", "/api/v1/system") => {
            let profile = SystemProfile::detect();
            (
                "200 OK",
                serde_json::to_string(&profile).unwrap_or_else(|_| "{}".to_owned()),
            )
        }
        ("GET", "/api/v1/runtimes") => {
            let list = runtimes.list(false).unwrap_or_default();
            (
                "200 OK",
                serde_json::to_string(&list).unwrap_or_else(|_| "[]".to_owned()),
            )
        }
        ("GET", "/api/v1/apps") => {
            let apps = db.list_applications().unwrap_or_default();
            (
                "200 OK",
                serde_json::to_string(&apps).unwrap_or_else(|_| "[]".to_owned()),
            )
        }
        ("GET", "/api/v1/cluster/status") => {
            let list = nodes.list().unwrap_or_default();
            (
                "200 OK",
                serde_json::json!({
                    "nodes": list,
                    "node_count": list.len(),
                })
                .to_string(),
            )
        }
        ("GET", "/api/v1/ai/hardware") => {
            let hw = AiHardwareProfile::detect();
            (
                "200 OK",
                serde_json::to_string(&hw).unwrap_or_else(|_| "{}".to_owned()),
            )
        }
        ("GET", "/api/v1/ai/backends") => {
            let reg = BackendRegistry::with_builtin_adapters();
            let list = reg.list().unwrap_or_default();
            (
                "200 OK",
                serde_json::to_string(&list).unwrap_or_else(|_| "[]".to_owned()),
            )
        }
        ("GET", "/api/v1/optimize") => {
            let mut opt = ResourceOptimizationEngine::for_mode(mode);
            let report = opt.run_pass();
            (
                "200 OK",
                serde_json::to_string(&report).unwrap_or_else(|_| "{}".to_owned()),
            )
        }
        _ => (
            "404 Not Found",
            serde_json::json!({ "error": "route not found", "path": path }).to_string(),
        ),
    }
}
