//! **VORQEX Distributed Orchestration Engine** (`vorqex-orchestration`).
//!
//! Covers Milestone 5 Phases 21–25:
//! - Phase 21: `NodeRegistry`, `NodeRecord`, `NodeHeartbeat`, resource utilization tracking
//! - Phase 22: `StateReconciler` & lease-based `LeaderElector` with fencing tokens
//! - Phase 23: `IntelligentScheduler` (`LeastLoaded` / `BinPack`, OS & label affinity, quota checks)
//! - Phase 24: `AutoScaler` (CPU/memory targets, `min`/`max` bounds, cooldowns)
//! - Phase 25: `AutoHealer` (unhealthy replica recovery, dead-node evacuation, flap protection)

use std::collections::BTreeMap;
use std::sync::RwLock;

use serde::{Deserialize, Serialize};
use vorqex_core::{CpuArch, EventBus, OperatingMode, OsFamily, PlatformEvent};

/// Result alias using [`OrchestrationError`].
pub type Result<T> = std::result::Result<T, OrchestrationError>;

/// Errors returned by cluster orchestration, scheduling, and leader election.
#[derive(Debug, thiserror::Error)]
pub enum OrchestrationError {
    /// Target node was not found in the cluster registry.
    #[error("cluster node '{0}' not found")]
    NodeNotFound(String),

    /// No eligible node could satisfy workload CPU, RAM, OS, or label requirements.
    #[error("no eligible node available to schedule workload '{app}': {reason}")]
    Unschedulable {
        /// Application name.
        app: String,
        /// Scheduling failure reason.
        reason: String,
    },

    /// Lease acquisition failed because another leader holds an active lease.
    #[error("leader lease currently held by '{leader}' (term {term})")]
    LeaseHeld {
        /// Current leader node ID.
        leader: String,
        /// Current fencing term.
        term: u64,
    },

    /// Internal lock poisoned.
    #[error("internal orchestration lock poisoned")]
    LockPoisoned,
}

// ============================================================================
// Phase 21: Node Agent & Cluster Node Registry
// ============================================================================

/// Operational status of a cluster node.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum NodeStatus {
    /// Node is healthy and accepting scheduled workloads.
    Online,
    /// Node is draining existing workloads and rejecting new placements.
    Draining,
    /// Node missed its heartbeat deadline.
    Offline,
}

/// Registered cluster node capacity, labels, and live usage.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct NodeRecord {
    /// Unique node ID.
    pub id: String,
    /// Hostname.
    pub hostname: String,
    /// Host OS family.
    pub os: OsFamily,
    /// Host CPU architecture.
    pub arch: CpuArch,
    /// Operating mode (`Nano`..`Enterprise`).
    pub mode: OperatingMode,
    /// Total CPU millicores (`1000` = 1 core).
    pub total_cpu_mc: u32,
    /// Allocated CPU millicores.
    pub used_cpu_mc: u32,
    /// Total RAM in MiB.
    pub total_ram_mb: u64,
    /// Allocated RAM in MiB.
    pub used_ram_mb: u64,
    /// Arbitrary key-value labels (e.g., `region=ap-south`, `gpu=nvidia`).
    pub labels: BTreeMap<String, String>,
    /// Current node status.
    pub status: NodeStatus,
    /// Last heartbeat timestamp (Unix ms).
    pub last_heartbeat_ms: u64,
}

impl NodeRecord {
    /// Remaining allocatable CPU millicores.
    #[must_use]
    pub const fn free_cpu_mc(&self) -> u32 {
        self.total_cpu_mc.saturating_sub(self.used_cpu_mc)
    }

    /// Remaining allocatable RAM in MiB.
    #[must_use]
    pub const fn free_ram_mb(&self) -> u64 {
        self.total_ram_mb.saturating_sub(self.used_ram_mb)
    }
}

/// Thread-safe registry tracking cluster nodes and heartbeats.
#[derive(Default)]
pub struct NodeRegistry {
    nodes: RwLock<BTreeMap<String, NodeRecord>>,
}

impl NodeRegistry {
    /// Creates an empty [`NodeRegistry`].
    #[must_use]
    pub fn new() -> Self {
        Self::default()
    }

    /// Registers or updates a cluster node.
    pub fn upsert(&self, node: NodeRecord) -> Result<()> {
        self.nodes
            .write()
            .map_err(|_| OrchestrationError::LockPoisoned)?
            .insert(node.id.clone(), node);
        Ok(())
    }

