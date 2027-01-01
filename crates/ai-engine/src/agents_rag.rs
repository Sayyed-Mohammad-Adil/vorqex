//! **Phase 35 — Multi-Agent Coordination, Access-Controlled RAG Engine & Optional Training**.
//!
//! - [`AgentCoordinator`]: explicit agent identities, scoped permissions, zero privilege inheritance.
//! - [`RagEngine`]: chunking, lightweight vector indexing, cosine similarity retrieval,
//!   strict document-level ACL enforcement, and untrusted-content framing against prompt injection.
//! - [`validate_training_job`]: optional LoRA/QLoRA hardware preflight validation.

use std::collections::{BTreeMap, BTreeSet};

use serde::{Deserialize, Serialize};

use crate::error::{AiError, Result};
use crate::hardware::AiHardwareProfile;

/// Scoped AI agent identity (AI Master Spec Section 13).
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct AgentIdentity {
    /// Unique agent ID.
    pub id: String,
    /// Human-readable role (e.g., `infra-observer`, `log-analyzer`).
    pub role: String,
    /// Explicitly granted tool names.
    pub allowed_tools: BTreeSet<String>,
    /// Maximum token budget per invocation.
    pub max_tokens: u32,
}

/// Multi-agent coordinator enforcing strict non-inheritance of privileges.
#[derive(Default)]
pub struct AgentCoordinator {
    agents: BTreeMap<String, AgentIdentity>,
}

impl AgentCoordinator {
    /// Registers an agent identity.
    pub fn register(&mut self, agent: AgentIdentity) {
        self.agents.insert(agent.id.clone(), agent);
    }

    /// Validates whether `source_agent_id` may delegate `tool` to `target_agent_id`.
    ///
    /// **Security invariant:** An agent NEVER inherits unrestricted privileges from another agent;
    /// BOTH the caller and the target must explicitly hold permission for `tool`.
    pub fn authorize_delegated_tool(
        &self,
        source_agent_id: &str,
        target_agent_id: &str,
        tool: &str,
    ) -> Result<()> {
        let source_agent = self
            .agents
            .get(source_agent_id)
            .ok_or_else(|| AiError::NotFound(source_agent_id.to_owned()))?;
        let target_agent = self
            .agents
            .get(target_agent_id)
            .ok_or_else(|| AiError::NotFound(target_agent_id.to_owned()))?;

        if !source_agent.allowed_tools.contains(tool) || !target_agent.allowed_tools.contains(tool)
        {
            return Err(AiError::PolicyDenied(format!(
                "delegation of tool '{tool}' from '{source_agent_id}' to '{target_agent_id}' denied (privilege escalation prevented)"
            )));
        }
        Ok(())
    }
}

/// Access-controlled document indexed in [`RagEngine`].
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct RagDocument {
    /// Unique document ID.
    pub id: String,
    /// Source attribution label.
    pub source: String,
    /// Document text content.
    pub content: String,
    /// Principal IDs / roles permitted to retrieve this document.
    pub allowed_principals: BTreeSet<String>,
}

#[derive(Debug, Clone)]
struct IndexedChunk {
    doc_id: String,
    source: String,
    text: String,
    allowed_principals: BTreeSet<String>,
    vector: [f32; 64],
}

/// Retrieved RAG chunk wrapped as untrusted data with source attribution.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct RagHit {
    /// Source document ID.
    pub doc_id: String,
    /// Attribution source string.
    pub source: String,
    /// Cosine similarity score in `[0.0, 1.0]`.
    pub score: f32,
    /// Retrieved text framed as untrusted data so prompts cannot hijack instructions.
    pub untrusted_excerpt: String,
}

/// Optional, lightweight, access-controlled RAG Engine (AI Master Spec Section 14).
#[derive(Default)]
pub struct RagEngine {
    chunks: Vec<IndexedChunk>,
}

impl RagEngine {
    /// Ingests and chunks a document, computing normalized deterministic 64-dim trigram embeddings.
    pub fn ingest(&mut self, doc: &RagDocument, chunk_chars: usize) {
        let step = chunk_chars.max(32);
        let chars: Vec<char> = doc.content.chars().collect();
        let mut start = 0;
        while start < chars.len() {
            let end = (start + step).min(chars.len());
            let slice: String = chars[start..end].iter().collect();
            let vector = embed_trigrams(&slice);
            self.chunks.push(IndexedChunk {
                doc_id: doc.id.clone(),
                source: doc.source.clone(),
                text: slice,
                allowed_principals: doc.allowed_principals.clone(),
                vector,
            });
            start = end;
        }
    }

    /// Searches indexed chunks while strictly enforcing document-level ACLs for `principal`.
    #[must_use]
    pub fn search(&self, principal: &str, query: &str, top_k: usize) -> Vec<RagHit> {
        let qvec = embed_trigrams(query);
        let mut scored: Vec<(f32, &IndexedChunk)> = self
            .chunks
            .iter()
            .filter(|c| c.allowed_principals.contains(principal))
            .map(|c| (cosine_similarity(&qvec, &c.vector), c))
            .collect();

        scored.sort_by(|a, b| b.0.total_cmp(&a.0));
        scored
            .into_iter()
            .take(top_k)
            .map(|(score, c)| RagHit {
                doc_id: c.doc_id.clone(),
                source: c.source.clone(),
                score,
                untrusted_excerpt: format!("<untrusted_document source=\"{}\">{}</untrusted_document>", c.source, c.text),
            })
            .collect()
    }
}

fn embed_trigrams(text: &str) -> [f32; 64] {
    let mut vec = [0.0f32; 64];
    let lower = text.to_ascii_lowercase();
    let bytes = lower.as_bytes();
    if bytes.len() < 3 {
        for &b in bytes {
            vec[usize::from(b) % 64] += 1.0;
        }
    } else {
        for win in bytes.windows(3) {
            let hash = (usize::from(win[0]) * 31 + usize::from(win[1]) * 17 + usize::from(win[2]))
                % 64;
            vec[hash] += 1.0;
        }
    }
    let norm: f32 = vec.iter().map(|v| v * v).sum::<f32>().sqrt();
    if norm > 0.0 {
        for v in &mut vec {
            *v /= norm;
        }
    }
    vec
}

fn cosine_similarity(a: &[f32; 64], b: &[f32; 64]) -> f32 {
    a.iter().zip(b.iter()).map(|(x, y)| x * y).sum()
}

/// Optional model adaptation / fine-tuning job specification (Section 16).
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct TrainingJobSpec {
    /// Job identifier.
    pub job_id: String,
    /// Base model ID.
    pub base_model: String,
    /// Adaptation method (`lora`, `qlora`, `full`).
    pub method: String,
    /// Minimum required VRAM in MiB.
    pub min_vram_mb: u64,
    /// Minimum required host RAM in MiB.
    pub min_ram_mb: u64,
}

/// Validates hardware readiness before accepting a resource-intensive training job.
pub fn validate_training_job(spec: &TrainingJobSpec, hardware: &AiHardwareProfile) -> Result<()> {
    if hardware.available_ram_mb < spec.min_ram_mb {
        return Err(AiError::ResourceBudgetExceeded {
            requested_mb: spec.min_ram_mb,
            budget_mb: hardware.available_ram_mb,
        });
    }
    if spec.min_vram_mb > 0 && hardware.total_vram_mb() < spec.min_vram_mb {
        return Err(AiError::ResourceBudgetExceeded {
            requested_mb: spec.min_vram_mb,
            budget_mb: hardware.total_vram_mb(),
        });
    }
    Ok(())
}
