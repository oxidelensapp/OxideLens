//! Helm release reading.
//!
//! Helm stores every revision of a release as a Secret (or, with the
//! `configmap` storage driver, a ConfigMap) labelled `owner=helm`. Reading those
//! objects directly needs no helm binary: the credentials of the connection
//! already list them, and the payload decodes to the release JSON that `helm
//! list`, `helm get` and `helm history` read themselves.
//!
//! Superseded revisions are filtered out by the API server, so a list request
//! downloads one object per release: the label carries the revision number,
//! which is enough to keep the latest one before decoding.

use std::{collections::HashMap, sync::Arc};

use base64::{Engine as _, engine::general_purpose::STANDARD};
use oxidelens_core::{ApiRequest, ApiResponse, ClusterId, OxideError};
use serde::{Deserialize, Serialize};
use serde_json::Value;

use crate::ClusterService;

/// Object kinds helm stores releases in, in the order the shell reads them.
const STORE_KINDS: [&str; 2] = ["secrets", "configmaps"];

/// Objects requested per page.
///
/// A revision can be large (a chart with hundreds of templates easily reaches
/// a megabyte), so the pages stay small enough for a slow connection to answer
/// well inside the request timeout.
const PAGE_SIZE: u32 = 50;

/// First two bytes of a gzip stream, which helm writes unless the release is
/// too small to bother.
const GZIP_MAGIC: [u8; 2] = [0x1f, 0x8b];

/// A release as `helm list` prints it.
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub struct ListedHelmRelease {
    /// Release name.
    pub name: String,
    /// Namespace the release lives in.
    pub namespace: String,
    /// Revision number, as a string because the table sorts it as text.
    pub revision: String,
    /// Time of the last deployment, in the layout Helm stores it.
    pub updated: String,
    /// Status of the latest revision, such as `deployed`.
    pub status: String,
    /// Chart name and version joined with a dash.
    pub chart: String,
    /// Chart application version, empty when the chart declares none.
    pub app_version: String,
}

/// Metadata of the chart a release was installed from.
#[derive(Clone, Debug, Default, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct HelmChartMetadata {
    /// Chart name.
    #[serde(default)]
    pub name: String,
    /// Chart version.
    #[serde(default)]
    pub version: String,
    /// Application version declared by the chart.
    #[serde(default)]
    pub app_version: Option<String>,
}

/// The chart section of a stored release.
#[derive(Clone, Debug, Default, Deserialize)]
pub struct HelmChart {
    /// Chart metadata.
    #[serde(default)]
    pub metadata: HelmChartMetadata,
    /// Default values of the chart.
    #[serde(default)]
    pub values: Option<Value>,
}

/// Status section of a stored release.
#[derive(Clone, Debug, Default, Deserialize, Serialize)]
pub struct HelmReleaseInfo {
    /// Time of the first deployment.
    #[serde(default)]
    pub first_deployed: String,
    /// Time of the last deployment.
    #[serde(default)]
    pub last_deployed: String,
    /// Time the release was deleted, empty while it exists.
    #[serde(default)]
    pub deleted: String,
    /// Description of the revision, such as `Upgrade complete`.
    #[serde(default)]
    pub description: String,
    /// Status of the revision, such as `deployed`.
    #[serde(default)]
    pub status: String,
    /// Notes rendered by the chart.
    #[serde(default)]
    pub notes: String,
}

/// One revision of a release, as helm stores it.
#[derive(Clone, Debug, Deserialize)]
pub struct StoredHelmRelease {
    /// Release name.
    pub name: String,
    /// Namespace the release lives in.
    pub namespace: String,
    /// Revision number.
    pub version: u64,
    /// Status section.
    #[serde(default)]
    pub info: HelmReleaseInfo,
    /// Values the user supplied, without the chart defaults.
    #[serde(default)]
    pub config: Option<Value>,
    /// Rendered Kubernetes manifests.
    #[serde(default)]
    pub manifest: String,
    /// Chart the revision was deployed from.
    #[serde(default)]
    pub chart: HelmChart,
}

impl StoredHelmRelease {
    /// Returns the row `helm list` prints for this revision.
    pub fn listed(&self) -> ListedHelmRelease {
        ListedHelmRelease {
            name: self.name.clone(),
            namespace: self.namespace.clone(),
            revision: self.version.to_string(),
            updated: self.info.last_deployed.clone(),
            status: self.info.status.clone(),
            chart: self.chart_name(),
            app_version: self.chart.metadata.app_version.clone().unwrap_or_default(),
        }
    }