    /// Records a fresh heartbeat for `node_id`.
    pub fn heartbeat(&self, node_id: &str, now_ms: u64) -> Result<()> {
        let mut guard = self
            .nodes
            .write()
            .map_err(|_| OrchestrationError::LockPoisoned)?;
        let node = guard
            .get_mut(node_id)
            .ok_or_else(|| OrchestrationError::NodeNotFound(node_id.to_owned()))?;
        node.last_heartbeat_ms = now_ms;
        if node.status == NodeStatus::Offline {
            node.status = NodeStatus::Online;
        }
        Ok(())
    }

    /// Marks nodes whose last heartbeat is older than `timeout_ms` as [`NodeStatus::Offline`],
    /// returning the list of newly offline node IDs.
    pub fn detect_offline(&self, now_ms: u64, timeout_ms: u64) -> Result<Vec<String>> {
        let mut guard = self
            .nodes
            .write()
            .map_err(|_| OrchestrationError::LockPoisoned)?;
        let mut newly_offline = Vec::new();
        for node in guard.values_mut() {
            if node.status != NodeStatus::Offline
                && now_ms.saturating_sub(node.last_heartbeat_ms) > timeout_ms
            {
                node.status = NodeStatus::Offline;
                newly_offline.push(node.id.clone());
            }
        }
        Ok(newly_offline)
    }

    /// Reserves CPU and RAM on `node_id`.
    pub fn allocate(&self, node_id: &str, cpu_mc: u32, ram_mb: u64) -> Result<()> {
        let mut guard = self
            .nodes
            .write()
            .map_err(|_| OrchestrationError::LockPoisoned)?;
        let node = guard
            .get_mut(node_id)
            .ok_or_else(|| OrchestrationError::NodeNotFound(node_id.to_owned()))?;
        node.used_cpu_mc = node.used_cpu_mc.saturating_add(cpu_mc);
        node.used_ram_mb = node.used_ram_mb.saturating_add(ram_mb);
        Ok(())
    }

    /// Lists all registered nodes.
    pub fn list(&self) -> Result<Vec<NodeRecord>> {
        Ok(self
            .nodes
            .read()
            .map_err(|_| OrchestrationError::LockPoisoned)?
            .values()
            .cloned()
            .collect())
    }
}

// ============================================================================
// Phase 22 & 23: Intelligent Scheduler, State Reconciliation & Leader Election
// ============================================================================

/// Placement strategy used by [`IntelligentScheduler`].
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum SchedulingStrategy {
    /// Spreads workloads across nodes with the most free RAM/CPU.
    LeastLoaded,
    /// Packs workloads tightly onto nodes with the smallest sufficient headroom.
    BinPack,
}

/// Desired workload specification for cluster scheduling and reconciliation.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct WorkloadSpec {
    /// Application name.
    pub app_name: String,
    /// Desired replica count.
    pub desired_replicas: u32,
    /// CPU millicores required per replica.
    pub cpu_mc: u32,
    /// RAM in MiB required per replica.
    pub ram_mb: u64,
    /// Optional OS constraint (e.g., `Some(OsFamily::Linux)`).
    pub required_os: Option<OsFamily>,
    /// Required node labels (all must match).
    pub required_labels: BTreeMap<String, String>,
}

/// Selects optimal cluster nodes for workloads while respecting quotas and affinity.
pub struct IntelligentScheduler {
    strategy: SchedulingStrategy,
}

impl IntelligentScheduler {
    /// Creates a new [`IntelligentScheduler`].
    #[must_use]
    pub const fn new(strategy: SchedulingStrategy) -> Self {
        Self { strategy }
    }

