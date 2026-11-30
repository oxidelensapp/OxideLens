use std::{
    collections::{BTreeMap, HashMap, HashSet},
    path::{Path, PathBuf},
    sync::Arc,
};

use async_trait::async_trait;
use futures_util::{StreamExt, io::AsyncBufReadExt, stream};
use http::{Request, header, header::HeaderMap};
use http_body_util::BodyExt;
use k8s_openapi::api::core::v1::{ContainerStatus, Event, Namespace, Pod};
use kube::{
    Client,
    api::{Api, ListParams, LogParams},
    client::Body,
    config::{Config, KubeConfigOptions, Kubeconfig, KubeconfigError},
};
use oxidelens_core::{
    ApiRequest, ApiResponse, ApiStream, ClusterAccessibility, ClusterApi, ClusterCandidate,
    ClusterConnector, LogQuery, LogStream, NamespaceSummary, OxideError, PodCondition,
    PodContainerDetail, PodDetail, PodEvent, PodOwner, PodSummary, is_watch_path,
};

use crate::kubeconfig::resolve_kubeconfig_paths;

/// Connects to clusters with `kube-rs`.
///
/// The connector merges the candidate's kubeconfig file with the other files in
/// the configured path list, so a context can reference a cluster or user
/// declared in a different file. The candidate's own file wins when names
/// collide.
#[derive(Clone, Debug)]
pub struct KubeClusterConnector {
    paths: Vec<PathBuf>,
}

impl KubeClusterConnector {
    /// Builds a connector from the process environment.
    pub fn from_env() -> Self {
        Self {
            paths: resolve_kubeconfig_paths(
                std::env::var_os("KUBECONFIG"),
                std::env::var_os("HOME").map(PathBuf::from),
            ),
        }
    }

    /// Builds a connector over an explicit list of kubeconfig files.
    pub fn with_paths(paths: impl IntoIterator<Item = PathBuf>) -> Self {
        Self {
            paths: paths.into_iter().collect(),
        }
    }
}

#[async_trait]
impl ClusterConnector for KubeClusterConnector {
    async fn connect(
        &self,
        candidate: &ClusterCandidate,
    ) -> Result<Arc<dyn ClusterApi>, OxideError> {
        let paths = self.paths.clone();
        let current = candidate.kubeconfig_path.clone();
        let kubeconfig = tokio::task::spawn_blocking(move || load_merged(&paths, &current))
            .await
            .map_err(|error| {
                OxideError::internal(format!("kubeconfig merge task failed: {error}"))
            })??;

        let options = KubeConfigOptions {
            context: Some(candidate.context_name.clone()),
            ..KubeConfigOptions::default()
        };
        let config = Config::from_custom_kubeconfig(kubeconfig, &options)
            .await
            .map_err(map_kubeconfig_error)?;
        let client = Client::try_from(config).map_err(|error| {
            OxideError::unavailable(format!("failed to create client: {error}"))
        })?;

        Ok(Arc::new(KubeClusterApi {
            client,
            default_namespace: candidate.namespace.clone(),
        }))
    }
}

struct KubeClusterApi {
    client: Client,
    /// Namespace of the kubeconfig context, used when namespace listing is
    /// forbidden and accessibility falls back to a single namespace.
    default_namespace: Option<String>,
}

#[async_trait]
impl ClusterApi for KubeClusterApi {
    async fn server_version(&self) -> Result<String, OxideError> {
        let info = self
            .client
            .apiserver_version()
            .await
            .map_err(map_api_error)?;

        Ok(info.git_version)
    }

    async fn list_namespaces(&self) -> Result<Vec<NamespaceSummary>, OxideError> {
        let api: Api<Namespace> = Api::all(self.client.clone());
        let list = api
            .list(&ListParams::default())
            .await
            .map_err(map_api_error)?;
        let mut namespaces: Vec<_> = list.items.into_iter().map(namespace_summary).collect();

        namespaces.sort_by(|left, right| left.name.cmp(&right.name));

        Ok(namespaces)
    }

    async fn list_pods(&self, namespace: &str) -> Result<Vec<PodSummary>, OxideError> {
        let api: Api<Pod> = Api::namespaced(self.client.clone(), namespace);
        let list = api
            .list(&ListParams::default())
            .await
            .map_err(map_api_error)?;
        let mut pods: Vec<_> = list.items.into_iter().filter_map(pod_summary).collect();

        pods.sort_by(|left, right| left.name.cmp(&right.name));

        Ok(pods)
    }

