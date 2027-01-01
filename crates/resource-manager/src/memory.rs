//! **Memory Manager** (Master Spec Section 5.2).
//!
//! Tracks per-component memory reservations against mode-aware soft and hard budgets
//! to prevent unbounded allocation on low-end hardware (1–2 GB RAM nodes).

use std::collections::BTreeMap;

use serde::{Deserialize, Serialize};
use thiserror::Error;
use vorqex_core::OperatingMode;

/// Memory budget error.
#[derive(Debug, Error, PartialEq, Eq)]
pub enum MemoryError {
    /// Component reservation would exceed the hard memory ceiling.
    #[error("memory budget exceeded for '{component}': requested {requested_kb} KiB, limit {limit_kb} KiB")]
    BudgetExceeded {
        /// Requesting component name.
        component: String,
        /// Total KiB that would be reserved.
        requested_kb: u64,
        /// Hard budget limit in KiB.
        limit_kb: u64,
    },
}

/// Mode-aware soft/hard memory watermarks in KiB.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct MemoryBudget {
    /// Soft watermark (KiB) at which cache trimming begins.
    pub soft_limit_kb: u64,
    /// Hard ceiling (KiB) that cannot be exceeded.
    pub hard_limit_kb: u64,
}

impl MemoryBudget {
    /// Returns the default core-platform memory budget for an [`OperatingMode`].
    #[must_use]
    pub const fn for_mode(mode: OperatingMode) -> Self {
        match mode {
            OperatingMode::Nano => Self {
                soft_limit_kb: 20 * 1024,
                hard_limit_kb: 30 * 1024,
            },
            OperatingMode::Lite => Self {
                soft_limit_kb: 45 * 1024,
                hard_limit_kb: 60 * 1024,
            },
            OperatingMode::Standard => Self {
                soft_limit_kb: 192 * 1024,
                hard_limit_kb: 256 * 1024,
            },
            OperatingMode::Full => Self {
                soft_limit_kb: 384 * 1024,
                hard_limit_kb: 512 * 1024,
            },
            OperatingMode::Enterprise => Self {
                soft_limit_kb: 1536 * 1024,
                hard_limit_kb: 2048 * 1024,
            },
        }
    }
}

/// Tracks active component memory reservations and enforces soft/hard budgets.
#[derive(Debug, Clone)]
pub struct MemoryManager {
    budget: MemoryBudget,
    reservations_kb: BTreeMap<String, u64>,
}

impl MemoryManager {
    /// Creates a [`MemoryManager`] sized for `mode`.
    #[must_use]
    pub const fn for_mode(mode: OperatingMode) -> Self {
        Self {
            budget: MemoryBudget::for_mode(mode),
            reservations_kb: BTreeMap::new(),
        }
    }

    /// Creates a [`MemoryManager`] with an explicit [`MemoryBudget`].
    #[must_use]
    pub const fn with_budget(budget: MemoryBudget) -> Self {
        Self {
            budget,
            reservations_kb: BTreeMap::new(),
        }
    }

    /// Updates or creates a reservation for `component` in KiB.
    pub fn reserve(&mut self, component: impl Into<String>, kb: u64) -> Result<(), MemoryError> {
        let name = component.into();
        let other_kb: u64 = self
            .reservations_kb
            .iter()
            .filter(|(k, _)| k.as_str() != name.as_str())
            .map(|(_, v)| *v)
            .sum();
        let total = other_kb.saturating_add(kb);
        if total > self.budget.hard_limit_kb {
            return Err(MemoryError::BudgetExceeded {
                component: name,
                requested_kb: total,
                limit_kb: self.budget.hard_limit_kb,
            });
        }
        self.reservations_kb.insert(name, kb);
        Ok(())
    }

    /// Releases a component's reservation.
    pub fn release(&mut self, component: &str) {
        self.reservations_kb.remove(component);
    }

    /// Total reserved memory across all components in KiB.
    #[must_use]
    pub fn total_reserved_kb(&self) -> u64 {
        self.reservations_kb.values().sum()
    }

    /// Returns `true` if total reservations exceed the soft watermark.
    #[must_use]
    pub fn over_soft_limit(&self) -> bool {
        self.total_reserved_kb() > self.budget.soft_limit_kb
    }

    /// Active memory budget.
    #[must_use]
    pub const fn budget(&self) -> MemoryBudget {
        self.budget
    }
}
