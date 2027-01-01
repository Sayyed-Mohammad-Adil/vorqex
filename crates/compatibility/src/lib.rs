//! **VORQEX Compatibility & Migration Adapters** (`vorqex-compatibility`).
//!
//! Master Spec Section 11:
//! - PM2 `ecosystem.config.json` migration into VORQEX application specs
//! - Docker / Podman `Dockerfile` inspection into VORQEX OCI container plans
//! - Kubernetes Deployment JSON/manifest import into VORQEX workload specs
//!
//! Compatibility never compromises VORQEX's independent architecture.

use std::collections::BTreeMap;

use serde::{Deserialize, Serialize};
use thiserror::Error;
use vorqex_core::ProjectConfig;

/// Errors returned by compatibility adapters.
#[derive(Debug, Error)]
pub enum CompatError {
    /// Failed to parse external configuration format.
    #[error("failed to parse {format} configuration: {reason}")]
    Parse {
        /// Source ecosystem format name.
        format: &'static str,
        /// Failure detail.
        reason: String,
    },
}

/// Convenience result alias.
pub type Result<T> = std::result::Result<T, CompatError>;

/// PM2 `ecosystem.config.json` root structure.
#[derive(Debug, Clone, Deserialize)]
pub struct Pm2Ecosystem {
    /// Declared PM2 applications.
    pub apps: Vec<Pm2App>,
}

/// Single PM2 application entry.
#[derive(Debug, Clone, Deserialize)]
pub struct Pm2App {
    /// Application name.
    pub name: String,
    /// Entrypoint script or binary.
    pub script: String,
    /// Optional instance count (`"max"` or integer).
    #[serde(default)]
    pub instances: Option<serde_json::Value>,
    /// Auto-restart flag.
    #[serde(default = "default_true")]
    pub autorestart: bool,
    /// Environment variables.
    #[serde(default)]
    pub env: BTreeMap<String, String>,
}

const fn default_true() -> bool {
    true
}

/// Migrated VORQEX application plan produced from PM2.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct MigratedAppPlan {
    /// Generated VORQEX `ProjectConfig`.
    pub project: ProjectConfig,
    /// Original script path.
    pub entrypoint: String,
    /// Desired replica count.
    pub instances: u32,
    /// Whether auto-restart is enabled.
    pub restart: bool,
    /// Imported environment variables.
    pub env: BTreeMap<String, String>,
}

/// Migrates a PM2 `ecosystem.config.json` document into VORQEX application plans.
pub fn migrate_pm2_ecosystem(json_source: &str) -> Result<Vec<MigratedAppPlan>> {
    let eco: Pm2Ecosystem = serde_json::from_str(json_source).map_err(|e| CompatError::Parse {
        format: "PM2 ecosystem.json",
        reason: e.to_string(),
    })?;

    let mut plans = Vec::with_capacity(eco.apps.len());
    for app in eco.apps {
        let runtime = infer_runtime_from_script(&app.script);
        let instances = match app.instances {
            Some(serde_json::Value::Number(n)) => {
                u32::try_from(n.as_u64().unwrap_or(1)).unwrap_or(1).max(1)
            }
            Some(serde_json::Value::String(ref s)) if s.eq_ignore_ascii_case("max") => 4,
            _ => 1,
        };
        let sanitized = sanitize_name(&app.name);
        let project = ProjectConfig::new(sanitized, runtime);
        plans.push(MigratedAppPlan {
            project,
            entrypoint: app.script,
            instances,
            restart: app.autorestart,
            env: app.env,
        });
    }
    Ok(plans)
}

fn infer_runtime_from_script(script: &str) -> String {
    let ext = std::path::Path::new(script)
        .extension()
        .and_then(|e| e.to_str())
        .map(str::to_ascii_lowercase);
    match ext.as_deref() {
        Some("js" | "mjs" | "cjs") => "nodejs".to_owned(),
        Some("ts") => "bun".to_owned(),
        Some("py") => "python".to_owned(),
        Some("jar") => "jvm".to_owned(),
        Some("dll") => "dotnet".to_owned(),
        Some("wasm") => "wasm".to_owned(),
        _ => "native".to_owned(),
    }
}

