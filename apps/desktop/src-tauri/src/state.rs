use std::sync::Arc;

use oxidelens_app::ClusterService;

/// Shared application state managed by Tauri.
///
/// Services are cheap to clone (`Arc`) and safe to share across command
/// invocations on the Tokio runtime.
#[derive(Clone)]
pub struct AppState {
    /// Cluster discovery and lifecycle service.
    pub clusters: Arc<ClusterService>,
}