    /// Returns `name-version` of the chart, as `helm list` prints it.
    pub fn chart_name(&self) -> String {
        match (
            self.chart.metadata.name.as_str(),
            self.chart.metadata.version.as_str(),
        ) {
            ("", _) | (_, "") => String::new(),
            (name, version) => format!("{name}-{version}"),
        }
    }
}

/// Everything the release details view shows.
#[derive(Clone, Debug, Serialize)]
pub struct HelmReleaseView {
    /// Release name.
    pub name: String,
    /// Namespace the release lives in.
    pub namespace: String,
    /// Status section.
    pub info: HelmReleaseInfo,
    /// User-supplied values; an empty object when the release has none.
    pub config: Value,
    /// Rendered manifests.
    pub manifest: String,
    /// Revision number.
    pub version: u64,
    /// Objects decoded from the manifest.
    pub resources: Vec<Value>,
    /// The release as the list shows it.
    pub listed: ListedHelmRelease,
}

/// One row of the release history.
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub struct HelmReleaseRevision {
    /// Revision number.
    pub revision: u64,
    /// Time of the deployment.
    pub updated: String,
    /// Status of the revision.
    pub status: String,
    /// Chart name and version.
    pub chart: String,
    /// Chart application version.
    pub app_version: String,
    /// Description recorded for the revision.
    pub description: String,
}

/// Reads Helm releases out of a connected cluster.
pub struct HelmService {
    clusters: Arc<ClusterService>,
}

impl HelmService {
    /// Creates a service over the given cluster connections.
    pub fn new(clusters: Arc<ClusterService>) -> Self {
        Self { clusters }
    }

    /// Lists the latest revision of every release, in `helm list` order.
    ///
    /// `namespace` limits the answer to one namespace; without it the whole
    /// cluster is listed, which is what the release view shows by default.
    pub async fn list_releases(
        &self,
        cluster_id: &ClusterId,
        namespace: Option<&str>,
    ) -> Result<Vec<ListedHelmRelease>, OxideError> {
        let objects = self
            .stored_objects(cluster_id, namespace, None, false)
            .await?;
        let latest = decode(latest_revisions(objects)).await?;

        Ok(latest
            .into_iter()
            .map(|(_, release)| release.listed())
            .collect())
    }

    /// Returns the latest revision of one release with its manifests decoded.
    pub async fn get_release(
        &self,
        cluster_id: &ClusterId,
        namespace: &str,
        name: &str,
    ) -> Result<HelmReleaseView, OxideError> {
        let release = self.latest_release(cluster_id, namespace, name).await?;
        let config = release
            .config
            .clone()
            .unwrap_or(Value::Object(Default::default()));

        Ok(HelmReleaseView {
            name: release.name.clone(),
            namespace: release.namespace.clone(),
            listed: release.listed(),
            info: release.info.clone(),
            manifest: release.manifest.clone(),
            resources: manifest_resources(&release.manifest),
            config,
            version: release.version,
        })
    }

    /// Returns every revision of one release, oldest first.
    pub async fn release_history(
        &self,
        cluster_id: &ClusterId,
        namespace: &str,
        name: &str,
    ) -> Result<Vec<HelmReleaseRevision>, OxideError> {
        let objects = self
            .stored_objects(cluster_id, Some(namespace), Some(name), true)
            .await?;
        let mut revisions = decode(objects)
            .await?
            .into_iter()
            .map(|(_, release)| release)
            .filter(|release| release.name == name && release.namespace == namespace)
            .map(|release| HelmReleaseRevision {
                revision: release.version,
                updated: release.info.last_deployed.clone(),
                status: release.info.status.clone(),
                chart: release.chart_name(),
                app_version: release
                    .chart
                    .metadata
                    .app_version
                    .clone()
                    .unwrap_or_default(),
                description: release.info.description.clone(),
            })
            .collect::<Vec<_>>();

        revisions.sort_by_key(|revision| revision.revision);

        if revisions.is_empty() {
            return Err(OxideError::not_found(format!(
                "helm release \"{name}\" was not found in namespace \"{namespace}\""
            )));
        }

        Ok(revisions)
    }