fn sanitize_name(raw: &str) -> String {
    let cleaned: String = raw
        .chars()
        .map(|c| {
            if c.is_ascii_alphanumeric() || c == '-' || c == '_' {
                c.to_ascii_lowercase()
            } else {
                '-'
            }
        })
        .collect();
    let trimmed = cleaned.trim_matches('-');
    if trimmed.is_empty() {
        "migrated-app".to_owned()
    } else {
        trimmed.to_owned()
    }
}

/// Parsed Dockerfile metadata for Docker/Podman OCI compatibility.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct DockerfilePlan {
    /// Base OCI image from `FROM`.
    pub base_image: Option<String>,
    /// Working directory from `WORKDIR`.
    pub workdir: Option<String>,
    /// Exposed ports from `EXPOSE`.
    pub exposed_ports: Vec<u16>,
    /// Environment variables from `ENV`.
    pub env: BTreeMap<String, String>,
    /// Startup command from `CMD` or `ENTRYPOINT`.
    pub command: Vec<String>,
    /// Always defaults to rootless execution in VORQEX.
    pub rootless: bool,
}

/// Parses a `Dockerfile` into a rootless VORQEX container plan.
pub fn parse_dockerfile(source: &str) -> Result<DockerfilePlan> {
    let mut plan = DockerfilePlan {
        base_image: None,
        workdir: None,
        exposed_ports: Vec::new(),
        env: BTreeMap::new(),
        command: Vec::new(),
        rootless: true,
    };

    for raw_line in source.lines() {
        let line = raw_line.trim();
        if line.is_empty() || line.starts_with('#') {
            continue;
        }
        let mut parts = line.splitn(2, char::is_whitespace);
        let instr = parts.next().unwrap_or_default().to_ascii_uppercase();
        let rest = parts.next().unwrap_or_default().trim();

        match instr.as_str() {
            "FROM" => {
                let image = rest.split_whitespace().next().unwrap_or_default();
                if !image.is_empty() {
                    plan.base_image = Some(image.to_owned());
                }
            }
            "WORKDIR" if !rest.is_empty() => {
                plan.workdir = Some(rest.to_owned());
            }
            "EXPOSE" => {
                for tok in rest.split_whitespace() {
                    let port_str = tok.split('/').next().unwrap_or(tok);
                    if let Ok(port) = port_str.parse::<u16>() {
                        plan.exposed_ports.push(port);
                    }
                }
            }
            "ENV" => {
                if let Some((k, v)) = rest.split_once('=') {
                    plan.env
                        .insert(k.trim().to_owned(), v.trim().trim_matches('"').to_owned());
                } else if let Some((k, v)) = rest.split_once(char::is_whitespace) {
                    plan.env
                        .insert(k.trim().to_owned(), v.trim().trim_matches('"').to_owned());
                }
            }
            "CMD" | "ENTRYPOINT" => {
                if rest.starts_with('[') {
                    if let Ok(arr) = serde_json::from_str::<Vec<String>>(rest) {
                        plan.command = arr;
                    }
                } else if !rest.is_empty() {
                    plan.command = rest.split_whitespace().map(ToOwned::to_owned).collect();
                }
            }
            _ => {}
        }
    }

    if plan.base_image.is_none() {
        return Err(CompatError::Parse {
            format: "Dockerfile",
            reason: "missing FROM instruction".to_owned(),
        });
    }

    Ok(plan)
}

/// Imported Kubernetes workload summary for external cluster compatibility.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct KubeWorkloadPlan {
    /// Kubernetes resource kind (e.g., `Deployment`).
    pub kind: String,
    /// Workload name.
    pub name: String,
    /// Namespace.
    pub namespace: String,
    /// Desired replicas.
    pub replicas: u32,
    /// Container images referenced by the pod spec.
    pub images: Vec<String>,
}

