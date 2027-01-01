//! Role-Based Access Control (RBAC) with wildcard resource/action matching.

use std::collections::BTreeMap;

use serde::{Deserialize, Serialize};

use crate::error::{Result, SecurityError};

/// Standard VORQEX platform roles.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Role {
    /// Full administrative control across all resources.
    Admin,
    /// Manage deployments, processes, containers, and servers.
    Operator,
    /// Deploy and inspect applications and logs.
    Developer,
    /// Read-only observability access.
    Viewer,
    /// Custom user-defined role.
    Custom(String),
}

impl Role {
    /// Parses a role name into a [`Role`].
    #[must_use]
    pub fn parse(name: &str) -> Self {
        match name.trim().to_ascii_lowercase().as_str() {
            "admin" => Self::Admin,
            "operator" => Self::Operator,
            "developer" => Self::Developer,
            "viewer" => Self::Viewer,
            other => Self::Custom(other.to_owned()),
        }
    }
}

/// A resource + action permission grant (supports `*` and `prefix:*` wildcards).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Permission {
    /// Resource pattern (e.g., `*`, `application:*`, `server:node-1`).
    pub resource: String,
    /// Action pattern (e.g., `*`, `read`, `deploy`, `delete`).
    pub action: String,
}

impl Permission {
    /// Constructs a new [`Permission`].
    #[must_use]
    pub fn new(resource: impl Into<String>, action: impl Into<String>) -> Self {
        Self {
            resource: resource.into(),
            action: action.into(),
        }
    }

    /// Returns `true` if this grant matches `(resource, action)`.
    #[must_use]
    pub fn matches(&self, resource: &str, action: &str) -> bool {
        pattern_matches(&self.resource, resource) && pattern_matches(&self.action, action)
    }
}

fn pattern_matches(pattern: &str, value: &str) -> bool {
    if pattern == "*" || pattern == value {
        return true;
    }
    if let Some(prefix) = pattern.strip_suffix('*') {
        return value.starts_with(prefix);
    }
    false
}

/// Evaluates RBAC authorization for roles and explicit per-actor grants.
#[derive(Debug, Clone)]
pub struct RbacAuthorizer {
    role_grants: BTreeMap<Role, Vec<Permission>>,
}

impl Default for RbacAuthorizer {
    fn default() -> Self {
        Self::with_default_roles()
    }
}

impl RbacAuthorizer {
    /// Creates an [`RbacAuthorizer`] preloaded with standard least-privilege role grants.
    #[must_use]
    pub fn with_default_roles() -> Self {
        let mut role_grants = BTreeMap::new();
        role_grants.insert(Role::Admin, vec![Permission::new("*", "*")]);
        role_grants.insert(
            Role::Operator,
            vec![
                Permission::new("application:*", "*"),
                Permission::new("process:*", "*"),
                Permission::new("container:*", "*"),
                Permission::new("server:*", "read"),
                Permission::new("server:*", "manage"),
            ],
        );
        role_grants.insert(
            Role::Developer,
            vec![
                Permission::new("application:*", "read"),
                Permission::new("application:*", "deploy"),
                Permission::new("application:*", "logs"),
                Permission::new("process:*", "read"),
            ],
        );
        role_grants.insert(Role::Viewer, vec![Permission::new("*", "read")]);
        Self { role_grants }
    }

    /// Adds a permission grant to a role.
    pub fn grant_role(&mut self, role: Role, permission: Permission) {
        self.role_grants.entry(role).or_default().push(permission);
    }

    /// Authorizes `actor` holding `role` (and optional `extra_grants`) for `(resource, action)`.
    pub fn authorize(
        &self,
        actor: &str,
        role: &Role,
        extra_grants: &[Permission],
        resource: &str,
        action: &str,
    ) -> Result<()> {
        let role_allowed = self
            .role_grants
            .get(role)
            .is_some_and(|grants| grants.iter().any(|p| p.matches(resource, action)));

        if role_allowed || extra_grants.iter().any(|p| p.matches(resource, action)) {
            return Ok(());
        }

        Err(SecurityError::AccessDenied {
            actor: actor.to_owned(),
            resource: resource.to_owned(),
            action: action.to_owned(),
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn enforces_least_privilege_rbac_roles() {
        let rbac = RbacAuthorizer::with_default_roles();

        assert!(rbac.authorize("alice", &Role::Admin, &[], "secret:db", "delete").is_ok());
        assert!(rbac.authorize("bob", &Role::Developer, &[], "application:web", "deploy").is_ok());
        assert!(rbac.authorize("bob", &Role::Developer, &[], "secret:db", "delete").is_err());
        assert!(rbac.authorize("eve", &Role::Viewer, &[], "server:node-1", "read").is_ok());
        assert!(rbac.authorize("eve", &Role::Viewer, &[], "server:node-1", "delete").is_err());
    }
}
