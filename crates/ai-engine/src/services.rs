//! **Phase 34 — AI Service Manager, OpenAI-Compatible API Contracts, Model Router & Task Queue**.
//!
//! - Privacy-first [`ModelRouter`]: never routes `Private` or `Restricted` data to cloud
//!   providers unless explicit `allow_cloud_egress` authorization is granted.
//! - OpenAI-compatible request/response types (`ChatCompletionRequest`, `EmbeddingRequest`).
//! - Bounded priority [`AiTaskQueue`] with backpressure and dead-lettering.

use std::collections::{BTreeMap, VecDeque};

use serde::{Deserialize, Serialize};

use crate::error::{AiError, Result};

/// Data sensitivity classification for privacy-preserving routing (AI Master Spec Section 21).
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum DataClassification {
    /// Public data eligible for any permitted backend.
    Public,
    /// Internal company data (local-first preferred).
    Internal,
    /// Private user/source/log data — MUST NOT leave local host without explicit authorization.
    Private,
    /// Restricted secrets/PII — local-only by default.
    Restricted,
}

/// AI task type used by the intelligent router.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum AiTaskKind {
    /// Lightweight summarization or classification.
    Summarize,
    /// General chat or reasoning.
    Chat,
    /// Code generation or analysis.
    Code,
    /// Vector embeddings.
    Embedding,
    /// Multimodal vision.
    Vision,
}

/// Candidate endpoint evaluated by [`ModelRouter`].
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct RouteCandidate {
    /// Model identifier.
    pub model_id: String,
    /// Backend identifier.
    pub backend_id: String,
    /// Supported task kinds.
    pub tasks: Vec<AiTaskKind>,
    /// Whether this route sends data to an external cloud provider.
    pub is_cloud: bool,
    /// Whether the endpoint is currently healthy.
    pub healthy: bool,
    /// Relative latency/cost score (lower is faster/cheaper).
    pub cost_score: u32,
    /// Maximum context tokens supported.
    pub max_context_tokens: u32,
}

/// Routing request with privacy and override controls.
#[derive(Debug, Clone)]
pub struct RoutingRequest {
    /// Requested task kind.
    pub task: AiTaskKind,
    /// Required context length.
    pub required_context_tokens: u32,
    /// Data privacy classification.
    pub classification: DataClassification,
    /// Explicit administrator/user approval for cloud egress (must default to `false`).
    pub allow_cloud_egress: bool,
    /// Optional explicit user model override.
    pub preferred_model: Option<String>,
}

/// Intelligent, privacy-preserving AI model router.
#[derive(Default)]
pub struct ModelRouter {
    candidates: Vec<RouteCandidate>,
}

impl ModelRouter {
    /// Creates a new [`ModelRouter`] with the given route candidates.
    #[must_use]
    pub const fn new(candidates: Vec<RouteCandidate>) -> Self {
        Self { candidates }
    }

    /// Selects the optimal eligible route while strictly enforcing privacy boundaries.
    pub fn select_route(&self, req: &RoutingRequest) -> Result<RouteCandidate> {
        let mut eligible: Vec<&RouteCandidate> = self
            .candidates
            .iter()
            .filter(|c| c.healthy)
            .filter(|c| c.tasks.contains(&req.task))
            .filter(|c| c.max_context_tokens >= req.required_context_tokens)
            .filter(|c| {
                // Privacy invariant: NEVER send Private/Restricted data to cloud without approval.
                if c.is_cloud
                    && req.classification >= DataClassification::Private
                    && !req.allow_cloud_egress
                {
                    return false;
                }
                true
            })
            .collect();

        if let Some(ref preferred) = req.preferred_model {
            if let Some(found) = eligible.iter().find(|c| &c.model_id == preferred) {
                return Ok((*found).clone());
            }
            return Err(AiError::PolicyDenied(format!(
                "preferred model '{preferred}' is unavailable or violates privacy/capability policy"
            )));
        }

        // Local-first preference, then lowest cost/latency score.
        eligible.sort_by_key(|c| (u8::from(c.is_cloud), c.cost_score));
        eligible.first().map(|c| (*c).clone()).ok_or_else(|| {
            AiError::PolicyDenied(
                "no eligible healthy model satisfies task, context, and privacy constraints"
                    .to_owned(),
            )
        })
    }
}

