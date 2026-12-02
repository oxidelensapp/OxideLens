#![forbid(unsafe_code)]
#![cfg_attr(test, allow(clippy::unwrap_used, clippy::expect_used))]
//! Application services for OxideLens.
//!
//! Services orchestrate the ports declared in [`oxidelens_core`] and expose
//! use-cases to the desktop shell. They are transport-agnostic: the Tauri layer,
//! tests, and a future CLI drive the same code.

use std::{collections::HashMap, sync::Arc};

use oxidelens_core::{
    ApiRequest, ApiResponse, ApiStream, ClusterAccessibility, ClusterApi, ClusterCandidate,
    ClusterConnector, ClusterId, KubeconfigLoader, LogQuery, LogStream, NamespaceSummary,
    OxideError, PodDetail, PodSummary,
};
use serde::{Deserialize, Serialize};
use tokio::sync::RwLock;
use tokio_util::sync::CancellationToken;

/// Helm releases read from the objects helm stores them in.
pub mod helm;

/// X.509 certificates found in the data of a Secret.
pub mod secret_certificates;

/// Renderer-facing view of an established connection.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ConnectionSnapshot {
    /// Candidate the connection was built from.
    pub cluster: ClusterCandidate,
    /// Version reported by the API server.
    pub server_version: String,
}

/// An open log stream and the token that stops it.
///
/// The caller must stop the stream through [`ClusterService::close_logs`] when
/// it is no longer needed. Dropping the stream also closes the upstream
/// connection, but the service keeps the subscription until it is stopped.
pub struct LogSession {
    /// Identifier chosen by the caller for this stream.
    pub stream_id: String,
    /// Lines produced by the cluster.
    pub stream: LogStream,
    /// Token cancelled when the stream is stopped or the cluster disconnects.
    pub cancellation: CancellationToken,
}

impl std::fmt::Debug for LogSession {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        formatter
            .debug_struct("LogSession")
            .field("stream_id", &self.stream_id)
            .field("cancelled", &self.cancellation.is_cancelled())
            .finish_non_exhaustive()
    }
}

struct ConnectedCluster {
    api: Arc<dyn ClusterApi>,
    snapshot: ConnectionSnapshot,
    /// Cached result of the discovery and permission reviews.
    accessibility: Option<ClusterAccessibility>,
}

struct LogSubscription {
    cluster_id: ClusterId,
    cancellation: CancellationToken,
}

/// Cluster-related use-cases.
///
/// The service owns the kubeconfig loader and the connector, and keeps the
/// registry of live connections keyed by [`ClusterId`]. Cloning the service is
/// cheap and shares the registry.
#[derive(Clone)]
pub struct ClusterService {
    loader: Arc<dyn KubeconfigLoader>,
    connector: Arc<dyn ClusterConnector>,
    connections: Arc<RwLock<HashMap<ClusterId, ConnectedCluster>>>,
    log_subscriptions: Arc<RwLock<HashMap<String, LogSubscription>>>,
}

impl ClusterService {
    /// Creates a service backed by the given ports.
    pub fn new(loader: Arc<dyn KubeconfigLoader>, connector: Arc<dyn ClusterConnector>) -> Self {
        Self {
            loader,
            connector,
            connections: Arc::new(RwLock::new(HashMap::new())),
            log_subscriptions: Arc::new(RwLock::new(HashMap::new())),
        }
    }

    /// Lists available cluster contexts in stable display order.
    ///
    /// Contexts are sorted by context name and then by kubeconfig path, which
    /// keeps the sidebar stable across reloads. Duplicate identifiers are
    /// collapsed defensively even though adapters already deduplicate.
    pub async fn list_clusters(&self) -> Result<Vec<ClusterCandidate>, OxideError> {
        let mut clusters = self.loader.load().await?;

        clusters.sort_by(|left, right| {
            left.context_name
                .cmp(&right.context_name)
                .then_with(|| left.kubeconfig_path.cmp(&right.kubeconfig_path))
        });
        clusters.dedup_by(|left, right| left.id == right.id);

        Ok(clusters)
    }

