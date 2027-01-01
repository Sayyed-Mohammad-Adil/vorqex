# ADR-0004: Database Engine Architecture (SQLite Embedded, Optional PostgreSQL & Redis)

- **Status:** Accepted
- **Date:** 2027-01-01
- **Phase:** Phase 3 — Database Engine

## Context

VORQEX requires persistent storage for Users, Permissions, Servers, Applications, Deployments, Runtime Configurations, Audit Records, Historical Metrics, and Cluster Metadata while remaining ultra-lightweight and offline-first:
- Nano mode has no mandatory database server.
- Lite and Standard modes use local SQLite metadata.
- Enterprise mode supports centralized PostgreSQL and optional Redis caching.

## Decisions

1. **Bundled SQLite via `rusqlite` (`crates/database`)**:
   - Uses `rusqlite` with `bundled` and `backup` features so standalone deployments require zero external database daemons across Linux, Windows, macOS, BSD, and Android.
   - Enables `PRAGMA journal_mode = WAL`, `PRAGMA foreign_keys = ON`, and `PRAGMA busy_timeout = 5000` for crash-safe concurrency.
   - Uses SQLite's native online Backup API + `PRAGMA integrity_check` for atomic hot backups and verified recovery.

2. **Schema Versioning & Indexed Migrations**:
   - Stores SQL migration files in `migrations/sqlite/` and tracks applied versions in `schema_migrations` inside transactions.
   - All 9 core entities have explicit primary keys, foreign key constraints, and targeted secondary indexes.

3. **Backend-Agnostic `MetadataStore` & `CacheStore` Traits**:
   - Upper engines interact with `MetadataStore` and `CacheStore` traits rather than SQLite internals, enabling PostgreSQL and Redis adapters to plug in cleanly without changing consumers.
   - Includes a bounded, TTL-aware `BoundedMemoryCache` so caching works offline-first without requiring Redis.

4. **`CoreEngine` Lifecycle Integration**:
   - `DatabaseEngine` implements `vorqex_core::LifecycleComponent` (`start`, `health_check`, `stop`), running migrations on start and verifying database integrity on health checks.

## Consequences

- Zero mandatory external services for Nano, Lite, and Standard modes.
- Parameterized queries enforce SQL-injection safety by construction.
- Nano mode continues to run with zero database overhead when `DatabaseBackend::None` is configured.
