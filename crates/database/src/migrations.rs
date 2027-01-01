//! Ordered SQL schema migrations and version tracking.

/// A single versioned SQL migration.
#[derive(Debug, Clone, Copy)]
pub struct Migration {
    /// Monotonically increasing schema version number.
    pub version: u32,
    /// Short human-readable migration identifier.
    pub name: &'static str,
    /// SQL statements executed inside a transaction.
    pub sql: &'static str,
}

/// All SQLite migrations embedded in version order.
pub const SQLITE_MIGRATIONS: &[Migration] = &[Migration {
    version: 1,
    name: "initial_schema",
    sql: include_str!("../../../migrations/sqlite/0001_initial_schema.sql"),
}];

/// Latest schema version supported by this build.
pub const LATEST_SCHEMA_VERSION: u32 = 1;