    /// Connects to the cluster identified by `id`.
    ///
    /// Connecting an already connected cluster replaces the previous handle,
    /// which makes retries after a dropped connection safe.
    pub async fn connect(&self, id: &ClusterId) -> Result<ConnectionSnapshot, OxideError> {
        let candidate = self
            .loader
            .load()
            .await?
            .into_iter()
            .find(|candidate| &candidate.id == id)
            .ok_or_else(|| {
                OxideError::NotFound(format!("cluster context \"{id}\" was not found"))
            })?;

        let api = self.connector.connect(&candidate).await?;
        let server_version = api.server_version().await?;
        let snapshot = ConnectionSnapshot {
            cluster: candidate,
            server_version,
        };

        self.connections.write().await.insert(
            id.clone(),
            ConnectedCluster {
                api,
                snapshot: snapshot.clone(),
                accessibility: None,
            },
        );

        Ok(snapshot)
    }

    /// Computes and caches which resources the connection may list.
    ///
    /// Discovery and the authorization reviews are several requests each, so
    /// the answer is kept with the connection and refreshed on demand rather
    /// than on every state broadcast.
    pub async fn refresh_accessibility(
        &self,
        id: &ClusterId,
    ) -> Result<ClusterAccessibility, OxideError> {
        let api = self.api(id).await?;
        let accessibility = api.accessibility().await?;

        if let Some(connection) = self.connections.write().await.get_mut(id) {
            connection.accessibility = Some(accessibility.clone());
        }

        Ok(accessibility)
    }

    /// Returns the cached accessibility of a connected cluster, if computed.
    pub async fn accessibility(&self, id: &ClusterId) -> Option<ClusterAccessibility> {
        self.connections
            .read()
            .await
            .get(id)
            .and_then(|connection| connection.accessibility.clone())
    }

    /// Closes the connection identified by `id` and cancels its log streams.
    pub async fn disconnect(&self, id: &ClusterId) {
        self.connections.write().await.remove(id);

        let mut subscriptions = self.log_subscriptions.write().await;
        let stale: Vec<String> = subscriptions
            .iter()
            .filter(|(_, subscription)| &subscription.cluster_id == id)
            .map(|(stream_id, _)| stream_id.clone())
            .collect();

        for stream_id in stale {
            if let Some(subscription) = subscriptions.remove(&stream_id) {
                subscription.cancellation.cancel();
            }
        }
    }

    /// Returns all live connections in stable display order.
    pub async fn connections(&self) -> Vec<ConnectionSnapshot> {
        let mut snapshots: Vec<_> = self
            .connections
            .read()
            .await
            .values()
            .map(|connection| connection.snapshot.clone())
            .collect();

        snapshots.sort_by(|left, right| {
            left.cluster
                .context_name
                .cmp(&right.cluster.context_name)
                .then_with(|| {
                    left.cluster
                        .kubeconfig_path
                        .cmp(&right.cluster.kubeconfig_path)
                })
        });

        snapshots
    }

    /// Lists namespaces in a connected cluster.
    pub async fn list_namespaces(
        &self,
        id: &ClusterId,
    ) -> Result<Vec<NamespaceSummary>, OxideError> {
        self.api(id).await?.list_namespaces().await
    }

    /// Lists pods in `namespace` of a connected cluster.
    pub async fn list_pods(
        &self,
        id: &ClusterId,
        namespace: &str,
    ) -> Result<Vec<PodSummary>, OxideError> {
        if namespace.trim().is_empty() {
            return Err(OxideError::invalid_input(
                "namespace must not be empty".to_string(),
            ));
        }

        self.api(id).await?.list_pods(namespace).await
    }

    /// Returns the read-only YAML manifest of a pod in a connected cluster.
    pub async fn pod_manifest(
        &self,
        cluster_id: &ClusterId,
        namespace: &str,
        pod: &str,
    ) -> Result<String, OxideError> {
        if namespace.trim().is_empty() || pod.trim().is_empty() {
            return Err(OxideError::invalid_input(
                "namespace and pod must not be empty".to_string(),
            ));
        }

        self.api(cluster_id)
            .await?
            .pod_manifest(namespace, pod)
            .await
    }

