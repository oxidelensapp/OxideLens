#![forbid(unsafe_code)]
#![cfg_attr(test, allow(clippy::unwrap_used, clippy::expect_used))]
//! Application services for OxideLens.
//!
//! Services orchestrate the ports declared in [`oxidelens_core`] and expose
//! use-cases to the desktop shell. They are transport-agnostic: the Tauri layer,
//! tests, and a future CLI drive the same code.

use std::sync::Arc;

use oxidelens_core::{ClusterCandidate, KubeconfigLoader, OxideError};

/// Cluster-related use-cases.
///
/// The service owns the loader port; connection lifecycle and resource queries
/// will be added as further ports land.
#[derive(Clone)]
pub struct ClusterService {
    loader: Arc<dyn KubeconfigLoader>,
}

impl ClusterService {
    /// Creates a service backed by the given kubeconfig loader.
    pub fn new(loader: Arc<dyn KubeconfigLoader>) -> Self {
        Self { loader }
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
}

#[cfg(test)]
mod tests {
    use std::path::PathBuf;

    use async_trait::async_trait;
    use oxidelens_core::ClusterId;

    use super::*;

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
        let service = ClusterService::new(Arc::new(loader));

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
        let service = ClusterService::new(Arc::new(loader));

        let error = service.list_clusters().await.unwrap_err();

        assert_eq!(error.message(), "no kubeconfig");
    }

    #[tokio::test]
    async fn removes_duplicate_identifiers() {
        let duplicate = candidate("dev", "/a");
        let loader = FakeLoader {
            candidates: vec![duplicate.clone(), duplicate],
            error: None,
        };
        let service = ClusterService::new(Arc::new(loader));

        let clusters = service.list_clusters().await.unwrap();

        assert_eq!(clusters.len(), 1);
    }
}