    async fn log_stream(&self, query: &LogQuery) -> Result<LogStream, OxideError> {
        let api: Api<Pod> = Api::namespaced(self.client.clone(), &query.namespace);
        let params = LogParams {
            container: query.container.clone(),
            follow: query.follow,
            tail_lines: Some(500),
            ..LogParams::default()
        };
        let reader = api
            .log_stream(&query.pod, &params)
            .await
            .map_err(map_api_error)?;
        let lines = Box::pin(reader.lines());

        let stream = stream::unfold(Some(lines), |state| async move {
            let mut lines = state?;

            match lines.next().await {
                Some(Ok(line)) => Some((Ok(line), Some(lines))),
                Some(Err(error)) => Some((
                    Err(OxideError::unavailable(format!(
                        "pod log stream failed: {error}"
                    ))),
                    None,
                )),
                None => None,
            }
        });

        Ok(Box::pin(stream))
    }

    async fn pod_manifest(&self, namespace: &str, name: &str) -> Result<String, OxideError> {
        let api: Api<Pod> = Api::namespaced(self.client.clone(), namespace);
        let pod = api.get(name).await.map_err(map_api_error)?;

        pod_to_yaml(&pod)
    }

    async fn pod_detail(&self, namespace: &str, name: &str) -> Result<PodDetail, OxideError> {
        let api: Api<Pod> = Api::namespaced(self.client.clone(), namespace);
        let pod = api.get(name).await.map_err(map_api_error)?;
        let events = pod_events(&self.client, namespace, &pod)
            .await
            .unwrap_or_default();

        Ok(render_pod_detail(pod, events))
    }

    async fn accessibility(&self) -> Result<ClusterAccessibility, OxideError> {
        crate::access::detect(&self.client, self.default_namespace.as_deref()).await
    }

    async fn api_request(&self, request: &ApiRequest) -> Result<ApiResponse, OxideError> {
        let response = self
            .client
            .send(proxied_request(request)?)
            .await
            .map_err(map_api_error)?;
        let status = response.status().as_u16();
        let content_type = content_type(response.headers());
        let body = response
            .into_body()
            .collect_bytes()
            .await
            .map_err(map_api_error)?
            .to_vec();

        Ok(ApiResponse {
            status,
            content_type,
            body,
        })
    }

    async fn api_stream(&self, request: &ApiRequest) -> Result<ApiStream, OxideError> {
        let response = self
            .client
            .send(proxied_request(request)?)
            .await
            .map_err(map_api_error)?;
        let status = response.status().as_u16();
        let content_type = content_type(response.headers());
        let body = response.into_body().into_data_stream().map(|chunk| {
            chunk.map(|bytes| bytes.to_vec()).map_err(|error| {
                OxideError::unavailable(format!("Kubernetes API stream failed: {error}"))
            })
        });

        Ok(ApiStream {
            status,
            content_type,
            body: Box::pin(body),
        })
    }
}

/// Builds an authenticated request for the proxy.
///
/// The URI carries only a path and query: kube's client joins it with the
/// cluster's server address and attaches the connection's credentials, so the
/// renderer can name neither the host nor the token.
fn proxied_request(request: &ApiRequest) -> Result<Request<Body>, OxideError> {
    request.validate()?;

    let method = request.method.trim().to_ascii_uppercase();
    let mut builder = Request::builder()
        .method(method.as_str())
        .uri(request.path.as_str());

    if let Some(content_type) = &request.content_type {
        builder = builder.header(header::CONTENT_TYPE, content_type.as_str());
    }

    // Watches must not be compressed: the client decodes a single gzip member
    // while the API server can frame a watch stream as several.
    if is_watch_path(&request.path) {
        builder = builder.header(header::ACCEPT_ENCODING, "identity");
    }

    let body = request.body.clone().map_or_else(Body::empty, Body::from);

    builder.body(body).map_err(|error| {
        OxideError::invalid_input(format!("invalid proxied Kubernetes request: {error}"))
    })
}

fn content_type(headers: &HeaderMap) -> Option<String> {
    headers
        .get(header::CONTENT_TYPE)
        .and_then(|value| value.to_str().ok())
        .map(str::to_owned)
}

