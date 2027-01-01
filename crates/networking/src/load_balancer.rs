//! Phase 19: Health-Aware Load Balancing Engine (Round-Robin, Weighted, Least-Connections).

use std::net::SocketAddr;
use std::sync::RwLock;
use std::sync::atomic::{AtomicUsize, Ordering};

use serde::{Deserialize, Serialize};

use crate::{NetworkError, Result};

/// Load balancing selection algorithm.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum LbStrategy {
    /// Cycles evenly across healthy backends.
    RoundRobin,
    /// Distributes requests proportionally to backend `weight`.
    WeightedRoundRobin,
    /// Routes to the healthy backend with the fewest active connections.
    LeastConnections,
}

/// A single backend target registered in a [`LoadBalancer`] pool.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct BackendEndpoint {
    /// Unique backend identifier.
    pub id: String,
    /// Network socket address.
    pub addr: SocketAddr,
    /// Relative weight (`>= 1`) for weighted load balancing.
    pub weight: u32,
    /// Whether the backend is currently healthy and eligible for traffic.
    pub healthy: bool,
    /// Current active in-flight connections.
    pub active_connections: usize,
}

/// Health-aware load balancer managing a pool of backend endpoints.
pub struct LoadBalancer {
    service_name: String,
    strategy: LbStrategy,
    backends: RwLock<Vec<BackendEndpoint>>,
    cursor: AtomicUsize,
}

impl LoadBalancer {
    /// Creates a new [`LoadBalancer`] for `service_name`.
    #[must_use]
    pub fn new(service_name: impl Into<String>, strategy: LbStrategy) -> Self {
        Self {
            service_name: service_name.into(),
            strategy,
            backends: RwLock::new(Vec::new()),
            cursor: AtomicUsize::new(0),
        }
    }

    /// Registers a backend endpoint into the pool.
    pub fn add_backend(&self, id: impl Into<String>, addr: SocketAddr, weight: u32) -> Result<()> {
        let mut guard = self
            .backends
            .write()
            .map_err(|_| NetworkError::LockPoisoned)?;
        guard.push(BackendEndpoint {
            id: id.into(),
            addr,
            weight: weight.max(1),
            healthy: true,
            active_connections: 0,
        });
        Ok(())
    }

    /// Updates the health state of backend `id`.
    pub fn set_health(&self, id: &str, healthy: bool) -> Result<()> {
        let mut guard = self
            .backends
            .write()
            .map_err(|_| NetworkError::LockPoisoned)?;
        let backend = guard
            .iter_mut()
            .find(|b| b.id == id)
            .ok_or_else(|| NetworkError::NotFound(id.to_owned()))?;
        backend.healthy = healthy;
        Ok(())
    }

    /// Selects the next healthy backend according to [`LbStrategy`] and increments its active
    /// connection counter.
    pub fn select_next(&self) -> Result<BackendEndpoint> {
        let mut guard = self
            .backends
            .write()
            .map_err(|_| NetworkError::LockPoisoned)?;

        let healthy_indices: Vec<usize> = guard
            .iter()
            .enumerate()
            .filter(|(_, b)| b.healthy)
            .map(|(i, _)| i)
            .collect();

        if healthy_indices.is_empty() {
            return Err(NetworkError::NoHealthyBackends(self.service_name.clone()));
        }

        let chosen_idx = match self.strategy {
            LbStrategy::RoundRobin => {
                let tick = self.cursor.fetch_add(1, Ordering::Relaxed);
                healthy_indices[tick % healthy_indices.len()]
            }
            LbStrategy::WeightedRoundRobin => {
                let total_weight: usize = healthy_indices
                    .iter()
                    .map(|&i| guard[i].weight as usize)
                    .sum();
                let mut slot = self.cursor.fetch_add(1, Ordering::Relaxed) % total_weight.max(1);
                let mut selected = healthy_indices[0];
                for &i in &healthy_indices {
                    let w = guard[i].weight as usize;
                    if slot < w {
                        selected = i;
                        break;
                    }
                    slot -= w;
                }
                selected
            }
            LbStrategy::LeastConnections => *healthy_indices
                .iter()
                .min_by_key(|&&i| guard[i].active_connections)
                .unwrap_or(&healthy_indices[0]),
        };

        guard[chosen_idx].active_connections =
            guard[chosen_idx].active_connections.saturating_add(1);
        Ok(guard[chosen_idx].clone())
    }

    /// Decrements the active connection count when a request to `id` finishes.
    pub fn release_connection(&self, id: &str) -> Result<()> {
        let mut guard = self
            .backends
            .write()
            .map_err(|_| NetworkError::LockPoisoned)?;
        if let Some(b) = guard.iter_mut().find(|b| b.id == id) {
            b.active_connections = b.active_connections.saturating_sub(1);
        }
        Ok(())
    }
}