/// Imports a Kubernetes JSON manifest (e.g., `Deployment` / `StatefulSet`) into a VORQEX plan.
pub fn import_kubernetes_json(json_source: &str) -> Result<KubeWorkloadPlan> {
    let val: serde_json::Value =
        serde_json::from_str(json_source).map_err(|e| CompatError::Parse {
            format: "Kubernetes JSON",
            reason: e.to_string(),
        })?;

    let kind = val
        .get("kind")
        .and_then(serde_json::Value::as_str)
        .ok_or_else(|| CompatError::Parse {
            format: "Kubernetes JSON",
            reason: "missing kind field".to_owned(),
        })?
        .to_owned();

    let name = val
        .pointer("/metadata/name")
        .and_then(serde_json::Value::as_str)
        .ok_or_else(|| CompatError::Parse {
            format: "Kubernetes JSON",
            reason: "missing metadata.name".to_owned(),
        })?
        .to_owned();

    let namespace = val
        .pointer("/metadata/namespace")
        .and_then(serde_json::Value::as_str)
        .unwrap_or("default")
        .to_owned();

    let replicas = u32::try_from(
        val.pointer("/spec/replicas")
            .and_then(serde_json::Value::as_u64)
            .unwrap_or(1),
    )
    .unwrap_or(1);

    let images = val
        .pointer("/spec/template/spec/containers")
        .and_then(serde_json::Value::as_array)
        .map(|arr| {
            arr.iter()
                .filter_map(|c| c.get("image").and_then(serde_json::Value::as_str))
                .map(ToOwned::to_owned)
                .collect()
        })
        .unwrap_or_default();

    Ok(KubeWorkloadPlan {
        kind,
        name,
        namespace,
        replicas,
        images,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn migrates_pm2_ecosystem_json() {
        let pm2 = r#"{
            "apps": [
                {
                    "name": "API Gateway",
                    "script": "server.js",
                    "instances": 3,
                    "autorestart": true,
                    "env": { "NODE_ENV": "production" }
                },
                {
                    "name": "ml-worker",
                    "script": "worker.py",
                    "instances": "max"
                }
            ]
        }"#;
        let plans = migrate_pm2_ecosystem(pm2).expect("pm2 migrate");
        assert_eq!(plans.len(), 2);
        assert_eq!(plans[0].project.name, "api-gateway");
        assert_eq!(plans[0].project.runtime, "nodejs");
        assert_eq!(plans[0].instances, 3);
        assert_eq!(plans[1].project.runtime, "python");
        assert_eq!(plans[1].instances, 4);
    }

    #[test]
    fn parses_dockerfile_into_rootless_plan() {
        let df = r#"
            FROM rust:1.85-alpine
            WORKDIR /app
            ENV PORT=8080
            EXPOSE 8080/tcp
            CMD ["./server", "--port", "8080"]
        "#;
        let plan = parse_dockerfile(df).expect("parse dockerfile");
        assert_eq!(plan.base_image.as_deref(), Some("rust:1.85-alpine"));
        assert_eq!(plan.workdir.as_deref(), Some("/app"));
        assert_eq!(plan.exposed_ports, vec![8080]);
        assert_eq!(plan.env.get("PORT").map(String::as_str), Some("8080"));
        assert_eq!(plan.command, vec!["./server", "--port", "8080"]);
        assert!(plan.rootless);
    }

    #[test]
    fn imports_kubernetes_deployment_json() {
        let k8s = r#"{
            "apiVersion": "apps/v1",
            "kind": "Deployment",
            "metadata": { "name": "web-frontend", "namespace": "prod" },
            "spec": {
                "replicas": 4,
                "template": {
                    "spec": {
                        "containers": [{ "name": "web", "image": "ghcr.io/vorqex/web:1.0" }]
                    }
                }
            }
        }"#;
        let plan = import_kubernetes_json(k8s).expect("import k8s");
        assert_eq!(plan.name, "web-frontend");
        assert_eq!(plan.namespace, "prod");
        assert_eq!(plan.replicas, 4);
        assert_eq!(plan.images, vec!["ghcr.io/vorqex/web:1.0"]);
    }
}