    /// Renders the values of a release the way `helm get values` prints them.
    ///
    /// `all` merges the chart defaults under the user-supplied values, where a
    /// user `null` removes a default, as Helm's own `CoalesceValues` does.
    pub async fn release_values(
        &self,
        cluster_id: &ClusterId,
        namespace: &str,
        name: &str,
        all: bool,
    ) -> Result<String, OxideError> {
        let release = self.latest_release(cluster_id, namespace, name).await?;
        let values = if all {
            coalesce_values(
                release.config.clone().unwrap_or_default(),
                release.chart.values.clone().unwrap_or_default(),
            )
        } else {
            release.config.clone().unwrap_or_default()
        };

        match &values {
            Value::Object(object) if object.is_empty() => Ok(String::new()),
            Value::Null => Ok(String::new()),
            _ => serde_saphyr::to_string(&values)
                .map_err(|error| OxideError::internal(format!("failed to render values: {error}"))),
        }
    }

    async fn latest_release(
        &self,
        cluster_id: &ClusterId,
        namespace: &str,
        name: &str,
    ) -> Result<StoredHelmRelease, OxideError> {
        let objects = self
            .stored_objects(cluster_id, Some(namespace), Some(name), false)
            .await?;

        decode(latest_revisions(objects))
            .await?
            .into_iter()
            .map(|(_, release)| release)
            .find(|release| release.name == name && release.namespace == namespace)
            .ok_or_else(|| {
                OxideError::not_found(format!(
                    "helm release \"{name}\" was not found in namespace \"{namespace}\""
                ))
            })
    }

    /// Reads the release objects a query matches, without decoding them.
    ///
    /// `superseded` keeps the older revisions, which only the history needs:
    /// every other view shows the latest revision alone.
    async fn stored_objects(
        &self,
        cluster_id: &ClusterId,
        namespace: Option<&str>,
        name: Option<&str>,
        superseded: bool,
    ) -> Result<Vec<StoredObject>, OxideError> {
        let mut selector = String::from("owner=helm");

        if !superseded {
            selector.push_str(",status!=superseded");
        }

        if let Some(name) = name {
            selector.push_str(&format!(",name={name}"));
        }
        let mut objects = Vec::new();

        for kind in STORE_KINDS {
            match self
                .stored_objects_of_kind(cluster_id, namespace, kind, &selector)
                .await
            {
                Ok(mut found) => objects.append(&mut found),
                // The configmap driver is rare, so a credential that cannot
                // read ConfigMaps must not hide the releases stored in Secrets.
                Err(error) if kind == "configmaps" => {
                    tracing::warn!(
                        %error,
                        namespace = namespace.unwrap_or(""),
                        "cannot read helm releases stored in config maps"
                    );
                }
                Err(error) => return Err(error),
            }
        }

        Ok(objects)
    }

    async fn stored_objects_of_kind(
        &self,
        cluster_id: &ClusterId,
        namespace: Option<&str>,
        kind: &str,
        selector: &str,
    ) -> Result<Vec<StoredObject>, OxideError> {
        let mut objects = Vec::new();
        let mut continue_token: Option<String> = None;

        loop {
            let path = list_path(namespace, kind, selector, continue_token.as_deref());
            let response = self
                .clusters
                .api_request(
                    cluster_id,
                    &ApiRequest {
                        method: "GET".to_string(),
                        path,
                        content_type: None,
                        body: None,
                    },
                )
                .await?;

            if response.status != 200 {
                return Err(response_error(&response, kind));
            }

            let page: Value = serde_json::from_slice(&response.body).map_err(|error| {
                OxideError::internal(format!("failed to decode the {kind} list: {error}"))
            })?;

            for item in page
                .get("items")
                .and_then(Value::as_array)
                .into_iter()
                .flatten()
            {
                match stored_object(item, kind) {
                    Ok(object) => objects.push(object),
                    Err(error) => tracing::warn!(%error, kind, "skipping a release object"),
                }
            }

            continue_token = page
                .pointer("/metadata/continue")
                .and_then(Value::as_str)
                .filter(|token| !token.is_empty())
                .map(str::to_string);

            if continue_token.is_none() {
                break;
            }
        }

        Ok(objects)
    }
}

/// One release object as listed, still encoded.
struct StoredObject {
    namespace: String,
    release_name: String,
    version: u64,
    /// Helm's payload, base64 of the (usually gzipped) release JSON.
    encoded: String,
}

fn list_path(
    namespace: Option<&str>,
    kind: &str,
    selector: &str,
    continue_token: Option<&str>,
) -> String {
    let base = match namespace {
        Some(namespace) => format!(
            "/api/v1/namespaces/{}/{}",
            encode_component(namespace),
            kind
        ),
        None => format!("/api/v1/{kind}"),
    };
    let mut path = format!(
        "{base}?labelSelector={}&limit={PAGE_SIZE}",
        encode_component(selector)
    );

    if let Some(token) = continue_token {
        path.push_str("&continue=");
        path.push_str(&encode_component(token));
    }

    path
}

