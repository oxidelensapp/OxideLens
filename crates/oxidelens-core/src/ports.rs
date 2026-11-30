use std::sync::Arc;

use async_trait::async_trait;

use crate::{
    ApiRequest, ApiResponse, ApiStream, ClusterAccessibility, ClusterCandidate, LogQuery,
    LogStream, NamespaceSummary, OxideError, PodDetail, PodSummary,
};

/// Source of cluster contexts.
///
/// Implemented by the filesystem adapter over kubeconfig files and by
/// in-memory fakes in tests. Implementations must return contexts from every
/// configured kubeconfig path and must not read credentials.
#[async_trait]
pub trait KubeconfigLoader: Send + Sync {
    /// Discovers all contexts available to the current user.
    ///
    /// Returns an empty list when no kubeconfig file exists; a missing file is
    /// not an error because a fresh installation has nothing to load.
    async fn load(&self) -> Result<Vec<ClusterCandidate>, OxideError>;
}

/// Establishes a connection to the cluster referenced by a candidate.
///
/// The returned handle is safe to share across tasks and owns its own client.
/// Implementations must verify reachability before returning.
#[async_trait]
pub trait ClusterConnector: Send + Sync {
    /// Connects to the cluster described by `candidate`.
    async fn connect(
        &self,
        candidate: &ClusterCandidate,
    ) -> Result<Arc<dyn ClusterApi>, OxideError>;
}

/// Read operations against one connected cluster.
///
/// Implementations are transport-specific; callers only see domain summaries.
#[async_trait]
pub trait ClusterApi: Send + Sync {
    /// Returns the version string reported by the API server.
    async fn server_version(&self) -> Result<String, OxideError>;

    /// Lists namespaces visible to the current credentials.
    async fn list_namespaces(&self) -> Result<Vec<NamespaceSummary>, OxideError>;

    /// Lists pods in `namespace`.
    async fn list_pods(&self, namespace: &str) -> Result<Vec<PodSummary>, OxideError>;

    /// Opens a log stream for the pod described by `query`.
    ///
    /// The stream is lazy: lines are fetched as the caller polls it. Dropping
    /// the stream closes the upstream connection.
    async fn log_stream(&self, query: &LogQuery) -> Result<LogStream, OxideError>;

    /// Returns the YAML manifest of a pod as stored by the API server.
    ///
    /// The document is read-only and includes `apiVersion`, `kind`, `metadata`,
    /// `spec`, and `status`.
    async fn pod_manifest(&self, namespace: &str, name: &str) -> Result<String, OxideError>;

    /// Returns details, containers, conditions, and recent events for a pod.
    ///
    /// Event collection is best-effort: credentials that cannot list events
    /// still receive the rest of the detail.
    async fn pod_detail(&self, namespace: &str, name: &str) -> Result<PodDetail, OxideError>;

    /// Reports the resource kinds the API server serves and the ones the
    /// credentials may list.
    ///
    /// The reviews hit the cluster, so callers should cache the answer for the
    /// lifetime of a connection and refresh it on demand.
    async fn accessibility(&self) -> Result<ClusterAccessibility, OxideError>;

    /// Forwards a raw API request and returns the complete response.
    ///
    /// The request is authenticated with this connection's credentials and its
    /// path is joined to the cluster's server address, so a caller cannot reach
    /// another host. Errors from the API server are responses, not failures:
    /// the renderer parses status bodies itself.
    async fn api_request(&self, request: &ApiRequest) -> Result<ApiResponse, OxideError>;

    /// Forwards a long-lived API request, such as a watch, without buffering.
    ///
    /// The response body is streamed as it arrives; dropping the stream closes
    /// the upstream connection.
    async fn api_stream(&self, request: &ApiRequest) -> Result<ApiStream, OxideError>;
}
