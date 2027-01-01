#!/usr/bin/env bash
set -euo pipefail

# Phase 1 Baseline Benchmark: Binary Size, Startup Latency, and Idle RSS
ROOT_DIR="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"
AGENT_BIN="${ROOT_DIR}/target/release/vorqex-agent"
CLI_BIN="${ROOT_DIR}/target/release/xrun"

if [[ ! -x "${AGENT_BIN}" || ! -x "${CLI_BIN}" ]]; then
  echo "Release binaries not found. Run: cargo build --release" >&2
  exit 1
fi

echo "=== VORQEX Phase 1 Baseline Measurements ==="
echo "Binary Sizes:"
ls -lh "${CLI_BIN}" "${AGENT_BIN}" | awk '{print "  " $9 ": " $5}'

echo ""
echo "Nano Mode (--once):"
"${AGENT_BIN}" --mode nano --log-level error --once

echo ""
echo "Lite Mode (--once):"
"${AGENT_BIN}" --mode lite --log-level error --once

echo ""
echo "xrun doctor:"
"${CLI_BIN}" doctor
