//! Cluster accessibility: served resources and the verbs the user may use.
//!
//! The Freelens renderer does not decide for itself which resource pages exist.
//! The main process answers with the resource kinds the API server advertises
//! and the ones the current credentials can list, and the renderer builds its
//! routes from that answer. Upstream computes it in Node; this module does the
//! same three queries with the connection's client:
//!
//! - discovery (`/api`, `/apis`, and one resource list per group version),
//! - `SelfSubjectRulesReview` per reachable namespace,
//! - `SelfSubjectAccessReview` for the two cluster-wide flags.

use futures_util::{StreamExt, stream};
use http::{Method, Request, header};
use kube::Client;
use kube::client::Body;
use oxidelens_core::{ClusterAccessibility, KubeApiResource, OxideError, Rule, rule_allows};
use serde_json::{Value, json};

/// How many namespace authorization reviews run at once.
const REVIEW_CONCURRENCY: usize = 5;

/// Collects the accessibility of the cluster behind `client`.
///
/// `default_namespace` is the namespace of the kubeconfig context; it is the
/// only namespace known when listing namespaces is forbidden.
pub async fn detect(
    client: &Client,
    default_namespace: Option<&str>,
) -> Result<ClusterAccessibility, OxideError> {
    let allowed_namespaces = match namespace_names(client).await {
        Ok(namespaces) => namespaces,
        Err(error) => {
            tracing::warn!(%error, "failed to list namespaces for cluster accessibility");

            default_namespace.map(str::to_string).into_iter().collect()
        }
    };
    let known_resources = discover_resources(client).await?;
    let namespace_rules = rules_for_namespaces(client, &allowed_namespaces).await;

    let resources_to_show = known_resources
        .iter()
        .filter(|resource| {
            namespace_rules
                .iter()
                .flatten()
                .any(|rule| rule_allows(rule, &resource.group, &resource.api_name, "list"))
        })
        .map(KubeApiResource::descriptor)
        .collect();

    let is_admin = can_i(
        client,
        &json!({ "namespace": "kube-system", "verb": "create", "resource": "*" }),
    )
    .await;
    let is_global_watch_enabled = can_i(client, &json!({ "verb": "watch", "resource": "*" })).await;

    Ok(ClusterAccessibility {
        is_admin,
        is_global_watch_enabled,
        allowed_namespaces,
        known_resources,
        resources_to_show,
    })
}

async fn namespace_names(client: &Client) -> Result<Vec<String>, OxideError> {
    let document = get_json(client, "/api/v1/namespaces?limit=500").await?;
    let mut names: Vec<String> = document["items"]
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(|item| item["metadata"]["name"].as_str())
        .map(str::to_string)
        .collect();

    names.sort();

    Ok(names)
}

async fn discover_resources(client: &Client) -> Result<Vec<KubeApiResource>, OxideError> {
    let mut resources = resources_at(client, "/api/v1", "").await?;

    let groups = match get_json(client, "/apis").await {
        Ok(document) => document,
        Err(error) => {
            tracing::warn!(%error, "failed to list API groups; serving core resources only");

            return Ok(resources);
        }
    };

    for group in groups["groups"].as_array().into_iter().flatten() {
        let Some(name) = group["name"].as_str() else {
            continue;
        };
        let Some(version) = preferred_version(group) else {
            continue;
        };

        match resources_at(client, &format!("/apis/{name}/{version}"), name).await {
            Ok(mut group_resources) => resources.append(&mut group_resources),
            Err(error) => {
                tracing::debug!(group = name, %error, "failed to list resources of an API group");
            }
        }
    }

    Ok(resources)
}

fn preferred_version(group: &Value) -> Option<&str> {
    group["preferredVersion"]["version"]
        .as_str()
        .or_else(|| group["versions"][0]["version"].as_str())
}

async fn resources_at(
    client: &Client,
    path: &str,
    group: &str,
) -> Result<Vec<KubeApiResource>, OxideError> {
    let document = get_json(client, path).await?;
    let group_version = document["groupVersion"].as_str().unwrap_or("v1");
    let version = match group_version.split_once('/') {
        Some((_, version)) => version,
        None => group_version,
    };

    Ok(document["resources"]
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(|resource| {
            let name = resource["name"].as_str()?;
            let kind = resource["kind"].as_str()?;

            // Subresources (`pods/log`) are not resource kinds of their own.
            if name.contains('/') || kind.is_empty() {
                return None;
            }

            Some(KubeApiResource {
                kind: kind.to_string(),
                group: group.to_string(),
                version: version.to_string(),
                api_name: name.to_string(),
                namespaced: resource["namespaced"].as_bool().unwrap_or(false),
            })
        })
        .collect())
}

async fn rules_for_namespaces(client: &Client, namespaces: &[String]) -> Vec<Vec<Rule>> {
    let reviews = stream::iter(namespaces.iter().cloned())
        .map(|namespace| async move { rules_for_namespace(client, &namespace).await })
        .buffer_unordered(REVIEW_CONCURRENCY)
        .collect::<Vec<_>>();

    reviews.await
}