    /// Chooses the best eligible [`NodeRecord`] for `spec`.
    pub fn select_node(&self, spec: &WorkloadSpec, nodes: &[NodeRecord]) -> Result<String> {
        let mut eligible: Vec<&NodeRecord> = nodes
            .iter()
            .filter(|n| n.status == NodeStatus::Online)
            .filter(|n| n.free_cpu_mc() >= spec.cpu_mc && n.free_ram_mb() >= spec.ram_mb)
            .filter(|n| spec.required_os.as_ref().is_none_or(|os| *os == n.os))
            .filter(|n| {
                spec.required_labels
                    .iter()
                    .all(|(k, v)| n.labels.get(k) == Some(v))
            })
            .collect();

        if eligible.is_empty() {
            return Err(OrchestrationError::Unschedulable {
                app: spec.app_name.clone(),
                reason: "no online node satisfies CPU/RAM/OS/label constraints".to_owned(),
            });
        }

        match self.strategy {
            SchedulingStrategy::LeastLoaded => {
                eligible.sort_by(|a, b| {
                    b.free_ram_mb()
                        .cmp(&a.free_ram_mb())
                        .then_with(|| b.free_cpu_mc().cmp(&a.free_cpu_mc()))
                        .then_with(|| a.id.cmp(&b.id))
                });
            }
            SchedulingStrategy::BinPack => {
                eligible.sort_by(|a, b| {
                    a.free_ram_mb()
                        .cmp(&b.free_ram_mb())
                        .then_with(|| a.free_cpu_mc().cmp(&b.free_cpu_mc()))
                        .then_with(|| a.id.cmp(&b.id))
                });
            }
        }

        Ok(eligible[0].id.clone())
    }
}

/// Active replica placement in the cluster.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ReplicaPlacement {
    /// Unique replica ID.
    pub replica_id: String,
    /// Application name.
    pub app_name: String,
    /// Host node ID.
    pub node_id: String,
    /// Whether this replica is currently healthy.
    pub healthy: bool,
}

/// Action emitted by desired-state reconciliation.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "action", rename_all = "snake_case")]
pub enum ReconcileAction {
    /// Schedule a new replica onto `node_id`.
    Schedule {
        /// Application name.
        app_name: String,
        /// Target node ID.
        node_id: String,
    },
    /// Terminate an excess or unhealthy replica.
    Terminate {
        /// Replica ID to terminate.
        replica_id: String,
        /// Node hosting the replica.
        node_id: String,
    },
}

/// Computes desired-vs-actual placement diffs using [`IntelligentScheduler`].
pub fn reconcile_workload(
    spec: &WorkloadSpec,
    current: &[ReplicaPlacement],
    nodes: &[NodeRecord],
    scheduler: &IntelligentScheduler,
) -> Result<Vec<ReconcileAction>> {
    let mut actions = Vec::new();
    let online_ids: std::collections::BTreeSet<&str> = nodes
        .iter()
        .filter(|n| n.status == NodeStatus::Online)
        .map(|n| n.id.as_str())
        .collect();

    let mut healthy_active = Vec::new();
    for p in current.iter().filter(|p| p.app_name == spec.app_name) {
        if !p.healthy || !online_ids.contains(p.node_id.as_str()) {
            actions.push(ReconcileAction::Terminate {
                replica_id: p.replica_id.clone(),
                node_id: p.node_id.clone(),
            });
        } else {
            healthy_active.push(p);
        }
    }

    let desired = spec.desired_replicas as usize;
    if healthy_active.len() < desired {
        let deficit = desired - healthy_active.len();
        let mut simulated_nodes = nodes.to_vec();
        for _ in 0..deficit {
            let target_node = scheduler.select_node(spec, &simulated_nodes)?;
            if let Some(n) = simulated_nodes.iter_mut().find(|n| n.id == target_node) {
                n.used_cpu_mc = n.used_cpu_mc.saturating_add(spec.cpu_mc);
                n.used_ram_mb = n.used_ram_mb.saturating_add(spec.ram_mb);
            }
            actions.push(ReconcileAction::Schedule {
                app_name: spec.app_name.clone(),
                node_id: target_node,
            });
        }
    } else if healthy_active.len() > desired {
        for excess in healthy_active.iter().skip(desired) {
            actions.push(ReconcileAction::Terminate {
                replica_id: excess.replica_id.clone(),
                node_id: excess.node_id.clone(),
            });
        }
    }

    Ok(actions)
}

/// Lease-based leader election with monotonic fencing tokens.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct LeaderLease {
    /// Current leader node ID.
    pub leader_id: String,
    /// Monotonically increasing fencing term.
    pub term: u64,
    /// Lease expiration timestamp (Unix ms).
    pub expires_at_ms: u64,
}

/// Coordinates control-plane leader election and lease renewal.
#[derive(Default)]
pub struct LeaderElector {
    lease: RwLock<Option<LeaderLease>>,
}

impl LeaderElector {
    /// Creates a new [`LeaderElector`].
    #[must_use]
    pub fn new() -> Self {
        Self::default()
    }

