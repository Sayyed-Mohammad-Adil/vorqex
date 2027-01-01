# AI Coding Agent Instructions — VORQEX

Before writing or modifying any code in this repository:

1. Read `docs/MASTER_SPEC.md` (the authoritative Master Architecture & Development Directive) and `docs/AI_SECURITY_MASTER_SPEC.md` (AI Infrastructure, Model Execution & Enterprise Security Master Specification).
2. Read `docs/ROADMAP.md` to determine the current active phase and completed phases.
3. Inspect the existing workspace (`Cargo.toml`, `crates/`, `binaries/`, `tests/`, `docs/adr/`) before creating or editing files.
4. Never regenerate the whole project or start multiple phases at once. Implement **one phase at a time**, building cleanly on the existing codebase.
5. Follow all 20 development rules in Section 15 of `docs/MASTER_SPEC.md`:
   - Define module interfaces before implementation.
   - Avoid unnecessary dependencies and crate fragmentation.
   - No placeholder implementations claimed as complete.
   - Execute all unit, integration, security, and benchmark tests before marking a phase done.
   - Update `docs/ROADMAP.md`, `Readme.md`, and add an ADR in `docs/adr/` for significant architectural decisions.
   - Provide the Mandatory Phase Completion Report after each phase.