async fn rules_for_namespace(client: &Client, namespace: &str) -> Vec<Rule> {
    let body = json!({
        "apiVersion": "authorization.k8s.io/v1",
        "kind": "SelfSubjectRulesReview",
        "spec": { "namespace": namespace },
    });

    let response = match send_json(
        client,
        Method::POST,
        "/apis/authorization.k8s.io/v1/selfsubjectrulesreviews",
        &body,
    )
    .await
    {
        Ok(response) => response,
        Err(error) => {
            tracing::debug!(%namespace, %error, "namespace authorization review failed");

            return Vec::new();
        }
    };

    response["status"]["resourceRules"]
        .as_array()
        .into_iter()
        .flatten()
        .map(|rule| Rule {
            verbs: strings(&rule["verbs"]),
            api_groups: strings(&rule["apiGroups"]),
            resources: strings(&rule["resources"]),
        })
        .collect()
}

async fn can_i(client: &Client, attributes: &Value) -> bool {
    let body = json!({
        "apiVersion": "authorization.k8s.io/v1",
        "kind": "SelfSubjectAccessReview",
        "spec": { "resourceAttributes": attributes },
    });

    match send_json(
        client,
        Method::POST,
        "/apis/authorization.k8s.io/v1/selfsubjectaccessreviews",
        &body,
    )
    .await
    {
        Ok(response) => response["status"]["allowed"].as_bool().unwrap_or(false),
        Err(error) => {
            tracing::debug!(%error, "self subject access review failed");

            false
        }
    }
}

fn strings(value: &Value) -> Vec<String> {
    value
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(Value::as_str)
        .map(str::to_string)
        .collect()
}

async fn get_json(client: &Client, path: &str) -> Result<Value, OxideError> {
    send_request(client, Method::GET, path, None).await
}

async fn send_json(
    client: &Client,
    method: Method,
    path: &str,
    body: &Value,
) -> Result<Value, OxideError> {
    let body = serde_json::to_vec(body)
        .map_err(|error| OxideError::internal(format!("failed to encode review: {error}")))?;

    send_request(client, method, path, Some(body)).await
}

async fn send_request(
    client: &Client,
    method: Method,
    path: &str,
    body: Option<Vec<u8>>,
) -> Result<Value, OxideError> {
    let mut builder = Request::builder().method(method).uri(path);

    if body.is_some() {
        builder = builder.header(header::CONTENT_TYPE, "application/json");
    }

    let request = builder
        .body(body.map_or_else(Body::empty, Body::from))
        .map_err(|error| {
            OxideError::internal(format!("failed to build accessibility request: {error}"))
        })?;

    let response = client.send(request).await.map_err(|error| {
        OxideError::unavailable(format!("accessibility request failed: {error}"))
    })?;

    if !response.status().is_success() {
        return Err(OxideError::unavailable(format!(
            "accessibility request to {path} returned {}",
            response.status()
        )));
    }

    let bytes = response
        .into_body()
        .collect_bytes()
        .await
        .map_err(|error| {
            OxideError::unavailable(format!("failed to read accessibility response: {error}"))
        })?;

    serde_json::from_slice(&bytes).map_err(|error| {
        OxideError::unavailable(format!("failed to decode accessibility response: {error}"))
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn prefers_the_preferred_version_of_a_group() {
        let group = json!({
            "name": "apps",
            "versions": [{ "version": "v1" }, { "version": "v1beta1" }],
            "preferredVersion": { "version": "v1" },
        });

        assert_eq!(preferred_version(&group), Some("v1"));
    }

    #[test]
    fn falls_back_to_the_first_version() {
        let group = json!({ "name": "batch", "versions": [{ "version": "v1" }] });

        assert_eq!(preferred_version(&group), Some("v1"));
    }

    #[test]
    fn reads_discovered_resources_without_subresources() {
        let document = json!({
            "kind": "APIResourceList",
            "groupVersion": "apps/v1",
            "resources": [
                { "name": "deployments", "kind": "Deployment", "namespaced": true },
                { "name": "deployments/status", "kind": "Deployment", "namespaced": true },
            ],
        });

        let resources: Vec<KubeApiResource> = document["resources"]
            .as_array()
            .unwrap()
            .iter()
            .filter_map(|resource| {
                let name = resource["name"].as_str()?;

                (!name.contains('/')).then(|| KubeApiResource {
                    kind: resource["kind"].as_str().unwrap().to_string(),
                    group: "apps".to_string(),
                    version: "v1".to_string(),
                    api_name: name.to_string(),
                    namespaced: true,
                })
            })
            .collect();

        assert_eq!(resources.len(), 1);
        assert_eq!(resources[0].descriptor(), "apps/deployments");
    }

    #[test]
    fn extracts_rule_lists_from_review_status() {
        let status = json!({
            "status": {
                "resourceRules": [
                    { "verbs": ["list", "get"], "apiGroups": [""], "resources": ["pods"] },
                ],
            },
        });

        let rules: Vec<Rule> = status["status"]["resourceRules"]
            .as_array()
            .unwrap()
            .iter()
            .map(|rule| Rule {
                verbs: strings(&rule["verbs"]),
                api_groups: strings(&rule["apiGroups"]),
                resources: strings(&rule["resources"]),
            })
            .collect();

        assert!(rule_allows(&rules[0], "", "pods", "list"));
        assert!(!rule_allows(&rules[0], "", "pods", "delete"));
    }
}
