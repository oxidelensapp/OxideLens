use std::{
    collections::HashSet,
    path::{Path, PathBuf},
    sync::Arc,
};

use async_trait::async_trait;
use futures_util::{StreamExt, io::AsyncBufReadExt, stream};
use k8s_openapi::api::core::v1::{Namespace, Pod};
use kube::{
    Client,
    api::{Api, ListParams, LogParams},
    config::{Config, KubeConfigOptions, Kubeconfig, KubeconfigError},
};
use oxidelens_core::{
    ClusterApi, ClusterCandidate, ClusterConnector, LogQuery, LogStream, NamespaceSummary,
    OxideError, PodSummary,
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

        Ok(Arc::new(KubeClusterApi { client }))
    }
}

struct KubeClusterApi {
    client: Client,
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