    /// Returns details, containers, conditions, and events for a pod.
    pub async fn pod_detail(
        &self,
        cluster_id: &ClusterId,
        namespace: &str,
        pod: &str,
    ) -> Result<PodDetail, OxideError> {
        if namespace.trim().is_empty() || pod.trim().is_empty() {
            return Err(OxideError::invalid_input(
                "namespace and pod must not be empty".to_string(),
            ));
        }

        self.api(cluster_id).await?.pod_detail(namespace, pod).await
    }

    /// Forwards a raw API request to a connected cluster.
    ///
    /// The request is validated here so every caller, including the Tauri
    /// bridge, gets the same rejection for an unsupported method or a path that
    /// does not belong to the API server.
    pub async fn api_request(
        &self,
        cluster_id: &ClusterId,
        request: &ApiRequest,
    ) -> Result<ApiResponse, OxideError> {
        request.validate()?;
        self.api(cluster_id).await?.api_request(request).await
    }

    /// Forwards a long-lived API request to a connected cluster.
    ///
    /// Used for watches: the response body is streamed and dropping it closes
    /// the upstream connection.
    pub async fn api_stream(
        &self,
        cluster_id: &ClusterId,
        request: &ApiRequest,
    ) -> Result<ApiStream, OxideError> {
        request.validate()?;
        self.api(cluster_id).await?.api_stream(request).await
    }

    /// Opens a cancellable log stream for a pod in a connected cluster.
    ///
    /// `stream_id` is chosen by the caller so it can be registered for UI events
    /// before the first line arrives.
    pub async fn open_logs(
        &self,
        cluster_id: &ClusterId,
        stream_id: String,
        query: LogQuery,
    ) -> Result<LogSession, OxideError> {
        if stream_id.trim().is_empty() {
            return Err(OxideError::invalid_input(
                "log stream id must not be empty".to_string(),
            ));
        }

        if query.namespace.trim().is_empty() || query.pod.trim().is_empty() {
            return Err(OxideError::invalid_input(
                "namespace and pod must not be empty".to_string(),
            ));
        }

        let api = self.api(cluster_id).await?;
        let stream = api.log_stream(&query).await?;
        let cancellation = CancellationToken::new();
        let subscription = LogSubscription {
            cluster_id: cluster_id.clone(),
            cancellation: cancellation.clone(),
        };

        if let Some(previous) = self
            .log_subscriptions
            .write()
            .await
            .insert(stream_id.clone(), subscription)
        {
            previous.cancellation.cancel();
        }

        Ok(LogSession {
            stream_id,
            stream,
            cancellation,
        })
    }

    /// Stops a log stream, if it is still registered.
    pub async fn close_logs(&self, stream_id: &str) {
        if let Some(subscription) = self.log_subscriptions.write().await.remove(stream_id) {
            subscription.cancellation.cancel();
        }
    }

    async fn api(&self, id: &ClusterId) -> Result<Arc<dyn ClusterApi>, OxideError> {
        self.connections
            .read()
            .await
            .get(id)
            .map(|connection| Arc::clone(&connection.api))
            .ok_or_else(|| OxideError::NotFound(format!("cluster \"{id}\" is not connected")))
    }
}

#[cfg(test)]
mod tests {
    use std::path::PathBuf;

    use async_trait::async_trait;

    use super::*;

    const CLUSTER_ID: &str = "/tmp/config::dev";

    #[derive(Default)]
    struct FakeLoader {
        candidates: Vec<ClusterCandidate>,
        error: Option<OxideError>,
    }

    #[async_trait]
    impl KubeconfigLoader for FakeLoader {
        async fn load(&self) -> Result<Vec<ClusterCandidate>, OxideError> {
            match &self.error {
                Some(error) => Err(error.clone()),
                None => Ok(self.candidates.clone()),
            }
        }
    }

