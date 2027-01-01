//! OCI / Docker-compatible image reference parser (`[registry/]repository[:tag][@digest]`).

use std::fmt;
use std::str::FromStr;

use serde::{Deserialize, Serialize};

use crate::error::{ImageError, Result};

/// Default OCI registry when omitted (Docker Hub standard).
pub const DEFAULT_REGISTRY: &str = "docker.io";

/// Parsed canonical OCI image reference.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
pub struct ImageReference {
    /// Registry host (e.g., `docker.io`, `ghcr.io`, `localhost:5000`).
    pub registry: String,
    /// Repository path (e.g., `library/alpine`, `myorg/api`).
    pub repository: String,
    /// Tag (e.g., `latest`, `3.20`).
    pub tag: String,
    /// Optional pinned digest (`sha256:<64 hex chars>`).
    pub digest: Option<String>,
}

impl ImageReference {
    /// Parses an OCI image reference string into its canonical components.
    pub fn parse(raw: &str) -> Result<Self> {
        let trimmed = raw.trim();
        if trimmed.is_empty() || trimmed.contains("..") || trimmed.contains(char::is_whitespace) {
            return Err(ImageError::InvalidReference(
                raw.to_owned(),
                "reference must be non-empty without whitespace or '..'".to_owned(),
            ));
        }

        let (name_and_tag, digest) = match trimmed.split_once('@') {
            Some((left, d)) => {
                if !d.starts_with("sha256:") || d.len() != 71 {
                    return Err(ImageError::InvalidReference(
                        raw.to_owned(),
                        "digest must be sha256:<64 hex chars>".to_owned(),
                    ));
                }
                (left, Some(d.to_owned()))
            }
            None => (trimmed, None),
        };

        // Split registry vs repository
        let (registry, repo_and_tag) = match name_and_tag.split_once('/') {
            Some((first, rest))
                if first.contains('.') || first.contains(':') || first == "localhost" =>
            {
                (first.to_owned(), rest)
            }
            Some(_) | None => (DEFAULT_REGISTRY.to_owned(), name_and_tag),
        };

        let (repo_raw, tag) = match repo_and_tag.rsplit_once(':') {
            Some((r, t)) if !t.contains('/') => {
                if t.is_empty() {
                    return Err(ImageError::InvalidReference(
                        raw.to_owned(),
                        "tag must not be empty".to_owned(),
                    ));
                }
                (r, t.to_owned())
            }
            _ => (repo_and_tag, "latest".to_owned()),
        };

        if repo_raw.is_empty() {
            return Err(ImageError::InvalidReference(
                raw.to_owned(),
                "repository must not be empty".to_owned(),
            ));
        }

        let repository = if registry == DEFAULT_REGISTRY && !repo_raw.contains('/') {
            format!("library/{repo_raw}")
        } else {
            repo_raw.to_owned()
        };

        Ok(Self {
            registry,
            repository,
            tag,
            digest,
        })
    }

    /// Returns the canonical `registry/repository:tag` string.
    #[must_use]
    pub fn canonical_tag(&self) -> String {
        format!("{}/{}:{}", self.registry, self.repository, self.tag)
    }
}

impl fmt::Display for ImageReference {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{}/{}:{}", self.registry, self.repository, self.tag)?;
        if let Some(ref d) = self.digest {
            write!(f, "@{d}")?;
        }
        Ok(())
    }
}

impl FromStr for ImageReference {
    type Err = ImageError;

    fn from_str(s: &str) -> Result<Self> {
        Self::parse(s)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_short_registry_and_digest_references() {
        let r1 = ImageReference::parse("alpine:3.20").expect("alpine");
        assert_eq!(r1.canonical_tag(), "docker.io/library/alpine:3.20");

        let r2 = ImageReference::parse("ghcr.io/vorqex/agent:v1").expect("ghcr");
        assert_eq!(r2.registry, "ghcr.io");
        assert_eq!(r2.repository, "vorqex/agent");
        assert_eq!(r2.tag, "v1");

        let r3 = ImageReference::parse("localhost:5000/app").expect("local");
        assert_eq!(r3.registry, "localhost:5000");
        assert_eq!(r3.repository, "app");
        assert_eq!(r3.tag, "latest");

        assert!(ImageReference::parse("../evil:latest").is_err());
    }
}
