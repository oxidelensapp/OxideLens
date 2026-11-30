use std::{fmt, path::PathBuf};

use serde::{Deserialize, Serialize};

/// Stable, opaque identifier of a cluster context.
///
/// The identifier is derived from the kubeconfig path and the context name, so
/// it survives restarts and reorderings of the kubeconfig file. It is never
/// derived from a display name or a list index.
#[derive(Clone, Debug, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(transparent)]
pub struct ClusterId(String);

impl ClusterId {
    /// Creates an identifier from its opaque representation.
    pub fn new(value: impl Into<String>) -> Self {
        Self(value.into())
    }

    /// Returns the opaque representation.
    pub fn as_str(&self) -> &str {
        &self.0
    }
}

impl fmt::Display for ClusterId {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.write_str(&self.0)
    }
}

/// A cluster context discovered in a kubeconfig file.
///
/// This is the unit shown in the cluster list before a connection is
/// established. It carries only non-secret metadata; credentials stay in the
/// kubeconfig and are read by the Kubernetes adapter on demand.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ClusterCandidate {
    /// Stable identifier of the context.
    pub id: ClusterId,
    /// Context name as written in the kubeconfig.
    pub context_name: String,
    /// Name of the referenced cluster entry.
    pub cluster_name: String,
    /// Name of the referenced user entry, if any.
    pub user_name: Option<String>,
    /// Default namespace for the context, if configured.
    pub namespace: Option<String>,
    /// API server URL, when the cluster entry declares one.
    pub server: Option<String>,
    /// Kubeconfig file the context was read from.
    pub kubeconfig_path: PathBuf,
}

/// Lifecycle state of a cluster connection.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(
    tag = "status",
    rename_all = "camelCase",
    rename_all_fields = "camelCase"
)]
pub enum ConnectionState {
    /// No connection has been attempted or a previous connection was closed.
    Disconnected,
    /// A connection attempt is in progress.
    Connecting,
    /// The cluster is reachable and the API server version was reported.
    Connected {
        /// Version string reported by the API server.
        server_version: String,
    },
    /// The last connection attempt failed.
    Failed {
        /// Human-readable, credential-free failure reason.
        message: String,
    },
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn connection_state_serialises_with_camel_case_fields() {
        let state = ConnectionState::Connected {
            server_version: "v1.33.0".to_string(),
        };

        let json = serde_json::to_string(&state).unwrap();

        assert_eq!(json, r#"{"status":"connected","serverVersion":"v1.33.0"}"#);
    }

    #[test]
    fn cluster_id_is_transparent_on_the_wire() {
        let id = ClusterId::new("ctx");

        assert_eq!(serde_json::to_string(&id).unwrap(), r#""ctx""#);
    }
}