/// Parses one item of a list response into an encoded release object.
fn stored_object(item: &Value, kind: &str) -> Result<StoredObject, OxideError> {
    let metadata = item
        .get("metadata")
        .ok_or_else(|| OxideError::internal("release object without metadata".to_string()))?;
    let namespace = metadata
        .get("namespace")
        .and_then(Value::as_str)
        .unwrap_or_default()
        .to_string();
    let labels = metadata.get("labels");
    let label = |name: &str| {
        labels
            .and_then(|labels| labels.get(name))
            .and_then(Value::as_str)
    };
    let payload = item
        .pointer("/data/release")
        .and_then(Value::as_str)
        .ok_or_else(|| OxideError::internal("release object without payload".to_string()))?;

    // The API server base64-encodes every Secret value, and helm stores a
    // base64 string under that, so a Secret needs two decoding steps where a
    // ConfigMap needs one.
    let encoded = match kind {
        "secrets" => {
            let inner = STANDARD.decode(payload.trim()).map_err(|error| {
                OxideError::internal(format!("release secret is not base64: {error}"))
            })?;

            String::from_utf8(inner).map_err(|error| {
                OxideError::internal(format!("release secret is not text: {error}"))
            })?
        }
        _ => payload.to_string(),
    };
    let version = label("version")
        .and_then(|version| version.parse::<u64>().ok())
        .unwrap_or_default();
    let release_name = label("name")
        .map(str::to_string)
        .or_else(|| name_from_object(metadata.get("name").and_then(Value::as_str), version))
        .unwrap_or_default();

    if release_name.is_empty() {
        return Err(OxideError::internal(
            "release object without a release name".to_string(),
        ));
    }

    Ok(StoredObject {
        namespace,
        release_name,
        version,
        encoded,
    })
}

/// Derives the release name from `sh.helm.release.v1.<name>.v<revision>`.
fn name_from_object(object_name: Option<&str>, version: u64) -> Option<String> {
    let name = object_name?.strip_prefix("sh.helm.release.v1.")?;
    let suffix = format!(".v{version}");

    name.strip_suffix(&suffix).map(str::to_string)
}

/// Keeps the highest revision of every release, sorted by name and namespace.
fn latest_revisions(objects: Vec<StoredObject>) -> Vec<StoredObject> {
    let mut latest: HashMap<(String, String), StoredObject> = HashMap::new();

    for object in objects {
        let key = (object.namespace.clone(), object.release_name.clone());

        match latest.get(&key) {
            Some(current) if current.version >= object.version => {}
            _ => {
                latest.insert(key, object);
            }
        }
    }

    let mut revisions = latest.into_values().collect::<Vec<_>>();

    revisions.sort_by(|left, right| {
        left.release_name
            .cmp(&right.release_name)
            .then_with(|| left.namespace.cmp(&right.namespace))
    });

    revisions
}

/// Decodes release payloads off the async runtime.
///
/// A page of revisions can hold tens of megabytes once decompressed, so the
/// gunzip and JSON parse run on a blocking thread rather than stalling the
/// runtime. Objects that cannot be decoded are skipped, as helm skips them.
async fn decode(
    objects: Vec<StoredObject>,
) -> Result<Vec<(StoredObject, StoredHelmRelease)>, OxideError> {
    tokio::task::spawn_blocking(move || {
        objects
            .into_iter()
            .filter_map(|object| match decode_release(&object.encoded) {
                Ok(release) => Some((object, release)),
                Err(error) => {
                    tracing::warn!(
                        %error,
                        namespace = %object.namespace,
                        name = %object.release_name,
                        "skipping a release that cannot be decoded"
                    );

                    None
                }
            })
            .collect()
    })
    .await
    .map_err(|error| OxideError::internal(format!("failed to decode helm releases: {error}")))
}

fn decode_release(encoded: &str) -> Result<StoredHelmRelease, OxideError> {
    let decoded = STANDARD
        .decode(encoded.trim())
        .map_err(|error| OxideError::internal(format!("release payload is not base64: {error}")))?;
    let payload = if decoded.starts_with(&GZIP_MAGIC) {
        gunzip(&decoded)?
    } else {
        decoded
    };

    serde_json::from_slice(&payload)
        .map_err(|error| OxideError::internal(format!("release payload is not JSON: {error}")))
}

