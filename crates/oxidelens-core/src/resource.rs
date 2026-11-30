use std::collections::BTreeMap;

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

/// Detailed, read-only view of a pod.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PodDetail {
    /// Pod name.
    pub name: String,
    /// Namespace the pod belongs to.
    pub namespace: String,
    /// High-level pod phase, for example `Running` or `Pending`.
    pub phase: String,
    /// Node the pod is scheduled on, when assigned.
    pub node: Option<String>,
    /// Cluster IP assigned to the pod.
    pub pod_ip: Option<String>,
    /// IP of the node hosting the pod.
    pub host_ip: Option<String>,
    /// Quality-of-service class, for example `Burstable`.
    pub qos_class: Option<String>,
    /// RFC 3339 timestamp of when the pod started.
    pub start_time: Option<String>,
    /// Controller that owns the pod, when it has one.
    pub owner: Option<PodOwner>,
    /// Labels attached to the pod, sorted by key.
    pub labels: BTreeMap<String, String>,
    /// Containers declared by the pod, in declaration order.
    pub containers: Vec<PodContainerDetail>,
    /// Pod conditions reported by the kubelet.
    pub conditions: Vec<PodCondition>,
    /// Recent events involving the pod, newest first.
    pub events: Vec<PodEvent>,
}

/// Controller reference for a pod.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PodOwner {
    /// Owner kind, for example `ReplicaSet`.
    pub kind: String,
    /// Owner name.
    pub name: String,
}

/// Container state and image inside a pod.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PodContainerDetail {
    /// Container name.
    pub name: String,
    /// Container image reference.
    pub image: String,
    /// Whether the readiness probe currently passes.
    pub ready: bool,
    /// Number of restarts reported by the kubelet.
    pub restart_count: u32,
    /// Human-readable state, for example `Running` or `Waiting: ImagePullBackOff`.
    pub state: String,
    /// RFC 3339 timestamp when the current state started, when known.
    pub started_at: Option<String>,
}

/// Condition reported in the pod status.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PodCondition {
    /// Condition type, for example `Ready` or `PodScheduled`.
    pub kind: String,
    /// Raw condition status: `True`, `False`, or `Unknown`.
    pub status: String,
    /// Short reason for the condition, when reported.
    pub reason: Option<String>,
    /// Human-readable message, when reported.
    pub message: Option<String>,
    /// RFC 3339 timestamp of the last transition, when reported.
    pub last_transition_time: Option<String>,
}

/// Event that references the pod.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PodEvent {
    /// Event type, usually `Normal` or `Warning`.
    pub event_type: String,
    /// Short reason, for example `Pulled` or `BackOff`.
    pub reason: String,
    /// Human-readable description.
    pub message: String,
    /// Number of times the event occurred.
    pub count: u32,
    /// RFC 3339 timestamp of the last occurrence, when reported.
    pub last_timestamp: Option<String>,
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
