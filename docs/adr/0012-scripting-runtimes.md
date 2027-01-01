# ADR-0012: Scripting Ecosystem Runtime Adapters (JS/TS, Python, PHP, Ruby, Lua, Perl, R, Julia, Haskell, OCaml)

- **Status:** Accepted
- **Date:** 2027-01-01
- **Phase:** Phase 11 — Scripting Runtimes (Milestone 2: Universal Runtime)

## Context

VORQEX must support all 11 scripting ecosystems defined in Section 3 of `docs/MASTER_SPEC.md` (JavaScript/TypeScript via Node.js/Deno/Bun, Python via CPython/PyPy, PHP, Ruby, Lua, Perl, R, Julia, Haskell, OCaml) without duplicating adapter boilerplate or eagerly probing the host on startup.

## Decisions

1. **Data-Driven `ScriptingRuntimeAdapter` (`vorqex_runtime::scripting`)**:
   - Models all 12 scripting runtimes (`nodejs`, `deno`, `bun`, `python`, `php`, `ruby`, `lua`, `perl`, `r`, `julia`, `haskell`, `ocaml`) through a clean `ScriptingSpec` + `ScriptingRuntimeAdapter` implementing `vorqex_runtime_manager::RuntimeAdapter`.
   - Registers lazily in `register_ecosystem_adapters(&RuntimeRegistry)` with zero startup overhead.

2. **Ecosystem-Aware Entrypoint & Environment Resolution**:
   - **Python**: Automatically prefers project-local `.venv` (`bin/python` or `Scripts/python.exe`) when present before falling back to `python3`/`python`/`pypy3` on `PATH`, and sets `PYTHONUNBUFFERED=1` for real-time log streaming.
   - **Node.js**: Inspects `package.json` `"main"` field when no explicit entrypoint is provided.
   - **Deno & Bun**: Automatically prepends `run` subcommand for script execution.

## Consequences

- Zero new external crate dependencies added.
- Full coverage of all 11 scripting ecosystems with live `xrun runtime list` detection and real supervised execution via `RuntimeManager` -> `ProcessEngine`.