fn gunzip(data: &[u8]) -> Result<Vec<u8>, OxideError> {
    use std::io::Read as _;

    let mut decoder = flate2::read::GzDecoder::new(data);
    let mut payload = Vec::new();

    decoder
        .read_to_end(&mut payload)
        .map_err(|error| OxideError::internal(format!("release payload is not gzip: {error}")))?;

    Ok(payload)
}

/// Turns rendered manifests into the objects the details view lists.
fn manifest_resources(manifest: &str) -> Vec<Value> {
    let documents = match serde_saphyr::from_str_multiple::<Value, Vec<Value>>(manifest) {
        Ok(documents) => documents,
        Err(error) => {
            tracing::warn!(%error, "cannot decode the release manifests");

            return Vec::new();
        }
    };

    documents
        .into_iter()
        .flat_map(|document| match document {
            Value::Object(mut object) => match object.remove("items") {
                // A `List` kind carries its objects in `items`, and Freelens
                // shows them as separate rows.
                Some(Value::Array(items)) => items,
                _ => vec![Value::Object(object)],
            },
            _ => Vec::new(),
        })
        .collect()
}

/// Merges chart defaults under user values, as Helm's `CoalesceValues` does.
fn coalesce_values(values: Value, defaults: Value) -> Value {
    match (values, defaults) {
        (Value::Object(mut values), Value::Object(defaults)) => {
            for (key, default) in defaults {
                match values.remove(&key) {
                    None => {
                        values.insert(key, default);
                    }
                    // A user `null` removes the default instead of keeping it.
                    Some(Value::Null) => {}
                    Some(current @ Value::Object(_)) if default.is_object() => {
                        values.insert(key, coalesce_values(current, default));
                    }
                    Some(current) => {
                        values.insert(key, current);
                    }
                }
            }

            Value::Object(values)
        }
        (values, _) => values,
    }
}

fn response_error(response: &ApiResponse, kind: &str) -> OxideError {
    let message = serde_json::from_slice::<Value>(&response.body)
        .ok()
        .and_then(|body| {
            body.get("message")
                .and_then(Value::as_str)
                .map(str::to_string)
        })
        .unwrap_or_else(|| {
            format!(
                "the cluster answered {} while listing {kind}",
                response.status
            )
        });

    match response.status {
        401 | 403 => OxideError::unauthorized(message),
        404 => OxideError::not_found(message),
        _ => OxideError::unavailable(message),
    }
}

/// Percent-encodes a query value or a path segment.
///
/// Kubernetes decodes query parameters before reading them, so encoding the
/// separators of a label selector is safe and keeps the request well-formed.
fn encode_component(value: &str) -> String {
    let mut encoded = String::with_capacity(value.len());

    for byte in value.bytes() {
        match byte {
            b'A'..=b'Z' | b'a'..=b'z' | b'0'..=b'9' | b'-' | b'.' | b'_' | b'~' => {
                encoded.push(char::from(byte));
            }
            _ => encoded.push_str(&format!("%{byte:02X}")),
        }
    }

    encoded
}

#[cfg(test)]
mod tests {
    use std::io::Write as _;

    use async_trait::async_trait;
    use base64::engine::general_purpose::STANDARD;
    use serde_json::json;

    use super::*;
    use oxidelens_core::{
        ApiStream, ClusterAccessibility, ClusterApi, ClusterCandidate, ClusterConnector,
        KubeconfigLoader, LogQuery, LogStream, NamespaceSummary, PodDetail, PodSummary,
    };

    const CLUSTER_ID: &str = "/tmp/config::dev";

    fn release_json(name: &str, namespace: &str, version: u64, status: &str) -> Value {
        json!({
            "name": name,
            "namespace": namespace,
            "version": version,
            "info": {
                "first_deployed": "2026-01-01T10:00:00Z",
                "last_deployed": "2026-01-02T10:00:00Z",
                "description": "Upgrade complete",
                "status": status,
                "notes": "notes",
            },
            "config": { "replicas": version },
            "manifest": "apiVersion: v1\nkind: ConfigMap\nmetadata:\n  name: one\n---\napiVersion: v1\nkind: List\nitems:\n  - apiVersion: v1\n    kind: Service\n    metadata:\n      name: two\n",
            "chart": {
                "metadata": { "name": "app", "version": "1.2.3", "appVersion": "4.5.6" },
                "values": { "replicas": 1, "image": { "tag": "latest" } },
            },
        })
    }

    fn encode_secret(release: &Value) -> String {
        let mut encoder = flate2::write::GzEncoder::new(Vec::new(), flate2::Compression::default());
        encoder
            .write_all(release.to_string().as_bytes())
            .expect("gzip");
        let gzipped = encoder.finish().expect("gzip");

        STANDARD.encode(STANDARD.encode(gzipped))
    }

