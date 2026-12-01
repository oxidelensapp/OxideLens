use std::{collections::HashMap, sync::Arc};

use oxidelens_app::{ClusterService, helm::HelmService};
use oxidelens_core::ClusterId;
use tokio::sync::Mutex;
use tokio_util::sync::CancellationToken;

use crate::{port_forward::PortForwardRegistry, terminal::TerminalRegistry};

/// A long-lived API request started on behalf of a renderer frame.
pub struct WatchSubscription {
    /// Cluster the request targets, so disconnecting the cluster stops it.
    pub cluster_id: ClusterId,
    /// Token that stops the streaming task.
    pub cancellation: CancellationToken,
}

/// Shared application state managed by Tauri.
///
/// Services are cheap to clone (`Arc`) and safe to share across command
/// invocations on the Tokio runtime.
#[derive(Clone)]
pub struct AppState {
    /// Cluster discovery and lifecycle service.
    pub clusters: Arc<ClusterService>,
    /// Helm releases read from the connected clusters.
    pub helm: Arc<HelmService>,
    /// Watches started by the renderer, keyed by the id it chose.
    pub kube_watches: Arc<Mutex<HashMap<String, WatchSubscription>>>,
    /// Terminal sessions started by the renderer.
    pub terminals: Arc<TerminalRegistry>,
    /// Port forwards started by the renderer.
    pub port_forwards: Arc<PortForwardRegistry>,
}

impl AppState {
    /// Builds the state for a running shell.
    pub fn new(clusters: Arc<ClusterService>) -> Self {
        Self {
            helm: Arc::new(HelmService::new(Arc::clone(&clusters))),
            clusters,
            kube_watches: Arc::new(Mutex::new(HashMap::new())),
            terminals: Arc::new(TerminalRegistry::default()),
            port_forwards: Arc::new(PortForwardRegistry::default()),
        }
    }

    /// Stops every watch that targets `cluster_id`.
    ///
    /// A disconnected cluster cannot serve a watch, and the renderer may have
    /// closed the frame before its stream ended.
    pub async fn cancel_watches_for(&self, cluster_id: &ClusterId) {
        let mut watches = self.kube_watches.lock().await;
        let stale: Vec<String> = watches
            .iter()
            .filter(|(_, subscription)| &subscription.cluster_id == cluster_id)
            .map(|(watch_id, _)| watch_id.clone())
            .collect();

        for watch_id in stale {
            if let Some(subscription) = watches.remove(&watch_id) {
                subscription.cancellation.cancel();
            }
        }
    }
}