    struct FakeConnector {
        api: Arc<FakeApi>,
    }

    #[async_trait]
    impl ClusterConnector for FakeConnector {
        async fn connect(
            &self,
            _candidate: &ClusterCandidate,
        ) -> Result<Arc<dyn ClusterApi>, OxideError> {
            Ok(self.api.clone())
        }
    }

    struct FakeApi {
        namespaces: Vec<NamespaceSummary>,
        pods: Vec<PodSummary>,
    }

    #[async_trait]
    impl ClusterApi for FakeApi {
        async fn server_version(&self) -> Result<String, OxideError> {
            Ok("v1.33.0".to_string())
        }

        async fn list_namespaces(&self) -> Result<Vec<NamespaceSummary>, OxideError> {
            Ok(self.namespaces.clone())
        }

        async fn list_pods(&self, namespace: &str) -> Result<Vec<PodSummary>, OxideError> {
            Ok(self
                .pods
                .iter()
                .filter(|pod| pod.namespace == namespace)
                .cloned()
                .collect())
        }

        async fn log_stream(&self, _query: &LogQuery) -> Result<LogStream, OxideError> {
            Ok(Box::pin(futures_util::stream::iter(vec![
                Ok("line one".to_string()),
                Ok("line two".to_string()),
            ])))
        }

        async fn pod_manifest(&self, namespace: &str, name: &str) -> Result<String, OxideError> {
            Ok(format!(
                "apiVersion: v1\nkind: Pod\nmetadata:\n  name: {name}\n  namespace: {namespace}\n"
            ))
        }

        async fn pod_detail(&self, namespace: &str, name: &str) -> Result<PodDetail, OxideError> {
            Ok(PodDetail {
                name: name.to_string(),
                namespace: namespace.to_string(),
                phase: "Running".to_string(),
                node: Some("node-a".to_string()),
                pod_ip: Some("10.0.0.12".to_string()),
                host_ip: Some("10.0.0.2".to_string()),
                qos_class: Some("Burstable".to_string()),
                start_time: None,
                owner: Some(oxidelens_core::PodOwner {
                    kind: "ReplicaSet".to_string(),
                    name: "api-6c9".to_string(),
                }),
                labels: Default::default(),
                containers: vec![oxidelens_core::PodContainerDetail {
                    name: "api".to_string(),
                    image: "api:1".to_string(),
                    ready: true,
                    restart_count: 0,
                    state: "Running".to_string(),
                    started_at: None,
                }],
                conditions: Vec::new(),
                events: Vec::new(),
            })
        }

        async fn accessibility(&self) -> Result<ClusterAccessibility, OxideError> {
            Ok(ClusterAccessibility {
                is_admin: false,
                is_global_watch_enabled: false,
                allowed_namespaces: vec!["team-dev".to_string()],
                known_resources: vec![oxidelens_core::KubeApiResource {
                    kind: "Pod".to_string(),
                    group: String::new(),
                    version: "v1".to_string(),
                    api_name: "pods".to_string(),
                    namespaced: true,
                }],
                resources_to_show: vec!["pods".to_string()],
            })
        }

        async fn api_request(&self, request: &ApiRequest) -> Result<ApiResponse, OxideError> {
            Ok(ApiResponse {
                status: 200,
                content_type: Some("application/json".to_string()),
                body: request.path.as_bytes().to_vec(),
            })
        }

        async fn api_stream(&self, request: &ApiRequest) -> Result<ApiStream, OxideError> {
            Ok(ApiStream {
                status: 200,
                content_type: Some("application/json".to_string()),
                body: Box::pin(futures_util::stream::iter(vec![Ok(request
                    .path
                    .as_bytes()
                    .to_vec())])),
            })
        }
    }

    fn log_query() -> LogQuery {
        LogQuery {
            namespace: "team-dev".to_string(),
            pod: "api-0".to_string(),
            container: None,
            follow: true,
        }
    }