    fn encode_config_map(release: &Value) -> String {
        let mut encoder = flate2::write::GzEncoder::new(Vec::new(), flate2::Compression::default());
        encoder
            .write_all(release.to_string().as_bytes())
            .expect("gzip");

        STANDARD.encode(encoder.finish().expect("gzip"))
    }

    fn secret_item(
        namespace: &str,
        name: &str,
        version: u64,
        status: &str,
        payload: &str,
    ) -> Value {
        json!({
            "metadata": {
                "namespace": namespace,
                "name": format!("sh.helm.release.v1.{name}.v{version}"),
                "labels": { "owner": "helm", "name": name, "version": version.to_string(), "status": status },
            },
            "data": { "release": payload },
        })
    }

    #[test]
    fn keeps_the_highest_revision_of_each_release() {
        let object = |namespace: &str, name: &str, version: u64| StoredObject {
            namespace: namespace.to_string(),
            release_name: name.to_string(),
            version,
            encoded: String::new(),
        };
        let objects = vec![
            object("b", "app", 1),
            object("b", "app", 3),
            object("a", "app", 2),
            object("a", "other", 1),
        ];

        let latest = latest_revisions(objects);

        let keys = latest
            .iter()
            .map(|object| {
                (
                    object.release_name.as_str(),
                    object.namespace.as_str(),
                    object.version,
                )
            })
            .collect::<Vec<_>>();

        assert_eq!(keys, [("app", "a", 2), ("app", "b", 3), ("other", "a", 1)]);
    }

    #[test]
    fn decodes_gzipped_and_plain_release_payloads() {
        let release = release_json("app", "team", 2, "deployed");
        let gzipped = encode_config_map(&release);

        let decoded = decode_release(&gzipped).expect("a gzipped release");
        assert_eq!(decoded.version, 2);
        assert_eq!(decoded.chart.metadata.app_version.as_deref(), Some("4.5.6"));

        let plain = STANDARD.encode(release.to_string());
        let decoded = decode_release(&plain).expect("a plain release");
        assert_eq!(decoded.name, "app");
    }

    #[test]
    fn derives_the_release_name_from_the_object_name() {
        assert_eq!(
            name_from_object(Some("sh.helm.release.v1.app-name.v12"), 12),
            Some("app-name".to_string())
        );
        assert_eq!(name_from_object(Some("other"), 1), None);
    }

    #[test]
    fn lists_the_objects_of_a_manifest_including_lists() {
        let manifest = "apiVersion: v1\nkind: ConfigMap\nmetadata:\n  name: one\n---\napiVersion: v1\nkind: List\nitems:\n  - apiVersion: v1\n    kind: Service\n    metadata:\n      name: two\n---\n# just a comment\n";

        let resources = manifest_resources(manifest);
        let kinds = resources
            .iter()
            .map(|resource| resource["kind"].as_str().unwrap_or_default())
            .collect::<Vec<_>>();

        assert_eq!(kinds, ["ConfigMap", "Service"]);
    }

    #[test]
    fn merges_defaults_under_user_values() {
        let defaults =
            json!({ "replicas": 1, "image": { "tag": "latest", "pullPolicy": "Always" } });
        let values = json!({ "replicas": 3, "image": { "tag": null, "pullPolicy": "IfNotPresent" }, "extra": true });

        let merged = coalesce_values(values, defaults);

        assert_eq!(
            merged,
            json!({ "replicas": 3, "extra": true, "image": { "pullPolicy": "IfNotPresent" } })
        );
    }

    #[test]
    fn encodes_selectors_without_leaving_reserved_characters() {
        assert_eq!(
            encode_component("owner=helm,status!=superseded"),
            "owner%3Dhelm%2Cstatus%21%3Dsuperseded"
        );
    }

    #[test]
    fn builds_a_namespaced_list_path_with_paging() {
        assert_eq!(
            list_path(Some("team-dev"), "secrets", "owner=helm", Some("next=1")),
            "/api/v1/namespaces/team-dev/secrets?labelSelector=owner%3Dhelm&limit=50&continue=next%3D1"
        );
        assert_eq!(
            list_path(None, "configmaps", "owner=helm", None),
            "/api/v1/configmaps?labelSelector=owner%3Dhelm&limit=50"
        );
    }

    struct FakeApi {
        secrets: Vec<Value>,
        config_maps: Vec<Value>,
        requests: std::sync::Mutex<Vec<String>>,
    }