/// OpenAI-compatible chat message.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ChatMessage {
    /// Role (`system`, `user`, `assistant`, `tool`).
    pub role: String,
    /// Message text content.
    pub content: String,
}

/// OpenAI-compatible `/v1/chat/completions` request payload.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ChatCompletionRequest {
    /// Target model ID.
    pub model: String,
    /// Conversation messages.
    pub messages: Vec<ChatMessage>,
    /// Maximum tokens to generate.
    #[serde(default)]
    pub max_tokens: Option<u32>,
    /// Whether to stream responses.
    #[serde(default)]
    pub stream: bool,
}

/// OpenAI-compatible `/v1/embeddings` request payload.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct EmbeddingRequest {
    /// Target embedding model ID.
    pub model: String,
    /// Input texts to embed.
    pub input: Vec<String>,
}

/// Managed independent AI service definition (AI Master Spec Section 9).
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct AiServiceSpec {
    /// Unique service ID.
    pub id: String,
    /// Bound model ID.
    pub model_id: String,
    /// Bound inference backend ID.
    pub backend_id: String,
    /// Requests per minute rate limit.
    pub rate_limit_rpm: u32,
    /// Maximum concurrent in-flight inference requests.
    pub max_concurrency: u32,
    /// Request timeout in seconds.
    pub timeout_secs: u64,
    /// Whether API key authentication is required.
    pub require_auth: bool,
}

/// Registry of independent AI services.
#[derive(Default)]
pub struct AiServiceManager {
    services: BTreeMap<String, AiServiceSpec>,
}

impl AiServiceManager {
    /// Registers or updates an AI service.
    pub fn upsert(&mut self, spec: AiServiceSpec) {
        self.services.insert(spec.id.clone(), spec);
    }

    /// Retrieves a service by ID.
    #[must_use]
    pub fn get(&self, id: &str) -> Option<&AiServiceSpec> {
        self.services.get(id)
    }

    /// Lists all configured AI services.
    #[must_use]
    pub fn list(&self) -> Vec<&AiServiceSpec> {
        self.services.values().collect()
    }
}

/// Bounded inference task queue with backpressure and dead-lettering (Section 12).
#[derive(Debug)]
pub struct BoundedAiQueue<T> {
    capacity: usize,
    pending: VecDeque<(u8, T)>,
    dead_letters: Vec<T>,
}

impl<T> BoundedAiQueue<T> {
    /// Creates a bounded queue with maximum capacity `capacity`.
    #[must_use]
    pub fn new(capacity: usize) -> Self {
        Self {
            capacity: capacity.max(1),
            pending: VecDeque::with_capacity(capacity.max(1)),
            dead_letters: Vec::new(),
        }
    }

    /// Enqueues a task with priority (`0` = highest). Returns [`AiError::QueueFull`] on backpressure.
    pub fn enqueue(&mut self, priority: u8, item: T) -> Result<()> {
        if self.pending.len() >= self.capacity {
            return Err(AiError::QueueFull(self.capacity));
        }
        let pos = self
            .pending
            .iter()
            .position(|(p, _)| *p > priority)
            .unwrap_or(self.pending.len());
        self.pending.insert(pos, (priority, item));
        Ok(())
    }

    /// Dequeues the highest-priority pending task.
    pub fn dequeue(&mut self) -> Option<T> {
        self.pending.pop_front().map(|(_, item)| item)
    }

    /// Moves a permanently failed task to the dead-letter buffer.
    pub fn dead_letter(&mut self, item: T) {
        self.dead_letters.push(item);
    }

    /// Current pending queue depth.
    #[must_use]
    pub fn len(&self) -> usize {
        self.pending.len()
    }

    /// Returns `true` if no tasks are pending.
    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.pending.is_empty()
    }

    /// Number of dead-lettered tasks.
    #[must_use]
    pub fn dead_letter_count(&self) -> usize {
        self.dead_letters.len()
    }
}