    fn candidate(context: &str, path: &str) -> ClusterCandidate {
        ClusterCandidate {
            id: ClusterId::new(format!("{path}::{context}")),
            context_name: context.to_string(),
            cluster_name: format!("{context}-cluster"),
            user_name: None,
            namespace: None,
            server: None,
            kubeconfig_path: PathBuf::from(path),
        }
    }

    fn service() -> ClusterService {
        let loader = FakeLoader {
            candidates: vec![candidate("dev", "/tmp/config")],
            error: None,
        };
        let api = FakeApi {
            namespaces: vec![NamespaceSummary {
                name: "team-dev".to_string(),
                phase: Some("Active".to_string()),
            }],
            pods: vec![PodSummary {
                name: "api-0".to_string(),
                namespace: "team-dev".to_string(),
                phase: "Running".to_string(),
                ready_containers: 1,
                total_containers: 1,
                containers: vec!["api".to_string()],
                restarts: 0,
                node: Some("node-a".to_string()),
            }],
        };

        ClusterService::new(
            Arc::new(loader),
            Arc::new(FakeConnector { api: Arc::new(api) }),
        )
    }

    #[tokio::test]
    async fn lists_clusters_sorted_by_name_then_path() {
        let loader = FakeLoader {
            candidates: vec![
                candidate("prod", "/b"),
                candidate("dev", "/b"),
                candidate("dev", "/a"),
            ],
            error: None,
        };
        let service = ClusterService::new(
            Arc::new(loader),
            Arc::new(FakeConnector {
                api: Arc::new(FakeApi {
                    namespaces: Vec::new(),
                    pods: Vec::new(),
                }),
            }),
        );

        let clusters = service.list_clusters().await.unwrap();

        let keys: Vec<_> = clusters
            .iter()
            .map(|cluster| {
                (
                    cluster.context_name.as_str(),
                    cluster.kubeconfig_path.as_path(),
                )
            })
            .collect();
        assert_eq!(
            keys,
            [
                ("dev", PathBuf::from("/a").as_path()),
                ("dev", PathBuf::from("/b").as_path()),
                ("prod", PathBuf::from("/b").as_path()),
            ]
        );
    }

    #[tokio::test]
    async fn propagates_loader_errors() {
        let loader = FakeLoader {
            candidates: Vec::new(),
            error: Some(OxideError::NotFound("no kubeconfig".to_string())),
        };
        let service = ClusterService::new(
            Arc::new(loader),
            Arc::new(FakeConnector {
                api: Arc::new(FakeApi {
                    namespaces: Vec::new(),
                    pods: Vec::new(),
                }),
            }),
        );

        let error = service.list_clusters().await.unwrap_err();

        assert_eq!(error.message(), "no kubeconfig");
    }

    #[tokio::test]
    async fn connects_lists_resources_and_disconnects() {
        let service = service();
        let id = ClusterId::new(CLUSTER_ID);

        let snapshot = service.connect(&id).await.unwrap();
        assert_eq!(snapshot.server_version, "v1.33.0");
        assert_eq!(service.connections().await.len(), 1);

        let namespaces = service.list_namespaces(&id).await.unwrap();
        assert_eq!(namespaces[0].name, "team-dev");

        let pods = service.list_pods(&id, "team-dev").await.unwrap();
        assert_eq!(pods.len(), 1);
        assert_eq!(pods[0].name, "api-0");
        assert!(service.list_pods(&id, "other").await.unwrap().is_empty());

        service.disconnect(&id).await;
        assert!(service.connections().await.is_empty());

        let error = service.list_namespaces(&id).await.unwrap_err();
        assert_eq!(
            error.message(),
            "cluster \"/tmp/config::dev\" is not connected"
        );
    }

    fn api_request(method: &str, path: &str) -> ApiRequest {
        ApiRequest {
            method: method.to_string(),
            path: path.to_string(),
            content_type: None,
            body: None,
        }
    }

