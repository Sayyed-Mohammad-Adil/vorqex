//! Process specifications and exponential backoff restart policies.

use std::collections::BTreeMap;
use std::path::PathBuf;

use serde::{Deserialize, Serialize};
use vorqex_security::IsolationProfile;

use crate::error::{ProcessError, Result};

/// Default bounded log ring-buffer size per supervised process.
pub const DEFAULT_MAX_LOG_LINES: usize = 1_000;

/// Maximum permitted log ring-buffer lines to prevent unbounded RAM growth.
pub const MAX_ALLOWED_LOG_LINES: usize = 100_000;

/// Restart policy governing crash recovery for a supervised process.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "policy", rename_all = "snake_case")]
pub enum RestartPolicy {
    /// Never restart after exit.
    Never,
    /// Restart only when the process exits with a non-zero exit code.
    OnFailure {
        /// Maximum consecutive restart attempts before transitioning to `Failed`.
        max_restarts: u32,
        /// Initial backoff delay in milliseconds.
        backoff_ms: u64,
        /// Maximum backoff ceiling in milliseconds.
        max_backoff_ms: u64,
    },
    /// Always restart unless explicitly stopped by the user/engine.
    Always {
        /// Maximum consecutive restart attempts (`0` = unlimited).
        max_restarts: u32,
        /// Initial backoff delay in milliseconds.
        backoff_ms: u64,
        /// Maximum backoff ceiling in milliseconds.
        max_backoff_ms: u64,
    },
}

impl RestartPolicy {
    /// Computes the backoff duration in milliseconds for 1-indexed `attempt` (capped at `max_backoff_ms`).
    #[must_use]
    pub fn backoff_for_attempt(&self, attempt: u32) -> Option<u64> {
        match *self {
            Self::Never => None,
            Self::OnFailure {
                max_restarts,
                backoff_ms,
                max_backoff_ms,
            } => {
                if attempt == 0 || attempt > max_restarts {
                    return None;
                }
                Some(exponential_backoff(attempt, backoff_ms, max_backoff_ms))
            }
            Self::Always {
                max_restarts,
                backoff_ms,
                max_backoff_ms,
            } => {
                if attempt == 0 || (max_restarts > 0 && attempt > max_restarts) {
                    return None;
                }
                Some(exponential_backoff(attempt, backoff_ms, max_backoff_ms))
            }
        }
    }

    /// Returns `true` if the policy dictates restarting after an exit with `exit_code`.
    #[must_use]
    pub const fn should_restart(&self, exit_code: Option<i32>) -> bool {
        match self {
            Self::Never => false,
            Self::OnFailure { .. } => !matches!(exit_code, Some(0)),
            Self::Always { .. } => true,
        }
    }
}

fn exponential_backoff(attempt: u32, base_ms: u64, max_ms: u64) -> u64 {
    let shift = attempt.saturating_sub(1).min(20);
    let factor = 1_u64.checked_shl(shift).unwrap_or(u64::MAX);
    base_ms.saturating_mul(factor).min(max_ms.max(base_ms))
}

/// Specification for launching and supervising an OS process.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ProcessSpec {
    /// Unique process identifier (ASCII alphanumeric, `-`, `_`).
    pub id: String,
    /// Human-readable application/process name.
    pub name: String,
    /// Executable program path or binary name.
    pub program: String,
    /// Command-line arguments passed to `program`.
    pub args: Vec<String>,
    /// Optional working directory.
    pub working_dir: Option<PathBuf>,
    /// Explicit environment variables injected into the child process.
    pub env: BTreeMap<String, String>,
    /// Whether to inherit the host environment (`false` by default for security isolation).
    pub inherit_env: bool,
    /// Crash recovery restart policy.
    pub restart_policy: RestartPolicy,
    /// Graceful shutdown wait timeout before force termination (ms).
    pub graceful_shutdown_timeout_ms: u64,
    /// Bounded ring-buffer capacity for stdout/stderr log lines.
    pub max_log_lines: usize,
    /// Cross-platform security isolation profile.
    pub isolation: IsolationProfile,
}

impl ProcessSpec {
    /// Creates a minimal, isolated [`ProcessSpec`] with `RestartPolicy::Never` and `inherit_env = false`.
    #[must_use]
    pub fn new(
        id: impl Into<String>,
        name: impl Into<String>,
        program: impl Into<String>,
    ) -> Self {
        Self {
            id: id.into(),
            name: name.into(),
            program: program.into(),
            args: Vec::new(),
            working_dir: None,
            env: BTreeMap::new(),
            inherit_env: false,
            restart_policy: RestartPolicy::Never,
            graceful_shutdown_timeout_ms: 5_000,
            max_log_lines: DEFAULT_MAX_LOG_LINES,
            isolation: IsolationProfile::strict_rootless(),
        }
    }

    /// Appends command-line arguments.
    #[must_use]
    pub fn with_args<I, S>(mut self, args: I) -> Self
    where
        I: IntoIterator<Item = S>,
        S: Into<String>,
    {
        self.args = args.into_iter().map(Into::into).collect();
        self
    }

    /// Sets an explicit environment variable.
    #[must_use]
    pub fn with_env(mut self, key: impl Into<String>, value: impl Into<String>) -> Self {
        self.env.insert(key.into(), value.into());
        self
    }

    /// Sets the restart policy.
    #[must_use]
    pub const fn with_restart_policy(mut self, policy: RestartPolicy) -> Self {
        self.restart_policy = policy;
        self
    }

    /// Validates specification invariants.
    pub fn validate(&self) -> Result<()> {
        if self.id.trim().is_empty()
            || self
                .id
                .chars()
                .any(|c| !(c.is_ascii_alphanumeric() || c == '-' || c == '_'))
        {
            return Err(ProcessError::InvalidSpec(
                "process id must be non-empty ASCII alphanumeric, '-' or '_'".to_owned(),
            ));
        }
        if self.name.trim().is_empty() {
            return Err(ProcessError::InvalidSpec(
                "process name must not be empty".to_owned(),
            ));
        }
        if self.program.trim().is_empty() {
            return Err(ProcessError::InvalidSpec(
                "program executable must not be empty".to_owned(),
            ));
        }
        if self.max_log_lines == 0 || self.max_log_lines > MAX_ALLOWED_LOG_LINES {
            return Err(ProcessError::InvalidSpec(format!(
                "max_log_lines must be between 1 and {MAX_ALLOWED_LOG_LINES}"
            )));
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn calculates_capped_exponential_backoff() {
        let policy = RestartPolicy::OnFailure {
            max_restarts: 4,
            backoff_ms: 100,
            max_backoff_ms: 350,
        };
        assert_eq!(policy.backoff_for_attempt(1), Some(100));
        assert_eq!(policy.backoff_for_attempt(2), Some(200));
        assert_eq!(policy.backoff_for_attempt(3), Some(350));
        assert_eq!(policy.backoff_for_attempt(4), Some(350));
        assert_eq!(policy.backoff_for_attempt(5), None);
        assert!(policy.should_restart(Some(1)));
        assert!(!policy.should_restart(Some(0)));
    }

    #[test]
    fn rejects_invalid_process_specs() {
        let bad_id = ProcessSpec::new("../evil", "demo", "echo");
        assert!(bad_id.validate().is_err());

        let mut bad_logs = ProcessSpec::new("ok-1", "demo", "echo");
        bad_logs.max_log_lines = 0;
        assert!(bad_logs.validate().is_err());
    }
}
