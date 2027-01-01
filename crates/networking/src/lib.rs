//! **VORQEX Networking, Load Balancing & Application Health** (`vorqex-networking`).
//!
//! Covers Milestone 4 Phases 18–20:
//! - [`network`]: Virtual networks, internal DNS (`*.vorqex.local`), and default-deny network policies.
//! - [`load_balancer`]: Health-aware Round-Robin, Weighted Round-Robin, and Least-Connections pools.
//! - [`health`]: Real async TCP, HTTP/1.1, and Command health probes with threshold state machines.

pub mod health;
pub mod load_balancer;
pub mod network;

pub use health::{HealthPolicy, HealthProbe, HealthState, HealthTracker, ProbeOutcome, run_probe};
pub use load_balancer::{BackendEndpoint, LbStrategy, LoadBalancer};
pub use network::{
    DnsRecord, INTERNAL_DNS_SUFFIX, NetworkEngine, NetworkPolicyRule, VirtualNetwork,
};

/// Result alias using [`NetworkError`].
pub type Result<T> = std::result::Result<T, NetworkError>;

/// Errors returned by networking, DNS, policy, and load balancing operations.
#[derive(Debug, thiserror::Error)]
pub enum NetworkError {
    /// Invalid network or load balancer configuration.
    #[error("invalid network configuration: {0}")]
    InvalidConfig(String),

    /// Network, DNS record, or backend not found.
    #[error("network entity '{0}' not found")]
    NotFound(String),

    /// Default-deny network policy blocked cross-service traffic.
    #[error("network policy denied traffic from '{from}' to '{to}:{port}'")]
    PolicyDenied {
        /// Source service.
        from: String,
        /// Target service.
        to: String,
        /// Destination port.
        port: u16,
    },

    /// No healthy backends are available in the load balancer pool.
    #[error("no healthy backends available for service '{0}'")]
    NoHealthyBackends(String),

    /// Internal lock poisoned.
    #[error("internal networking lock poisoned")]
    LockPoisoned,
}