    #[tokio::test]
    async fn forwards_api_requests_to_the_connected_cluster() {
        let service = service();
        let id = ClusterId::new(CLUSTER_ID);
        service.connect(&id).await.unwrap();

        let response = service
            .api_request(&id, &api_request("GET", "/api/v1/namespaces/team-dev/pods"))
            .await
            .unwrap();

        assert_eq!(response.status, 200);
        assert_eq!(response.content_type.as_deref(), Some("application/json"));
        assert_eq!(
            String::from_utf8(response.body).unwrap(),
            "/api/v1/namespaces/team-dev/pods"
        );
    }

    #[tokio::test]
    async fn forwards_long_lived_api_requests() {
        let service = service();
        let id = ClusterId::new(CLUSTER_ID);
        service.connect(&id).await.unwrap();

        let mut stream = service
            .api_stream(&id, &api_request("GET", "/api/v1/pods?watch=1"))
            .await
            .unwrap();

        assert_eq!(stream.status, 200);

        use futures_util::StreamExt as _;

        let chunk = stream.body.next().await.unwrap().unwrap();
        assert_eq!(String::from_utf8(chunk).unwrap(), "/api/v1/pods?watch=1");
    }

    #[tokio::test]
    async fn caches_accessibility_with_the_connection() {
        let service = service();
        let id = ClusterId::new(CLUSTER_ID);

        assert!(service.accessibility(&id).await.is_none());

        service.connect(&id).await.unwrap();
        assert!(service.accessibility(&id).await.is_none());

        let accessibility = service.refresh_accessibility(&id).await.unwrap();
        assert_eq!(accessibility.allowed_namespaces, ["team-dev"]);
        assert_eq!(accessibility.resources_to_show, ["pods"]);

        let cached = service.accessibility(&id).await.unwrap();
        assert_eq!(cached.known_resources.len(), 1);

        service.disconnect(&id).await;
        assert!(service.accessibility(&id).await.is_none());
    }

    #[tokio::test]
    async fn rejects_invalid_proxied_requests_before_connecting() {
        let service = service();
        let id = ClusterId::new(CLUSTER_ID);

        let error = service
            .api_request(&id, &api_request("GET", "https://evil.example.test/api"))
            .await
            .unwrap_err();

        assert_eq!(error.kind(), oxidelens_core::ErrorKind::InvalidInput);
    }

    #[tokio::test]
    async fn proxied_requests_need_a_connected_cluster() {
        let service = service();

        let error = service
            .api_request(
                &ClusterId::new(CLUSTER_ID),
                &api_request("GET", "/api/v1/pods"),
            )
            .await
            .unwrap_err();

        assert_eq!(
            error.message(),
            "cluster \"/tmp/config::dev\" is not connected"
        );
    }

    #[tokio::test]
    async fn rejects_unknown_cluster_ids() {
        let service = service();
        let error = service
            .connect(&ClusterId::new("/tmp/config::missing"))
            .await
            .unwrap_err();

        assert_eq!(
            error.message(),
            "cluster context \"/tmp/config::missing\" was not found"
        );
    }

    #[tokio::test]
    async fn rejects_empty_namespace() {
        let service = service();
        let id = ClusterId::new(CLUSTER_ID);
        service.connect(&id).await.unwrap();

        let error = service.list_pods(&id, "  ").await.unwrap_err();

        assert_eq!(error.message(), "namespace must not be empty");
    }

    #[tokio::test]
    async fn returns_pod_manifest() {
        let service = service();
        let id = ClusterId::new(CLUSTER_ID);
        service.connect(&id).await.unwrap();

        let yaml = service
            .pod_manifest(&id, "team-dev", "api-0")
            .await
            .unwrap();

        assert!(yaml.contains("kind: Pod"));
        assert!(yaml.contains("name: api-0"));
        assert!(yaml.contains("namespace: team-dev"));
    }

    #[tokio::test]
    async fn rejects_empty_manifest_arguments() {
        let service = service();
        let id = ClusterId::new(CLUSTER_ID);
        service.connect(&id).await.unwrap();

        let error = service
            .pod_manifest(&id, "team-dev", " ")
            .await
            .unwrap_err();

        assert_eq!(error.message(), "namespace and pod must not be empty");
    }