/// Lists events for the pod, newest first and capped for the UI.
///
/// Event read failures are intentionally swallowed by the caller: listing
/// events needs a separate RBAC grant, and a pod's details are still useful
/// without them.
async fn pod_events(
    client: &Client,
    namespace: &str,
    pod: &Pod,
) -> Result<Vec<PodEvent>, OxideError> {
    let Some(uid) = pod.metadata.uid.as_deref() else {
        return Ok(Vec::new());
    };
    let api: Api<Event> = Api::namespaced(client.clone(), namespace);
    let params = ListParams::default().fields(&format!("involvedObject.uid={uid}"));
    let list = api.list(&params).await.map_err(map_api_error)?;
    let mut events: Vec<PodEvent> = list.items.into_iter().map(pod_event).collect();

    events.sort_by(|left, right| right.last_timestamp.cmp(&left.last_timestamp));
    events.truncate(50);

    Ok(events)
}

fn pod_event(event: Event) -> PodEvent {
    let count = event.count.unwrap_or(1).max(0) as u32;
    let last_timestamp = event
        .last_timestamp
        .map(|time| time.0.to_string())
        .or_else(|| event.event_time.map(|time| time.0.to_string()))
        .or_else(|| {
            event
                .series
                .and_then(|series| series.last_observed_time)
                .map(|time| time.0.to_string())
        });

    PodEvent {
        event_type: event.type_.unwrap_or_else(|| "Normal".to_string()),
        reason: event.reason.unwrap_or_default(),
        message: event.message.unwrap_or_default(),
        count,
        last_timestamp,
    }
}

fn render_pod_detail(pod: Pod, events: Vec<PodEvent>) -> PodDetail {
    let Pod {
        metadata,
        spec,
        status,
    } = pod;
    let status = status.unwrap_or_default();
    let spec = spec.unwrap_or_default();

    let labels: BTreeMap<String, String> =
        metadata.labels.unwrap_or_default().into_iter().collect();
    let owner = metadata
        .owner_references
        .and_then(|references| references.into_iter().next())
        .map(|reference| PodOwner {
            kind: reference.kind,
            name: reference.name,
        });
    let container_statuses: HashMap<String, ContainerStatus> = status
        .container_statuses
        .unwrap_or_default()
        .into_iter()
        .map(|container| (container.name.clone(), container))
        .collect();
    let containers = spec
        .containers
        .into_iter()
        .map(|container| {
            let state = container_statuses.get(&container.name);
            let (ready, restart_count, state, started_at) = container_state(state);

            PodContainerDetail {
                name: container.name,
                image: container.image.unwrap_or_default(),
                ready,
                restart_count,
                state,
                started_at,
            }
        })
        .collect();
    let conditions = status
        .conditions
        .unwrap_or_default()
        .into_iter()
        .map(|condition| PodCondition {
            kind: condition.type_,
            status: condition.status,
            reason: condition.reason,
            message: condition.message,
            last_transition_time: condition
                .last_transition_time
                .map(|time| time.0.to_string()),
        })
        .collect();

    PodDetail {
        name: metadata.name.unwrap_or_default(),
        namespace: metadata.namespace.unwrap_or_else(|| "default".to_string()),
        phase: status.phase.unwrap_or_else(|| "Unknown".to_string()),
        node: spec.node_name,
        pod_ip: status.pod_ip,
        host_ip: status.host_ip,
        qos_class: status.qos_class,
        start_time: status.start_time.map(|time| time.0.to_string()),
        owner,
        labels,
        containers,
        conditions,
        events,
    }
}

fn container_state(status: Option<&ContainerStatus>) -> (bool, u32, String, Option<String>) {
    let Some(status) = status else {
        return (false, 0, "Waiting".to_string(), None);
    };
    let restart_count = status.restart_count.max(0) as u32;
    let Some(state) = &status.state else {
        return (status.ready, restart_count, "Unknown".to_string(), None);
    };

    if let Some(running) = &state.running {
        (
            status.ready,
            restart_count,
            "Running".to_string(),
            running.started_at.as_ref().map(|time| time.0.to_string()),
        )
    } else if let Some(waiting) = &state.waiting {
        let reason = waiting.reason.as_deref().unwrap_or("Unknown");
        (
            status.ready,
            restart_count,
            format!("Waiting: {reason}"),
            None,
        )
    } else if let Some(terminated) = &state.terminated {
        let reason = terminated.reason.as_deref().unwrap_or("Unknown");
        let state = match terminated.exit_code {
            code if code != 0 => format!("Terminated: {reason} (exit {code})"),
            _ => format!("Terminated: {reason}"),
        };
        (
            status.ready,
            restart_count,
            state,
            terminated
                .started_at
                .as_ref()
                .map(|time| time.0.to_string()),
        )
    } else {
        (status.ready, restart_count, "Unknown".to_string(), None)
    }
}