    /// Acquires or renews leadership for `candidate_id` for `lease_ttl_ms`.
    pub fn try_acquire(&self, candidate_id: &str, now_ms: u64, lease_ttl_ms: u64) -> Result<LeaderLease> {
        let mut guard = self
            .lease
            .write()
            .map_err(|_| OrchestrationError::LockPoisoned)?;

        if let Some(ref current) = *guard {
            if current.leader_id == candidate_id {
                let renewed = LeaderLease {
                    leader_id: candidate_id.to_owned(),
                    term: current.term,
                    expires_at_ms: now_ms.saturating_add(lease_ttl_ms),
                };
                *guard = Some(renewed.clone());
                return Ok(renewed);
            }
            if now_ms < current.expires_at_ms {
                return Err(OrchestrationError::LeaseHeld {
                    leader: current.leader_id.clone(),
                    term: current.term,
                });
            }
        }

        let next_term = guard.as_ref().map_or(1, |l| l.term.saturating_add(1));
        let acquired = LeaderLease {
            leader_id: candidate_id.to_owned(),
            term: next_term,
            expires_at_ms: now_ms.saturating_add(lease_ttl_ms),
        };
        *guard = Some(acquired.clone());
        Ok(acquired)
    }
}

// ============================================================================
// Phase 24: Auto Scaling Engine
// ============================================================================

/// Auto-scaling policy matching `XScript` `scaling { min, max, cpu }`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct AutoScalePolicy {
    /// Minimum replica count.
    pub min_replicas: u32,
    /// Maximum replica count.
    pub max_replicas: u32,
    /// Scale-up CPU percentage threshold (e.g., `75`).
    pub target_cpu_percent: u8,
    /// Optional scale-up memory percentage threshold (e.g., `80`).
    pub target_mem_percent: Option<u8>,
    /// Minimum cooldown between scaling actions (ms).
    pub cooldown_ms: u64,
}

/// Auto-scaling evaluation decision.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "decision", content = "target_replicas", rename_all = "snake_case")]
pub enum ScaleDecision {
    /// Increase replicas to the target count.
    ScaleUp(u32),
    /// Decrease replicas to the target count.
    ScaleDown(u32),
    /// Keep current replica count.
    NoChange,
}

/// Evaluates metrics against an [`AutoScalePolicy`] with cooldown protection.
#[must_use]
pub fn evaluate_autoscaling(
    policy: &AutoScalePolicy,
    current_replicas: u32,
    avg_cpu_percent: u8,
    avg_mem_percent: u8,
    last_scaled_ms: u64,
    now_ms: u64,
) -> ScaleDecision {
    if now_ms.saturating_sub(last_scaled_ms) < policy.cooldown_ms {
        return ScaleDecision::NoChange;
    }

    let cpu_high = avg_cpu_percent >= policy.target_cpu_percent;
    let mem_high = policy
        .target_mem_percent
        .is_some_and(|limit| avg_mem_percent >= limit);

    if (cpu_high || mem_high) && current_replicas < policy.max_replicas {
        return ScaleDecision::ScaleUp(current_replicas.saturating_add(1).min(policy.max_replicas));
    }

    let low_cpu_threshold = policy.target_cpu_percent / 2;
    let mem_low = policy
        .target_mem_percent
        .is_none_or(|limit| avg_mem_percent <= limit / 2);

    if avg_cpu_percent <= low_cpu_threshold && mem_low && current_replicas > policy.min_replicas {
        return ScaleDecision::ScaleDown(
            current_replicas.saturating_sub(1).max(policy.min_replicas),
        );
    }

    ScaleDecision::NoChange
}

// ============================================================================
// Phase 25: Auto Healing Engine
// ============================================================================

/// Recovery action issued by [`AutoHealer`].
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "action", rename_all = "snake_case")]
pub enum HealAction {
    /// Restart an unhealthy replica in place.
    RestartReplica {
        /// Replica identifier.
        replica_id: String,
    },
    /// Evacuate workloads from an offline node.
    EvacuateNode {
        /// Offline node identifier.
        node_id: String,
    },
    /// Quarantine a flapping workload that exceeded `max_heal_attempts` (never blind-restart forever).
    Quarantine {
        /// Target replica identifier.
        replica_id: String,
        /// Explanation.
        reason: String,
    },
}

/// Monitors workload/node failures and issues flap-protected recovery actions.
pub struct AutoHealer {
    max_heal_attempts: u32,
    attempts: RwLock<BTreeMap<String, u32>>,
    events: EventBus,
}

