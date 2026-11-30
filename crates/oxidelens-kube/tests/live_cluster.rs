//! Opt-in smoke test against a real cluster.
//!
//! The test is ignored by default so `cargo test --workspace` never needs a
//! cluster. Run it explicitly with a reachable kubeconfig context:
//!
//! ```sh
//! OXIDELENS_LIVE_CONTEXT=admin@home-cluster \
//!   cargo test -p oxidelens-kube --test live_cluster -- --ignored --nocapture
//! ```
//!
//! `OXIDELENS_LIVE_NAMESPACE` overrides the namespace that is scanned for a
//! running pod; otherwise the context's default namespace is used and the test
//! falls back to other namespaces with pods.

use std::time::Duration;

use futures_util::StreamExt;
use oxidelens_core::{ClusterConnector, KubeconfigLoader, LogQuery};
use oxidelens_kube::{KubeClusterConnector, KubeconfigDiscovery};

const REQUEST_TIMEOUT: Duration = Duration::from_secs(20);

fn live_context() -> String {
    std::env::var("OXIDELENS_LIVE_CONTEXT")
        .ok()
        .filter(|value| !value.trim().is_empty())
        .expect(
            "set OXIDELENS_LIVE_CONTEXT to the kubeconfig context under test; \
             this test is opt-in and ignored by default",
        )
}

#[tokio::test]
#[ignore = "requires a reachable live cluster"]
async fn exercises_namespaces_pods_logs_and_manifest() {
    let context = live_context();
    let candidates = KubeconfigDiscovery::from_env()
        .load()
        .await
        .expect("failed to load kubeconfig");
    let candidate = candidates
        .iter()
        .find(|candidate| candidate.context_name == context)
        .unwrap_or_else(|| panic!("context {context:?} not found in kubeconfig"));

    let api = KubeClusterConnector::from_env()
        .connect(candidate)
        .await
        .unwrap_or_else(|error| panic!("failed to connect to {context:?}: {}", error.message()));

    let version = tokio::time::timeout(REQUEST_TIMEOUT, api.server_version())
        .await
        .expect("server version request timed out")
        .expect("server version request failed");
    assert!(!version.is_empty(), "server reported an empty version");

    let namespaces = tokio::time::timeout(REQUEST_TIMEOUT, api.list_namespaces())
        .await
        .expect("namespace list timed out")
        .expect("namespace list failed");
    assert!(
        !namespaces.is_empty(),
        "cluster {context:?} reported no namespaces"
    );

    let preferred = std::env::var("OXIDELENS_LIVE_NAMESPACE")
        .ok()
        .or_else(|| candidate.namespace.clone());

    let mut order: Vec<String> = Vec::new();
    if let Some(preferred) = preferred {
        order.push(preferred);
    }
    for fallback in ["default", "kube-system"] {
        if !order.iter().any(|name| name == fallback) {
            order.push(fallback.to_string());
        }
    }
    for namespace in &namespaces {
        if !order.iter().any(|name| name == &namespace.name) {
            order.push(namespace.name.clone());
        }
    }

    let mut located: Option<(String, String, Option<String>)> = None;
    for namespace in order {
        let pods = tokio::time::timeout(REQUEST_TIMEOUT, api.list_pods(&namespace))
            .await
            .expect("pod list timed out")
            .unwrap_or_else(|error| {
                panic!("pod list in {namespace:?} failed: {}", error.message())
            });

        if let Some(pod) = pods
            .iter()
            .find(|pod| pod.phase == "Running")
            .or_else(|| pods.first())
        {
            located = Some((namespace, pod.name.clone(), pod.containers.first().cloned()));
            break;
        }
    }

    let Some((namespace, pod, container)) = located else {
        panic!("cluster {context:?} has no pods in any listed namespace");
    };

    let manifest = tokio::time::timeout(REQUEST_TIMEOUT, api.pod_manifest(&namespace, &pod))
        .await
        .expect("manifest request timed out")
        .unwrap_or_else(|error| {
            panic!(
                "manifest request for {namespace}/{pod} failed: {}",
                error.message()
            )
        });
    assert!(manifest.contains("apiVersion: v1"), "{manifest}");
    assert!(manifest.contains("kind: Pod"), "{manifest}");
    assert!(manifest.contains(&format!("name: {pod}")), "{manifest}");

    let detail = tokio::time::timeout(REQUEST_TIMEOUT, api.pod_detail(&namespace, &pod))
        .await
        .expect("pod detail request timed out")
        .unwrap_or_else(|error| {
            panic!(
                "pod detail request for {namespace}/{pod} failed: {}",
                error.message()
            )
        });
    assert_eq!(detail.name, pod);
    assert_eq!(detail.namespace, namespace);
    assert!(
        !detail.containers.is_empty(),
        "pod detail reported no containers"
    );

    let query = LogQuery {
        namespace: namespace.clone(),
        pod: pod.clone(),
        container,
        follow: false,
    };
    let mut stream = tokio::time::timeout(REQUEST_TIMEOUT, api.log_stream(&query))
        .await
        .expect("log stream request timed out")
        .unwrap_or_else(|error| {
            panic!(
                "log stream for {namespace}/{pod} failed: {}",
                error.message()
            )
        });

    let first = tokio::time::timeout(REQUEST_TIMEOUT, stream.next()).await;
    if let Ok(Some(Err(error))) = first {
        panic!(
            "log stream for {namespace}/{pod} returned an error: {}",
            error.message()
        );
    }
}