    #[tokio::test]
    async fn returns_pod_detail() {
        let service = service();
        let id = ClusterId::new(CLUSTER_ID);
        service.connect(&id).await.unwrap();

        let detail = service.pod_detail(&id, "team-dev", "api-0").await.unwrap();

        assert_eq!(detail.name, "api-0");
        assert_eq!(detail.phase, "Running");
        assert_eq!(detail.containers.len(), 1);
        assert_eq!(
            detail.owner.as_ref().map(|owner| owner.name.as_str()),
            Some("api-6c9")
        );
    }

    #[tokio::test]
    async fn rejects_empty_detail_arguments() {
        let service = service();
        let id = ClusterId::new(CLUSTER_ID);
        service.connect(&id).await.unwrap();

        let error = service.pod_detail(&id, "team-dev", "").await.unwrap_err();

        assert_eq!(error.message(), "namespace and pod must not be empty");
    }

    #[tokio::test]
    async fn streams_log_lines_and_stops_the_session() {
        use futures_util::StreamExt;

        let service = service();
        let id = ClusterId::new(CLUSTER_ID);
        service.connect(&id).await.unwrap();

        let mut session = service
            .open_logs(&id, "stream-1".to_string(), log_query())
            .await
            .unwrap();

        assert_eq!(session.stream.next().await.unwrap().unwrap(), "line one");
        assert_eq!(session.stream.next().await.unwrap().unwrap(), "line two");
        assert!(session.stream.next().await.is_none());

        service.close_logs("stream-1").await;
        assert!(session.cancellation.is_cancelled());
    }

    #[tokio::test]
    async fn reusing_a_stream_id_cancels_the_previous_stream() {
        let service = service();
        let id = ClusterId::new(CLUSTER_ID);
        service.connect(&id).await.unwrap();

        let first = service
            .open_logs(&id, "stream-1".to_string(), log_query())
            .await
            .unwrap();
        let _second = service
            .open_logs(&id, "stream-1".to_string(), log_query())
            .await
            .unwrap();

        assert!(first.cancellation.is_cancelled());
    }

    #[tokio::test]
    async fn disconnecting_cancels_cluster_log_streams() {
        let service = service();
        let id = ClusterId::new(CLUSTER_ID);
        service.connect(&id).await.unwrap();
        let session = service
            .open_logs(&id, "stream-1".to_string(), log_query())
            .await
            .unwrap();

        service.disconnect(&id).await;

        assert!(session.cancellation.is_cancelled());
    }

    #[tokio::test]
    async fn rejects_invalid_log_queries() {
        let service = service();
        let id = ClusterId::new(CLUSTER_ID);
        service.connect(&id).await.unwrap();

        let empty_stream = service
            .open_logs(&id, "  ".to_string(), log_query())
            .await
            .unwrap_err();
        assert_eq!(empty_stream.message(), "log stream id must not be empty");

        let empty_pod = service
            .open_logs(
                &id,
                "stream-1".to_string(),
                LogQuery {
                    namespace: "team-dev".to_string(),
                    pod: "  ".to_string(),
                    container: None,
                    follow: true,
                },
            )
            .await
            .unwrap_err();
        assert_eq!(empty_pod.message(), "namespace and pod must not be empty");
    }

    #[tokio::test]
    async fn removes_duplicate_identifiers() {
        let duplicate = candidate("dev", "/a");
        let loader = FakeLoader {
            candidates: vec![duplicate.clone(), duplicate],
            error: None,
        };
        let service = ClusterService::new(
            Arc::new(loader),
            Arc::new(FakeConnector {
                api: Arc::new(FakeApi {
                    namespaces: Vec::new(),
                    pods: Vec::new(),
                }),
            }),
        );

        let clusters = service.list_clusters().await.unwrap();

        assert_eq!(clusters.len(), 1);
    }
}