impl AutoHealer {
    /// Creates a new [`AutoHealer`] with flap-protection ceiling `max_heal_attempts`.
    #[must_use]
    pub fn new(max_heal_attempts: u32, events: EventBus) -> Self {
        Self {
            max_heal_attempts: max_heal_attempts.max(1),
            attempts: RwLock::new(BTreeMap::new()),
            events,
        }
    }

    /// Evaluates an unhealthy replica and returns either `RestartReplica` or `Quarantine`.
    pub fn heal_replica(&self, replica_id: &str) -> Result<HealAction> {
        let mut guard = self
            .attempts
            .write()
            .map_err(|_| OrchestrationError::LockPoisoned)?;
        let count = guard.entry(replica_id.to_owned()).or_insert(0);
        *count = count.saturating_add(1);

        let action = if *count > self.max_heal_attempts {
            HealAction::Quarantine {
                replica_id: replica_id.to_owned(),
                reason: format!("exceeded {} recovery attempts", self.max_heal_attempts),
            }
        } else {
            HealAction::RestartReplica {
                replica_id: replica_id.to_owned(),
            }
        };

        self.events.publish(
            "auto-healer",
            PlatformEvent::Custom {
                topic: "orchestration.heal".to_owned(),
                payload: serde_json::to_string(&action).unwrap_or_else(|_| "{}".to_owned()),
            },
        );
        Ok(action)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sample_node(id: &str, ram_mb: u64, used_ram: u64, os: OsFamily) -> NodeRecord {
        NodeRecord {
            id: id.to_owned(),
            hostname: format!("{id}.local"),
            os,
            arch: CpuArch::X86_64,
            mode: OperatingMode::Enterprise,
            total_cpu_mc: 4_000,
            used_cpu_mc: 0,
            total_ram_mb: ram_mb,
            used_ram_mb: used_ram,
            labels: BTreeMap::new(),
            status: NodeStatus::Online,
            last_heartbeat_ms: 1_000,
        }
    }

    #[test]
    fn schedules_reconciles_elects_leader_scales_and_heals() {
        let registry = NodeRegistry::new();
        registry
            .upsert(sample_node("n1", 4096, 1024, OsFamily::Linux))
            .expect("n1");
        registry
            .upsert(sample_node("n2", 8192, 512, OsFamily::Linux))
            .expect("n2");

        let nodes = registry.list().expect("list");
        let scheduler = IntelligentScheduler::new(SchedulingStrategy::LeastLoaded);
        let spec = WorkloadSpec {
            app_name: "api".to_owned(),
            desired_replicas: 2,
            cpu_mc: 500,
            ram_mb: 512,
            required_os: Some(OsFamily::Linux),
            required_labels: BTreeMap::new(),
        };

        // LeastLoaded picks n2 (7680 free) first
        assert_eq!(scheduler.select_node(&spec, &nodes).expect("pick"), "n2");

        // Reconcile from 0 -> 2 schedules 2 replicas
        let actions = reconcile_workload(&spec, &[], &nodes, &scheduler).expect("reconcile");
        assert_eq!(actions.len(), 2);

        // Leader election fencing & expiry
        let elector = LeaderElector::new();
        let l1 = elector.try_acquire("n1", 100, 500).expect("n1 wins");
        assert_eq!(l1.term, 1);
        assert!(elector.try_acquire("n2", 200, 500).is_err());
        let l2 = elector.try_acquire("n2", 700, 500).expect("n2 takes over after ttl");
        assert_eq!(l2.term, 2);

        // Auto-scaling
        let scale_policy = AutoScalePolicy {
            min_replicas: 2,
            max_replicas: 10,
            target_cpu_percent: 75,
            target_mem_percent: Some(80),
            cooldown_ms: 1_000,
        };
        assert_eq!(
            evaluate_autoscaling(&scale_policy, 2, 85, 40, 0, 2_000),
            ScaleDecision::ScaleUp(3)
        );
        assert_eq!(
            evaluate_autoscaling(&scale_policy, 4, 20, 30, 0, 2_000),
            ScaleDecision::ScaleDown(3)
        );

        // Auto-healer flap protection -> Quarantine
        let healer = AutoHealer::new(2, EventBus::new(16));
        assert!(matches!(
            healer.heal_replica("api-1").expect("h1"),
            HealAction::RestartReplica { .. }
        ));
        assert!(matches!(
            healer.heal_replica("api-1").expect("h2"),
            HealAction::RestartReplica { .. }
        ));
        assert!(matches!(
            healer.heal_replica("api-1").expect("h3"),
            HealAction::Quarantine { .. }
        ));
    }
}
