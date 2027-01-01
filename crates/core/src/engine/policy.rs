//! Policy engine for enforcing security invariants and OS capability requirements.

use std::sync::Arc;

use serde::{Deserialize, Serialize};

use crate::engine::events::{EventBus, PlatformEvent};
use crate::error::{Result, VorqexError};
use crate::os::{OsCapability, OsCapabilityMatrix};

/// Outcome of evaluating a policy rule.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "decision", content = "reason", rename_all = "snake_case")]
pub enum PolicyDecision {
    /// Action is permitted.
    Allow,
    /// Action is denied with an explanation.
    Deny(String),
}

/// Request context evaluated by the [`PolicyEngine`].
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PolicyContext {
    /// Action identifier (e.g., `"process.start"`, `"container.create"`).
    pub action: String,
    /// Whether the caller requests privileged (root/admin) execution.
    pub requires_privilege: bool,
    /// Optional OS capability required for this action.
    pub required_capability: Option<OsCapability>,
}

impl PolicyContext {
    /// Builds a rootless, capability-free policy evaluation context.
    #[must_use]
    pub fn new(action: impl Into<String>) -> Self {
        Self {
            action: action.into(),
            requires_privilege: false,
            required_capability: None,
        }
    }

    /// Marks the action as requesting elevated privileges.
    #[must_use]
    pub const fn with_privilege(mut self, requires_privilege: bool) -> Self {
        self.requires_privilege = requires_privilege;
        self
    }

    /// Declares an [`OsCapability`] required to perform the action.
    #[must_use]
    pub const fn with_capability(mut self, capability: OsCapability) -> Self {
        self.required_capability = Some(capability);
        self
    }
}

/// Pluggable rule evaluated by the [`PolicyEngine`].
pub trait PolicyRule: Send + Sync {
    /// Unique rule name.
    fn name(&self) -> &'static str;

    /// Evaluates the context and returns [`PolicyDecision::Allow`] or [`PolicyDecision::Deny`].
    fn evaluate(&self, ctx: &PolicyContext, capabilities: &OsCapabilityMatrix) -> PolicyDecision;
}

/// Built-in rule enforcing rootless execution by default.
pub struct RootlessDefaultRule {
    /// When `true`, any action requesting elevated privileges is denied.
    pub enforce_rootless: bool,
}

impl PolicyRule for RootlessDefaultRule {
    fn name(&self) -> &'static str {
        "rootless_default"
    }

    fn evaluate(&self, ctx: &PolicyContext, _capabilities: &OsCapabilityMatrix) -> PolicyDecision {
        if self.enforce_rootless && ctx.requires_privilege {
            PolicyDecision::Deny(
                "privileged execution denied while rootless mode is enforced".to_owned(),
            )
        } else {
            PolicyDecision::Allow
        }
    }
}

/// Built-in rule ensuring actions only execute when the host OS supports required capabilities.
pub struct OsCapabilityRule;

impl PolicyRule for OsCapabilityRule {
    fn name(&self) -> &'static str {
        "os_capability_gate"
    }

    fn evaluate(&self, ctx: &PolicyContext, capabilities: &OsCapabilityMatrix) -> PolicyDecision {
        if let Some(cap) = ctx.required_capability
            && let Err(err) = capabilities.require(cap)
        {
            return PolicyDecision::Deny(err.to_string());
        }
        PolicyDecision::Allow
    }
}

/// Evaluates ordered [`PolicyRule`]s against an OS capability matrix and emits audit events.
pub struct PolicyEngine {
    rules: Vec<Arc<dyn PolicyRule>>,
    capabilities: OsCapabilityMatrix,
    events: EventBus,
}

impl PolicyEngine {
    /// Creates a [`PolicyEngine`] preloaded with default security and OS capability rules.
    #[must_use]
    pub fn with_defaults(
        enforce_rootless: bool,
        capabilities: OsCapabilityMatrix,
        events: EventBus,
    ) -> Self {
        Self {
            rules: vec![
                Arc::new(RootlessDefaultRule { enforce_rootless }),
                Arc::new(OsCapabilityRule),
            ],
            capabilities,
            events,
        }
    }

    /// Appends a custom [`PolicyRule`].
    pub fn add_rule(&mut self, rule: Arc<dyn PolicyRule>) {
        self.rules.push(rule);
    }

    /// Evaluates all rules in order; the first denial stops evaluation.
    pub fn evaluate(&self, ctx: &PolicyContext) -> Result<()> {
        for rule in &self.rules {
            if let PolicyDecision::Deny(reason) = rule.evaluate(ctx, &self.capabilities) {
                self.events.publish(
                    "policy",
                    PlatformEvent::PolicyEvaluated {
                        action: ctx.action.clone(),
                        allowed: false,
                    },
                );
                return Err(VorqexError::PolicyDenied {
                    action: ctx.action.clone(),
                    reason: format!("[{}] {reason}", rule.name()),
                });
            }
        }

        self.events.publish(
            "policy",
            PlatformEvent::PolicyEvaluated {
                action: ctx.action.clone(),
                allowed: true,
            },
        );
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::os::{OsAdapter, WindowsAdapter};

    #[test]
    fn blocks_privileged_and_unsupported_capability_actions() {
        let bus = EventBus::new(16);
        let matrix = WindowsAdapter.capabilities();
        let engine = PolicyEngine::with_defaults(true, matrix, bus);

        // Privileged action blocked under rootless policy
        let priv_ctx = PolicyContext::new("host.privileged_exec").with_privilege(true);
        assert!(matches!(
            engine.evaluate(&priv_ctx),
            Err(VorqexError::PolicyDenied { .. })
        ));

        // Linux namespaces blocked on Windows capability matrix
        let ns_ctx =
            PolicyContext::new("container.start").with_capability(OsCapability::Namespaces);
        assert!(matches!(
            engine.evaluate(&ns_ctx),
            Err(VorqexError::PolicyDenied { .. })
        ));

        // Native Windows Job Objects allowed on Windows
        let win_ctx =
            PolicyContext::new("process.limit").with_capability(OsCapability::WindowsJobObjects);
        assert!(engine.evaluate(&win_ctx).is_ok());
    }
}
