# ADR-0021: XScript Language, Event-Driven Automation Engine & Sandboxed Plugin System (Milestone 6)

- **Status:** Accepted
- **Date:** 2027-01-01
- **Phase:** Phases 26–28 — Scripting, Automation & Plugins

## Context

VORQEX specifies a custom infrastructure automation language (`XScript`), an event-driven/scheduled Automation Engine, and a permission-manifested Plugin System.

## Decisions

1. **Complete Sandboxed `XScript` Implementation (`crates/xscript`)**:
   - Hand-written zero-dependency Lexer, AST, Recursive-Descent Parser, and Sandboxed Interpreter supporting `project "..." { ... }` declarative blocks, `on <event> { ... }` hooks, `let` bindings, `if`/`else`, `while`, `fn` functions, expressions, and infrastructure stdlib actions (`deploy()`, `recover()`, `rollback()`, `scale(n)`, `log(msg)`).
   - Enforces a configurable `max_steps` execution budget to prevent infinite-loop DoS attacks inside untrusted scripts.
2. **Automation Engine & Sandboxed Plugin Registry (`crates/automation`)**:
   - Event-driven triggers, interval schedules, bounded job queue with dead-letter tracking, and a `PluginRegistry` enforcing `SandboxPermission` manifests and optional Ed25519 signature verification before loading any plugin.

## Consequences

- Zero new external crate dependencies added; `unsafe_code = "forbid"`.
- `xrun run <file.xs>` executes real XScript files from the CLI.
- Completes **Milestone 6: Scripting & Automation (Phases 26–28)**.
