//! Phase 18: Networking Engine — Virtual Networks, Internal DNS, and Default-Deny Network Policies.

use std::collections::{BTreeMap, BTreeSet};
use std::net::SocketAddr;
use std::sync::RwLock;

use serde::{Deserialize, Serialize};

use crate::{NetworkError, Result};

/// Default internal DNS domain suffix for VORQEX services.
pub const INTERNAL_DNS_SUFFIX: &str = "vorqex.local";

/// A logical virtual network isolating a group of services.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct VirtualNetwork {
    /// Network name (e.g., `"default"`, `"backend-private"`).
    pub name: String,
    /// CIDR range label (e.g., `"10.42.0.0/16"`).
    pub cidr: String,
    /// Whether outbound internet egress is restricted by default.
    pub isolated_egress: bool,
    /// Member service names.
    pub members: BTreeSet<String>,
}

/// Internal DNS record mapping a service name to one or more live socket endpoints.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct DnsRecord {
    /// Fully qualified internal name (`<service>.vorqex.local`).
    pub fqdn: String,
    /// Registered backend socket addresses.
    pub endpoints: Vec<SocketAddr>,
}

/// Explicit allow rule for default-deny service-to-service network policies.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct NetworkPolicyRule {
    /// Source service name or `"*"`.
    pub from_service: String,
    /// Target service name or `"*"`.
    pub to_service: String,
    /// Allowed destination port (`None` = any port).
    pub port: Option<u16>,
}

/// Manages virtual networks, internal DNS resolution, and default-deny network policies.
#[derive(Default)]
pub struct NetworkEngine {
    networks: RwLock<BTreeMap<String, VirtualNetwork>>,
    dns: RwLock<BTreeMap<String, Vec<SocketAddr>>>,
    allow_rules: RwLock<Vec<NetworkPolicyRule>>,
}

impl NetworkEngine {
    /// Creates a new [`NetworkEngine`] with a default virtual network.
    #[must_use]
    pub fn new() -> Self {
        let engine = Self::default();
        let _ = engine.create_network("default", "10.42.0.0/16", false);
        engine
    }

    /// Creates a new virtual network.
    pub fn create_network(
        &self,
        name: &str,
        cidr: &str,
        isolated_egress: bool,
    ) -> Result<VirtualNetwork> {
        if name.trim().is_empty() {
            return Err(NetworkError::InvalidConfig(
                "network name must not be empty".to_owned(),
            ));
        }
        let mut guard = self
            .networks
            .write()
            .map_err(|_| NetworkError::LockPoisoned)?;
        let net = VirtualNetwork {
            name: name.to_owned(),
            cidr: cidr.to_owned(),
            isolated_egress,
            members: BTreeSet::new(),
        };
        guard.insert(name.to_owned(), net.clone());
        Ok(net)
    }

    /// Attaches a service to a virtual network.
    pub fn attach_service(&self, network: &str, service: &str) -> Result<()> {
        let mut guard = self
            .networks
            .write()
            .map_err(|_| NetworkError::LockPoisoned)?;
        let net = guard
            .get_mut(network)
            .ok_or_else(|| NetworkError::NotFound(network.to_owned()))?;
        net.members.insert(service.to_owned());
        Ok(())
    }

    /// Registers internal DNS endpoints for `service` under `<service>.vorqex.local`.
    pub fn register_dns(&self, service: &str, endpoints: Vec<SocketAddr>) -> Result<DnsRecord> {
        let fqdn = canonical_fqdn(service);
        self.dns
            .write()
            .map_err(|_| NetworkError::LockPoisoned)?
            .insert(fqdn.clone(), endpoints.clone());
        Ok(DnsRecord { fqdn, endpoints })
    }

    /// Resolves a service name or FQDN to its registered endpoints.
    pub fn resolve_dns(&self, name: &str) -> Result<Vec<SocketAddr>> {
        let fqdn = canonical_fqdn(name);
        self.dns
            .read()
            .map_err(|_| NetworkError::LockPoisoned)?
            .get(&fqdn)
            .cloned()
            .ok_or(NetworkError::NotFound(fqdn))
    }

    /// Adds an explicit allow rule to the default-deny policy table.
    pub fn allow_traffic(&self, rule: NetworkPolicyRule) -> Result<()> {
        self.allow_rules
            .write()
            .map_err(|_| NetworkError::LockPoisoned)?
            .push(rule);
        Ok(())
    }

    /// Evaluates default-deny network policy for traffic from `from_service` to `to_service:port`.
    pub fn check_traffic(&self, from_service: &str, to_service: &str, port: u16) -> Result<()> {
        let rules = self
            .allow_rules
            .read()
            .map_err(|_| NetworkError::LockPoisoned)?;
        let permitted = rules.iter().any(|r| {
            (r.from_service == "*" || r.from_service == from_service)
                && (r.to_service == "*" || r.to_service == to_service)
                && r.port.is_none_or(|p| p == port)
        });
        if permitted {
            Ok(())
        } else {
            Err(NetworkError::PolicyDenied {
                from: from_service.to_owned(),
                to: to_service.to_owned(),
                port,
            })
        }
    }
}

fn canonical_fqdn(name: &str) -> String {
    let lower = name.trim().to_ascii_lowercase();
    if lower.ends_with(INTERNAL_DNS_SUFFIX) {
        lower
    } else {
        format!("{lower}.{INTERNAL_DNS_SUFFIX}")
    }
}
