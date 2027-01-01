# VORQEX Release & Operations Guide

## Release Binaries
Build all optimized release binaries (`xrun`, `vorqex-agent`, `vorqex-control-plane`):

```bash
cargo build --release --workspace
```

## Verification Checklist
1. `cargo test --workspace` — all unit, integration, and security isolation tests pass.
2. `cargo clippy --workspace --all-targets -- -D warnings` — zero warnings under pedantic lints and `unsafe_code = "forbid"`.
3. `./benchmarks/phase1_baseline.sh` — verifies binary sizes, Nano startup latency (< 1,000 ms), Nano idle RSS (< 30 MB), and Lite idle RSS (< 60 MB).
4. Cross-OS CI (`.github/workflows/ci.yml`) green on Linux, Windows, and macOS.

## Independent Web Dashboard
The Web Dashboard in `dashboard/` is completely decoupled from the core agent and control plane:

```bash
cd dashboard
npm install
npm run build
```

Point the dashboard at `vorqex-control-plane` (default `http://127.0.0.1:7443`) using `VITE_VORQEX_API_URL`.