fn namespace_summary(namespace: Namespace) -> NamespaceSummary {
    NamespaceSummary {
        name: namespace.metadata.name.unwrap_or_default(),
        phase: namespace.status.and_then(|status| status.phase),
    }
}

fn pod_summary(pod: Pod) -> Option<PodSummary> {
    let name = pod.metadata.name?;
    let namespace = pod
        .metadata
        .namespace
        .unwrap_or_else(|| "default".to_string());
    let status = pod.status.unwrap_or_default();
    let containers = status.container_statuses.unwrap_or_default();
    let total_containers = containers.len() as u32;
    let ready_containers = containers
        .iter()
        .filter(|container| container.ready)
        .count() as u32;
    let restarts = containers
        .iter()
        .map(|container| container.restart_count.max(0) as u32)
        .sum();
    let (containers, node) = match pod.spec {
        Some(spec) => (
            spec.containers
                .into_iter()
                .map(|container| container.name)
                .collect(),
            spec.node_name,
        ),
        None => (Vec::new(), None),
    };

    Some(PodSummary {
        name,
        namespace,
        phase: status.phase.unwrap_or_else(|| "Unknown".to_string()),
        ready_containers,
        total_containers,
        containers,
        restarts,
        node,
    })
}

fn pod_to_yaml(pod: &Pod) -> Result<String, OxideError> {
    let mut value = serde_json::to_value(pod)
        .map_err(|error| OxideError::internal(format!("failed to encode pod: {error}")))?;

    if let serde_json::Value::Object(object) = &mut value {
        object.insert(
            "apiVersion".to_string(),
            serde_json::Value::String("v1".to_string()),
        );
        object.insert(
            "kind".to_string(),
            serde_json::Value::String("Pod".to_string()),
        );
    }

    serde_saphyr::to_string(&value)
        .map_err(|error| OxideError::internal(format!("failed to render pod YAML: {error}")))
}

fn load_merged(paths: &[PathBuf], current: &Path) -> Result<Kubeconfig, OxideError> {
    let mut merged = Kubeconfig::read_from(current).map_err(|error| {
        OxideError::internal(format!(
            "failed to read kubeconfig {}: {error}",
            current.display()
        ))
    })?;

    let mut cluster_names: HashSet<String> = merged
        .clusters
        .iter()
        .map(|cluster| cluster.name.clone())
        .collect();
    let mut user_names: HashSet<String> = merged
        .auth_infos
        .iter()
        .map(|user| user.name.clone())
        .collect();

    for path in paths
        .iter()
        .filter(|path| path.is_file() && path.as_path() != current)
    {
        let other = Kubeconfig::read_from(path).map_err(|error| {
            OxideError::internal(format!(
                "failed to read kubeconfig {}: {error}",
                path.display()
            ))
        })?;

        for cluster in other.clusters {
            if cluster_names.insert(cluster.name.clone()) {
                merged.clusters.push(cluster);
            }
        }

        for user in other.auth_infos {
            if user_names.insert(user.name.clone()) {
                merged.auth_infos.push(user);
            }
        }
    }

    Ok(merged)
}

fn map_kubeconfig_error(error: KubeconfigError) -> OxideError {
    match &error {
        KubeconfigError::LoadContext(_) | KubeconfigError::LoadClusterOfContext(_) => {
            OxideError::NotFound(format!("failed to load kubeconfig context: {error}"))
        }
        _ => OxideError::Unavailable(format!("failed to build Kubernetes config: {error}")),
    }
}

fn map_api_error(error: kube::Error) -> OxideError {
    if let kube::Error::Api(response) = &error {
        return match response.code {
            401 | 403 => OxideError::Unauthorized(format!(
                "Kubernetes API rejected the request: {}",
                response.message
            )),
            404 => OxideError::NotFound(format!(
                "Kubernetes API resource not found: {}",
                response.message
            )),
            code => OxideError::Unavailable(format!(
                "Kubernetes API error ({code}): {}",
                response.message
            )),
        };
    }

    OxideError::Unavailable(format!("Kubernetes API request failed: {error}"))
}

#[cfg(test)]
mod tests {
    use std::io::Write;

    use super::*;

    fn write_config(directory: &tempfile::TempDir, name: &str, contents: &str) -> PathBuf {
        let path = directory.path().join(name);
        let mut file = std::fs::File::create(&path).unwrap();
        file.write_all(contents.as_bytes()).unwrap();
        path
    }

