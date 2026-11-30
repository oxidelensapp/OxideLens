use serde::{Deserialize, Serialize};

/// Summary of a Kubernetes namespace.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct NamespaceSummary {
    /// Namespace name.
    pub name: String,
    /// Phase reported by the API server, for example `Active`.
    pub phase: Option<String>,
}

/// Summary of a Kubernetes pod.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PodSummary {
    /// Pod name.
    pub name: String,
    /// Namespace the pod belongs to.
    pub namespace: String,
    /// High-level pod phase, for example `Running` or `Pending`.
    pub phase: String,
    /// Number of containers whose readiness probe currently passes.
    pub ready_containers: u32,
    /// Number of containers declared by the pod.
    pub total_containers: u32,
    /// Container names in declaration order, for log selection and details.
    pub containers: Vec<String>,
    /// Sum of container restart counts.
    pub restarts: u32,
    /// Node the pod is scheduled on, when assigned.
    pub node: Option<String>,
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn pod_summary_serialises_with_camel_case_fields() {
        let pod = PodSummary {
            name: "api-0".to_string(),
            namespace: "team-dev".to_string(),
            phase: "Running".to_string(),
            ready_containers: 2,
            total_containers: 2,
            containers: vec!["api".to_string(), "sidecar".to_string()],
            restarts: 1,
            node: Some("node-a".to_string()),
        };

        let json = serde_json::to_string(&pod).unwrap();

        assert!(json.contains(r#""readyContainers":2"#));
        assert!(json.contains(r#""totalContainers":2"#));
        assert!(json.contains(r#""containers":["api","sidecar"]"#));
        assert!(json.contains(r#""namespace":"team-dev""#));
    }
}
