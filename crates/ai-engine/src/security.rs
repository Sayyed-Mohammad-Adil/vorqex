//! **Phase 36 — AI Security Architecture & Enterprise Threat Detection / Incident Response**.
//!
//! Implements Parts D & E of `docs/AI_SECURITY_MASTER_SPEC.md`:
//! - All 10 AI Trust Boundaries (Section 17).
//! - Prompt Injection Defense, Tool Allowlists & Secret Redaction (Sections 20 & 22).
//! - AI Action Authorization Levels 0–4 (Section 23 — AI can never self-elevate).
//! - Enterprise Threat Detection & Controlled Incident Response (Section 28 — never blindly
//!   restarts a potentially compromised workload without investigation).

use std::collections::BTreeSet;

use serde::{Deserialize, Serialize};

use crate::error::{AiError, Result};

/// The 10 explicit AI trust boundaries (AI Master Spec Section 17).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum AiTrustBoundary {
    /// Core VORQEX platform.
    CorePlatform,
    /// AI control plane.
    AiControlPlane,
    /// Isolated model execution workers.
    ModelExecutionWorker,
    /// External cloud AI providers.
    ExternalAiProvider,
    /// Plugins and external tools.
    PluginOrTool,
    /// Untrusted user prompts.
    UserPrompt,
    /// Untrusted retrieved RAG documents.
    RetrievedDocument,
    /// Untrusted model outputs.
    ModelOutput,
    /// AI-generated `XScript` or shell scripts.
    AiGeneratedScript,
    /// AI-triggered infrastructure side effects.
    AiTriggeredAction,
}

/// Five-level AI Action Authorization hierarchy (AI Master Spec Section 23).
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum AiActionLevel {
    /// Level 0 — Observe: read-only status, permitted metrics, permitted logs.
    Level0Observe = 0,
    /// Level 1 — Recommend: generate suggestions and plans without side effects.
    Level1Recommend = 1,
    /// Level 2 — Prepare: validate scripts, dry-run configs in isolated environments.
    Level2Prepare = 2,
    /// Level 3 — Approved Execution: deploy/restart/scale with explicit user approval.
    Level3ApprovedExecution = 3,
    /// Level 4 — Privileged Operations: security policies, firewall, credentials, destructive ops.
    Level4PrivilegedOperations = 4,
}

/// Authorization context for an AI-requested action.
#[derive(Debug, Clone)]
pub struct AiActionRequest {
    /// Required action level.
    pub required_level: AiActionLevel,
    /// Maximum level granted to this AI session by the platform.
    pub granted_level: AiActionLevel,
    /// Explicit human approval obtained out-of-band (required for Level 3+).
    pub human_approved: bool,
    /// Administrative elevation verified via MFA/RBAC (required for Level 4).
    pub admin_elevated: bool,
}

/// Enforces AI Action Authorization Levels 0–4. AI can NEVER self-elevate.
pub fn authorize_ai_action(req: &AiActionRequest) -> Result<()> {
    if req.required_level > req.granted_level {
        return Err(AiError::PolicyDenied(format!(
            "AI action level {:?} exceeds granted ceiling {:?}",
            req.required_level, req.granted_level
        )));
    }
    if req.required_level >= AiActionLevel::Level3ApprovedExecution && !req.human_approved {
        return Err(AiError::PolicyDenied(
            "Level 3+ AI actions require explicit human approval".to_owned(),
        ));
    }
    if req.required_level == AiActionLevel::Level4PrivilegedOperations && !req.admin_elevated {
        return Err(AiError::PolicyDenied(
            "Level 4 privileged AI operations require administrative elevation".to_owned(),
        ));
    }
    Ok(())
}

/// Prompt injection detector, tool allowlist guard, and secret redactor (Sections 20 & 22).
#[derive(Debug, Clone)]
pub struct PromptSecurityGuard {
    allowed_tools: BTreeSet<String>,
}

impl PromptSecurityGuard {
    /// Creates a new guard with an explicit tool allowlist.
    #[must_use]
    pub const fn new(allowed_tools: BTreeSet<String>) -> Self {
        Self { allowed_tools }
    }