    #[async_trait]
    impl ClusterApi for FakeApi {
        async fn server_version(&self) -> Result<String, OxideError> {
            Ok("v1.33.0".to_string())
        }

        async fn list_namespaces(&self) -> Result<Vec<NamespaceSummary>, OxideError> {
            Ok(Vec::new())
        }

        async fn list_pods(&self, _namespace: &str) -> Result<Vec<PodSummary>, OxideError> {
            Ok(Vec::new())
        }

        async fn log_stream(&self, _query: &LogQuery) -> Result<LogStream, OxideError> {
            Ok(Box::pin(futures_util::stream::empty()))
        }

        async fn pod_manifest(&self, _namespace: &str, _name: &str) -> Result<String, OxideError> {
            Ok(String::new())
        }

        async fn pod_detail(&self, _namespace: &str, _name: &str) -> Result<PodDetail, OxideError> {
            Err(OxideError::not_found("not implemented".to_string()))
        }

        async fn accessibility(&self) -> Result<ClusterAccessibility, OxideError> {
            Err(OxideError::not_found("not implemented".to_string()))
        }

        async fn api_request(&self, request: &ApiRequest) -> Result<ApiResponse, OxideError> {
            self.requests
                .lock()
                .expect("requests")
                .push(request.path.clone());

            let namespace = request
                .path
                .split("/namespaces/")
                .nth(1)
                .and_then(|path| path.split('/').next())
                .map(str::to_string);
            let matches = |item: &Value| {
                namespace.as_ref().is_none_or(|namespace| {
                    item.pointer("/metadata/namespace").and_then(Value::as_str)
                        == Some(namespace.as_str())
                })
            };
            let items: Vec<Value> = if request.path.contains("/secrets") {
                self.secrets
                    .iter()
                    .filter(|item| matches(item))
                    .cloned()
                    .collect()
            } else {
                self.config_maps
                    .iter()
                    .filter(|item| matches(item))
                    .cloned()
                    .collect()
            };

            Ok(ApiResponse {
                status: 200,
                content_type: Some("application/json".to_string()),
                body: serde_json::to_vec(&json!({ "items": items })).expect("json"),
            })
        }

        async fn api_stream(&self, _request: &ApiRequest) -> Result<ApiStream, OxideError> {
            Err(OxideError::not_found("not implemented".to_string()))
        }
    }

    struct FakeLoader {
        candidate: ClusterCandidate,
    }