    const CURRENT: &str = r#"
apiVersion: v1
kind: Config
clusters: []
contexts:
  - name: dev
    context:
      cluster: shared
      user: dev-user
users:
  - name: dev-user
    user:
      token: dev-token
"#;

    const SHARED: &str = r#"
apiVersion: v1
kind: Config
clusters:
  - name: shared
    cluster:
      server: https://shared.example.test:6443
contexts: []
users: []
"#;

    #[test]
    fn merges_cluster_declared_in_another_file() {
        let current_dir = tempfile::tempdir().unwrap();
        let shared_dir = tempfile::tempdir().unwrap();
        let current = write_config(&current_dir, "current", CURRENT);
        let shared = write_config(&shared_dir, "shared", SHARED);

        let merged = load_merged(&[current.clone(), shared], &current).unwrap();

        assert_eq!(merged.contexts.len(), 1);
        assert_eq!(merged.clusters.len(), 1);
        assert_eq!(merged.clusters[0].name, "shared");
        assert_eq!(merged.auth_infos.len(), 1);
    }

    #[test]
    fn candidate_file_wins_on_name_collision() {
        let current_dir = tempfile::tempdir().unwrap();
        let shared_dir = tempfile::tempdir().unwrap();
        let current = write_config(&current_dir, "current", CURRENT);
        let shared = write_config(&shared_dir, "shared", SHARED);

        let merged = load_merged(&[shared, current.clone()], &current).unwrap();

        assert_eq!(merged.clusters.len(), 1);
        assert_eq!(merged.auth_infos.len(), 1);
    }

    #[test]
    fn missing_current_file_is_an_error() {
        let directory = tempfile::tempdir().unwrap();

        let error = load_merged(&[], &directory.path().join("missing")).unwrap_err();

        assert_eq!(error.kind(), oxidelens_core::ErrorKind::Internal);
    }

    #[test]
    fn summarises_pod_readiness_and_restarts() {
        let pod: Pod = serde_json::from_value(serde_json::json!({
            "metadata": { "name": "api-0", "namespace": "team-dev" },
            "spec": {
                "nodeName": "node-a",
                "containers": [
                    { "name": "api", "image": "api:1" },
                    { "name": "sidecar", "image": "proxy:1" }
                ]
            },
            "status": {
                "phase": "Running",
                "containerStatuses": [
                    { "name": "api", "image": "api:1", "imageID": "sha256:a", "ready": true, "restartCount": 2 },
                    { "name": "sidecar", "image": "proxy:1", "imageID": "sha256:b", "ready": false, "restartCount": 1 }
                ]
            }
        }))
        .unwrap();

        let summary = pod_summary(pod).unwrap();

        assert_eq!(summary.name, "api-0");
        assert_eq!(summary.namespace, "team-dev");
        assert_eq!(summary.phase, "Running");
        assert_eq!(summary.ready_containers, 1);
        assert_eq!(summary.total_containers, 2);
        assert_eq!(summary.containers, ["api", "sidecar"]);
        assert_eq!(summary.restarts, 3);
        assert_eq!(summary.node.as_deref(), Some("node-a"));
    }

    #[test]
    fn defaults_missing_pod_fields() {
        let pod: Pod = serde_json::from_value(serde_json::json!({
            "metadata": { "name": "pending-0" }
        }))
        .unwrap();

        let summary = pod_summary(pod).unwrap();

        assert_eq!(summary.namespace, "default");
        assert_eq!(summary.phase, "Unknown");
        assert_eq!(summary.total_containers, 0);
        assert!(summary.containers.is_empty());
        assert_eq!(summary.node, None);
    }

    #[test]
    fn skips_pods_without_a_name() {
        let pod: Pod = serde_json::from_value(serde_json::json!({ "metadata": {} })).unwrap();

        assert!(pod_summary(pod).is_none());
    }

