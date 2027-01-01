//! Validated TOML configuration for the VORQEX platform and user projects (`vorqex.toml`).

use std::fs;
use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};

use crate::error::{Result, VorqexError};
use crate::mode::OperatingMode;

/// Default filename for project-level VORQEX configuration.
pub const PROJECT_CONFIG_FILE: &str = "vorqex.toml";

/// Maximum permitted bounded channel capacity to prevent unbounded memory growth.
pub const MAX_CHANNEL_CAPACITY: usize = 65_536;

/// Platform / node agent runtime configuration.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct VorqexConfig {
    /// Adaptive operating mode (`nano`, `lite`, `standard`, `full`, `enterprise`).
    pub mode: OperatingMode,
    /// Configurable Tokio worker thread count (None = derived from mode and host CPUs).
    pub tokio_workers: Option<usize>,
    /// Bounded channel capacity for internal async queues.
    pub channel_capacity: usize,
    /// Log level filter (e.g., `info`, `debug`, `warn`).
    pub log_level: String,
    /// Local data directory for state and SQLite metadata (when enabled by mode).
    pub data_dir: PathBuf,
    /// Enforce rootless execution by default.
    pub rootless: bool,
}

impl VorqexConfig {
    /// Builds a lightweight default configuration for the given [`OperatingMode`].
    #[must_use]
    pub fn for_mode(mode: OperatingMode) -> Self {
        Self {
            mode,
            tokio_workers: None,
            channel_capacity: mode.default_channel_capacity(),
            log_level: "info".to_owned(),
            data_dir: PathBuf::from(".vorqex"),
            rootless: true,
        }
    }

    /// Resolves the effective Tokio worker count given the host CPU count.
    #[must_use]
    pub fn effective_tokio_workers(&self, cpu_cores: usize) -> usize {
        self.tokio_workers
            .unwrap_or_else(|| self.mode.default_tokio_workers(cpu_cores))
            .max(1)
    }

    /// Validates configuration invariants (bounded queues, non-zero workers, valid log level).
    pub fn validate(&self) -> Result<()> {
        if let Some(workers) = self.tokio_workers
            && workers == 0
        {
            return Err(VorqexError::Validation(
                "tokio_workers must be at least 1".to_owned(),
            ));
        }
        if self.channel_capacity == 0 || self.channel_capacity > MAX_CHANNEL_CAPACITY {
            return Err(VorqexError::Validation(format!(
                "channel_capacity must be between 1 and {MAX_CHANNEL_CAPACITY}"
            )));
        }
        if self.log_level.trim().is_empty() {
            return Err(VorqexError::Validation(
                "log_level must not be empty".to_owned(),
            ));
        }
        Ok(())
    }
}

/// Resource limits for an application declared in `vorqex.toml`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ResourceLimits {
    /// CPU limit string (e.g., `"0.5"`, `"2"`).
    pub cpu: String,
    /// Memory limit string (e.g., `"256MB"`, `"2GB"`).
    pub memory: String,
}

impl Default for ResourceLimits {
    fn default() -> Self {
        Self {
            cpu: "1".to_owned(),
            memory: "512MB".to_owned(),
        }
    }
}

/// Application project configuration stored in `vorqex.toml`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ProjectConfig {
    /// Schema version for backward compatibility.
    pub schema_version: u32,
    /// Application name.
    pub name: String,
    /// Target runtime (`"auto"` or explicit runtime identifier like `"rust"`, `"nodejs"`).
    pub runtime: String,
    /// Desired instance count.
    pub instances: u32,
    /// Whether to restart automatically on crash.
    pub restart: bool,
    /// Resource limits for each instance.
    pub resources: ResourceLimits,
}

impl ProjectConfig {
    /// Creates a new default [`ProjectConfig`] for the given project name and runtime.
    #[must_use]
    pub fn new(name: impl Into<String>, runtime: impl Into<String>) -> Self {
        Self {
            schema_version: 1,
            name: name.into(),
            runtime: runtime.into(),
            instances: 1,
            restart: true,
            resources: ResourceLimits::default(),
        }
    }

    /// Validates project configuration invariants.
    pub fn validate(&self) -> Result<()> {
        if self.schema_version != 1 {
            return Err(VorqexError::Validation(format!(
                "unsupported schema_version {} (supported: 1)",
                self.schema_version
            )));
        }
        if self.name.trim().is_empty() {
            return Err(VorqexError::Validation(
                "project name must not be empty".to_owned(),
            ));
        }
        if self
            .name
            .chars()
            .any(|c| !(c.is_ascii_alphanumeric() || c == '-' || c == '_'))
        {
            return Err(VorqexError::Validation(
                "project name may only contain ASCII letters, digits, '-' and '_'".to_owned(),
            ));
        }
        if self.runtime.trim().is_empty() {
            return Err(VorqexError::Validation(
                "runtime must not be empty (use 'auto' for automatic detection)".to_owned(),
            ));
        }
        if self.instances == 0 {
            return Err(VorqexError::Validation(
                "instances must be at least 1".to_owned(),
            ));
        }
        Ok(())
    }

    /// Loads and validates a [`ProjectConfig`] from a TOML file.
    pub fn load_from_file(path: &Path) -> Result<Self> {
        let raw = fs::read_to_string(path).map_err(|e| VorqexError::io(path, e))?;
        let cfg: Self = toml::from_str(&raw)?;
        cfg.validate()?;
        Ok(cfg)
    }

    /// Validates and writes a [`ProjectConfig`] to a TOML file.
    pub fn save_to_file(&self, path: &Path, overwrite: bool) -> Result<()> {
        self.validate()?;
        if !overwrite && path.exists() {
            return Err(VorqexError::AlreadyExists(path.to_path_buf()));
        }
        let encoded = toml::to_string_pretty(self)?;
        fs::write(path, encoded).map_err(|e| VorqexError::io(path, e))?;
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn validates_platform_config_bounds() {
        let mut cfg = VorqexConfig::for_mode(OperatingMode::Nano);
        assert!(cfg.validate().is_ok());

        cfg.channel_capacity = 0;
        assert!(cfg.validate().is_err());

        cfg.channel_capacity = MAX_CHANNEL_CAPACITY + 1;
        assert!(cfg.validate().is_err());

        cfg.channel_capacity = 64;
        cfg.tokio_workers = Some(0);
        assert!(cfg.validate().is_err());
    }

    #[test]
    fn roundtrips_project_config_toml() {
        let path = std::env::temp_dir().join(format!("vorqex_cfg_test_{}.toml", std::process::id()));
        let _ = fs::remove_file(&path);

        let cfg = ProjectConfig::new("my-service", "rust");
        cfg.save_to_file(&path, false).expect("save config");

        // Second save without overwrite must fail
        assert!(matches!(
            cfg.save_to_file(&path, false),
            Err(VorqexError::AlreadyExists(_))
        ));

        let loaded = ProjectConfig::load_from_file(&path).expect("load config");
        assert_eq!(loaded, cfg);

        let _ = fs::remove_file(&path);
    }

    #[test]
    fn rejects_unsafe_project_names() {
        let bad = ProjectConfig::new("../escape", "auto");
        assert!(bad.validate().is_err());
    }
}