    #[async_trait]
    impl KubeconfigLoader for FakeLoader {
        async fn load(&self) -> Result<Vec<ClusterCandidate>, OxideError> {
            Ok(vec![self.candidate.clone()])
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

    async fn service(api: FakeApi) -> (HelmService, ApiHandle) {
        let api = Arc::new(api);
        let handle = ApiHandle(api.clone());
        let candidate = ClusterCandidate {
            id: ClusterId::new(CLUSTER_ID.to_string()),
            context_name: "dev".to_string(),
            cluster_name: "dev-cluster".to_string(),
            user_name: None,
            namespace: None,
            server: None,
            kubeconfig_path: std::path::PathBuf::from("/tmp/config"),
        };
        let clusters = Arc::new(ClusterService::new(
            Arc::new(FakeLoader {
                candidate: candidate.clone(),
            }),
            Arc::new(FakeConnector { api }),
        ));

        clusters.connect(&candidate.id).await.expect("connect");

        (HelmService::new(clusters), handle)
    }

    struct ApiHandle(Arc<FakeApi>);

    impl ApiHandle {
        fn requests(&self) -> Vec<String> {
            self.0.requests.lock().expect("requests").clone()
        }
    }

    #[tokio::test]
    async fn lists_releases_filtered_by_namespace() {
        let deployed = release_json("app", "team", 3, "deployed");
        let older = release_json("app", "team", 2, "superseded");
        let other = release_json("db", "ops", 1, "deployed");
        let (service, handle) = service(FakeApi {
            secrets: vec![
                secret_item("team", "app", 2, "superseded", &encode_secret(&older)),
                secret_item("team", "app", 3, "deployed", &encode_secret(&deployed)),
                secret_item("ops", "db", 1, "deployed", &encode_secret(&other)),
            ],
            config_maps: Vec::new(),
            requests: std::sync::Mutex::new(Vec::new()),
        })
        .await;

        let releases = service
            .list_releases(&ClusterId::new(CLUSTER_ID.to_string()), None)
            .await
            .expect("list");

        assert_eq!(releases.len(), 2);
        assert_eq!(releases[0].name, "app");
        assert_eq!(releases[0].revision, "3");
        assert_eq!(releases[0].chart, "app-1.2.3");
        assert_eq!(releases[0].app_version, "4.5.6");
        assert_eq!(releases[1].name, "db");

        let scoped = service
            .list_releases(&ClusterId::new(CLUSTER_ID.to_string()), Some("team"))
            .await
            .expect("list");
        assert_eq!(scoped.len(), 1);

        let requests = handle.requests();
        assert!(
            requests[0]
                .starts_with("/api/v1/secrets?labelSelector=owner%3Dhelm%2Cstatus%21%3Dsuperseded")
        );
        assert!(
            requests
                .iter()
                .any(|path| path.contains("/api/v1/namespaces/team/secrets"))
        );
    }

    #[tokio::test]
    async fn returns_the_latest_release_with_its_resources() {
        let deployed = release_json("app", "team", 3, "deployed");
        let (service, _) = service(FakeApi {
            secrets: vec![secret_item(
                "team",
                "app",
                3,
                "deployed",
                &encode_secret(&deployed),
            )],
            config_maps: Vec::new(),
            requests: std::sync::Mutex::new(Vec::new()),
        })
        .await;

        let release = service
            .get_release(&ClusterId::new(CLUSTER_ID.to_string()), "team", "app")
            .await
            .expect("release");

        assert_eq!(release.version, 3);
        assert_eq!(release.config, json!({ "replicas": 3 }));
        assert_eq!(release.resources.len(), 2);
        assert_eq!(release.listed.chart, "app-1.2.3");
    }

    #[tokio::test]
    async fn reports_a_release_that_is_not_stored() {
        let (service, _) = service(FakeApi {
            secrets: Vec::new(),
            config_maps: Vec::new(),
            requests: std::sync::Mutex::new(Vec::new()),
        })
        .await;

        let error = service
            .get_release(&ClusterId::new(CLUSTER_ID.to_string()), "team", "missing")
            .await
            .expect_err("a missing release");

        assert!(error.message().contains("was not found"));
    }

    #[tokio::test]
    async fn reads_releases_from_config_maps_as_well() {
        let deployed = release_json("app", "team", 1, "deployed");
        let (service, _) = service(FakeApi {
            secrets: Vec::new(),
            config_maps: vec![secret_item(
                "team",
                "app",
                1,
                "deployed",
                &encode_config_map(&deployed),
            )],
            requests: std::sync::Mutex::new(Vec::new()),
        })
        .await;

        let releases = service
            .list_releases(&ClusterId::new(CLUSTER_ID.to_string()), Some("team"))
            .await
            .expect("list");

        assert_eq!(releases.len(), 1);
    }

    #[tokio::test]
    async fn renders_values_with_and_without_the_chart_defaults() {
        let deployed = release_json("app", "team", 3, "deployed");
        let (service, _) = service(FakeApi {
            secrets: vec![secret_item(
                "team",
                "app",
                3,
                "deployed",
                &encode_secret(&deployed),
            )],
            config_maps: Vec::new(),
            requests: std::sync::Mutex::new(Vec::new()),
        })
        .await;
        let cluster_id = ClusterId::new(CLUSTER_ID.to_string());

        let values = service
            .release_values(&cluster_id, "team", "app", false)
            .await
            .expect("values");
        assert_eq!(values.trim(), "replicas: 3");

        let all = service
            .release_values(&cluster_id, "team", "app", true)
            .await
            .expect("all values");
        assert!(all.contains("image:"));
        assert!(all.contains("tag: latest"));
        assert!(all.contains("replicas: 3"));
    }

    #[tokio::test]
    async fn reads_every_revision_in_order() {
        let first = release_json("app", "team", 1, "superseded");
        let second = release_json("app", "team", 2, "deployed");
        let (service, _) = service(FakeApi {
            secrets: vec![
                secret_item("team", "app", 2, "deployed", &encode_secret(&second)),
                secret_item("team", "app", 1, "superseded", &encode_secret(&first)),
            ],
            config_maps: Vec::new(),
            requests: std::sync::Mutex::new(Vec::new()),
        })
        .await;

        let history = service
            .release_history(&ClusterId::new(CLUSTER_ID.to_string()), "team", "app")
            .await
            .expect("history");

        assert_eq!(history.len(), 2);
        assert_eq!(history[0].revision, 1);
        assert_eq!(history[1].revision, 2);
        assert_eq!(history[1].status, "deployed");
    }
}