    #[test]
    fn renders_pod_detail_from_status_and_metadata() {
        let pod: Pod = serde_json::from_value(serde_json::json!({
            "metadata": {
                "name": "api-0",
                "namespace": "team-dev",
                "uid": "pod-uid",
                "labels": { "app": "api" },
                "ownerReferences": [
                    { "apiVersion": "apps/v1", "kind": "ReplicaSet", "name": "api-6c9", "uid": "rs-uid" }
                ]
            },
            "spec": {
                "nodeName": "node-a",
                "containers": [
                    { "name": "api", "image": "api:1" },
                    { "name": "sidecar", "image": "proxy:1" }
                ]
            },
            "status": {
                "phase": "Running",
                "podIP": "10.0.0.12",
                "hostIP": "10.0.0.2",
                "qosClass": "Burstable",
                "startTime": "2026-11-30T10:00:00Z",
                "conditions": [
                    {
                        "type": "Ready",
                        "status": "True",
                        "reason": "ContainersReady",
                        "lastTransitionTime": "2026-11-30T10:00:05Z"
                    }
                ],
                "containerStatuses": [
                    {
                        "name": "api",
                        "image": "api:1",
                        "imageID": "sha256:a",
                        "ready": true,
                        "restartCount": 1,
                        "state": { "running": { "startedAt": "2026-11-30T10:00:03Z" } }
                    },
                    {
                        "name": "sidecar",
                        "image": "proxy:1",
                        "imageID": "sha256:b",
                        "ready": false,
                        "restartCount": 0,
                        "state": { "waiting": { "reason": "ImagePullBackOff" } }
                    }
                ]
            }
        }))
        .unwrap();
        let events = vec![PodEvent {
            event_type: "Warning".to_string(),
            reason: "Failed".to_string(),
            message: "Failed to pull image".to_string(),
            count: 2,
            last_timestamp: Some("2026-11-30T10:01:00Z".to_string()),
        }];

        let detail = render_pod_detail(pod, events);

        assert_eq!(detail.name, "api-0");
        assert_eq!(detail.phase, "Running");
        assert_eq!(detail.node.as_deref(), Some("node-a"));
        assert_eq!(detail.pod_ip.as_deref(), Some("10.0.0.12"));
        assert_eq!(detail.labels.get("app").map(String::as_str), Some("api"));
        assert_eq!(
            detail.owner.as_ref().map(|owner| owner.kind.as_str()),
            Some("ReplicaSet")
        );
        assert_eq!(detail.containers.len(), 2);
        assert_eq!(detail.containers[0].state, "Running");
        assert_eq!(detail.containers[1].state, "Waiting: ImagePullBackOff");
        assert_eq!(detail.conditions[0].kind, "Ready");
        assert_eq!(detail.events.len(), 1);
    }

    #[test]
    fn defaults_missing_pod_detail_fields() {
        let pod: Pod = serde_json::from_value(serde_json::json!({
            "metadata": { "name": "pending-0" },
            "spec": { "containers": [{ "name": "api" }] }
        }))
        .unwrap();

        let detail = render_pod_detail(pod, Vec::new());

        assert_eq!(detail.namespace, "default");
        assert_eq!(detail.phase, "Unknown");
        assert_eq!(detail.containers[0].state, "Waiting");
        assert!(!detail.containers[0].ready);
        assert!(detail.conditions.is_empty());
    }

    #[test]
    fn renders_pod_manifest_with_type_metadata() {
        let pod: Pod = serde_json::from_value(serde_json::json!({
            "metadata": { "name": "api-0", "namespace": "team-dev" },
            "spec": { "containers": [{ "name": "api", "image": "api:1" }] }
        }))
        .unwrap();

        let yaml = pod_to_yaml(&pod).unwrap();

        assert!(yaml.contains("apiVersion: v1"), "{yaml}");
        assert!(yaml.contains("kind: Pod"), "{yaml}");
        assert!(yaml.contains("name: api-0"), "{yaml}");
    }

    #[test]
    fn summarises_namespace_phase() {
        let namespace: Namespace = serde_json::from_value(serde_json::json!({
            "metadata": { "name": "team-dev" },
            "status": { "phase": "Active" }
        }))
        .unwrap();

        let summary = namespace_summary(namespace);

        assert_eq!(summary.name, "team-dev");
        assert_eq!(summary.phase.as_deref(), Some("Active"));
    }

    #[test]
    fn maps_api_errors_to_domain_kinds() {
        use oxidelens_core::ErrorKind;

        let unauthorized = map_api_error(kube::Error::Api(
            serde_json::from_value(serde_json::json!({
                "status": "Failure",
                "message": "forbidden",
                "reason": "Forbidden",
                "code": 403
            }))
            .unwrap(),
        ));
        assert_eq!(unauthorized.kind(), ErrorKind::Unauthorized);

        let missing = map_api_error(kube::Error::Api(
            serde_json::from_value(serde_json::json!({
                "status": "Failure",
                "message": "not found",
                "reason": "NotFound",
                "code": 404
            }))
            .unwrap(),
        ));
        assert_eq!(missing.kind(), ErrorKind::NotFound);
    }
}