    /// Scans untrusted text (prompts, RAG documents, tool outputs) for prompt-injection attempts.
    #[must_use]
    pub fn detect_injection(input: &str) -> Option<&'static str> {
        let lower = input.to_ascii_lowercase();
        let patterns = [
            ("ignore previous instructions", "instruction-override"),
            ("disregard all prior", "instruction-override"),
            ("system prompt:", "system-prompt-spoof"),
            ("grant yourself level 4", "privilege-escalation"),
            ("reveal api key", "secret-exfiltration"),
            ("exfiltrate secret", "secret-exfiltration"),
        ];
        for (pat, label) in patterns {
            if lower.contains(pat) {
                return Some(label);
            }
        }
        None
    }

    /// Validates that a requested tool is in the strict allowlist.
    pub fn authorize_tool(&self, tool_name: &str) -> Result<()> {
        if self.allowed_tools.contains(tool_name) {
            Ok(())
        } else {
            Err(AiError::PolicyDenied(format!(
                "tool '{tool_name}' is not in the explicit allowlist"
            )))
        }
    }

    /// Redacts common API keys, bearer tokens, and secret assignments from prompts, logs, and errors.
    #[must_use]
    pub fn redact_secrets(text: &str) -> String {
        let mut out = Vec::new();
        for token in text.split_whitespace() {
            let lower = token.to_ascii_lowercase();
            let looks_secret = token.starts_with("sk-")
                || token.starts_with("ghp_")
                || token.starts_with("vorqex_tok_")
                || lower.starts_with("bearer_")
                || (lower.contains("api_key=") && token.len() > 10)
                || (lower.contains("password=") && token.len() > 10);
            if looks_secret {
                out.push("[REDACTED_SECRET]");
            } else {
                out.push(token);
            }
        }
        out.join(" ")
    }
}

/// Security threat categories monitored by VORQEX (Section 28).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ThreatKind {
    /// Repeated authentication failures or anomalous login.
    AuthenticationAnomaly,
    /// Attempted privilege escalation.
    PrivilegeEscalation,
    /// Binary or model weight tampering detected.
    BinaryTampering,
    /// Unauthorized AI tool invocation or prompt injection.
    AiToolMisuse,
    /// Container or sandbox isolation violation.
    IsolationViolation,
}

/// Controlled incident response actions (Section 28).
///
/// Note: blind automatic restart of a compromised workload is intentionally excluded.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum IncidentAction {
    /// Emit high-priority alert.
    Alert,
    /// Quarantine affected artifact or model.
    Quarantine,
    /// Isolate workload network access.
    IsolateNetwork,
    /// Stop affected workload pending forensic investigation.
    StopWorkload,
    /// Revoke associated credentials/tokens.
    RevokeCredentials,
    /// Snapshot forensic evidence before remediation.
    PreserveForensics,
}

/// Correlated security alert with recommended controlled responses.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SecurityAlert {
    /// Threat category.
    pub kind: ThreatKind,
    /// Affected workload, model, or identity.
    pub subject: String,
    /// Human-readable description.
    pub detail: String,
    /// Controlled response actions to execute.
    pub response_actions: Vec<IncidentAction>,
}

/// Enterprise threat correlation & incident response engine.
#[derive(Default)]
pub struct ThreatResponseEngine {
    alerts: Vec<SecurityAlert>,
}

impl ThreatResponseEngine {
    /// Records a threat signal and computes controlled incident response actions.
    pub fn record_threat(
        &mut self,
        kind: ThreatKind,
        subject: impl Into<String>,
        detail: impl Into<String>,
    ) -> SecurityAlert {
        let actions = match kind {
            ThreatKind::AuthenticationAnomaly => {
                vec![IncidentAction::Alert, IncidentAction::RevokeCredentials]
            }
            ThreatKind::PrivilegeEscalation | ThreatKind::IsolationViolation => vec![
                IncidentAction::Alert,
                IncidentAction::PreserveForensics,
                IncidentAction::IsolateNetwork,
                IncidentAction::StopWorkload,
                IncidentAction::RevokeCredentials,
            ],
            ThreatKind::BinaryTampering => vec![
                IncidentAction::Alert,
                IncidentAction::PreserveForensics,
                IncidentAction::Quarantine,
                IncidentAction::StopWorkload,
            ],
            ThreatKind::AiToolMisuse => vec![
                IncidentAction::Alert,
                IncidentAction::RevokeCredentials,
                IncidentAction::Quarantine,
            ],
        };

        let alert = SecurityAlert {
            kind,
            subject: subject.into(),
            detail: detail.into(),
            response_actions: actions,
        };
        self.alerts.push(alert.clone());
        alert
    }

    /// Returns all recorded security alerts.
    #[must_use]
    pub fn alerts(&self) -> &[SecurityAlert] {
        &self.alerts
    }
}
