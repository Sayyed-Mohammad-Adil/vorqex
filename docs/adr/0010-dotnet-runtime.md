# ADR-0010: Unified `vorqex-runtime` Ecosystem Crate & .NET Runtime Adapter

- **Status:** Accepted
- **Date:** 2027-01-01
- **Phase:** Phase 9 — .NET Runtime (Milestone 2: Universal Runtime)

## Context

Phases 9 through 12 add language ecosystem runtime adapters (.NET, JVM, Scripting, Additional Runtimes). Creating a separate Cargo crate for every language would cause unnecessary crate fragmentation and slower workspace compilation.

## Decisions

1. **Unified `crates/runtime` (`vorqex-runtime`) Crate**:
   - Houses modular ecosystem adapters (`dotnet`, and subsequently `jvm`, `scripting`, `additional`, `wasm`) implementing `vorqex_runtime_manager::RuntimeAdapter`.
   - Exposes `register_ecosystem_adapters(&RuntimeRegistry)` so `xrun` and `vorqex-agent` register all language runtimes lazily with zero eager probing.

2. **Full .NET Ecosystem Inspection (`vorqex_runtime::dotnet`)**:
   - Detects C# (`.csproj`), F# (`.fsproj`), VB.NET (`.vbproj`), Solution (`.sln`), ASP.NET Core (`Microsoft.NET.Sdk.Web`), and `<TargetFramework>` without external XML dependencies.
   - Supports both lightweight runtime-only execution (`dotnet app.dll`) and SDK execution (`dotnet run --project <file> --configuration Release`), injecting `ASPNETCORE_ENVIRONMENT=Production` for ASP.NET Core apps.

## Consequences

- Zero new external crate dependencies added.
- Clean, non-fragmented crate layout ready for Phases 10–12.
