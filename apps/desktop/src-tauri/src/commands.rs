use std::sync::Arc;

use oxidelens_app::ConnectionSnapshot;
use oxidelens_core::{ClusterCandidate, ClusterId, NamespaceSummary, PodSummary};
use tauri::State;

use crate::{error::IpcError, state::AppState};

/// Lists every cluster context discovered in the user's kubeconfig files.
#[tauri::command]
pub async fn list_clusters(state: State<'_, AppState>) -> Result<Vec<ClusterCandidate>, IpcError> {
    let clusters = Arc::clone(&state.clusters);

    clusters.list_clusters().await.map_err(IpcError::from)
}

/// Connects to the cluster context identified by `id`.
#[tauri::command]
pub async fn connect_cluster(
    state: State<'_, AppState>,
    id: String,
) -> Result<ConnectionSnapshot, IpcError> {
    let clusters = Arc::clone(&state.clusters);

    clusters
        .connect(&ClusterId::new(id))
        .await
        .map_err(IpcError::from)
}

/// Closes the connection identified by `id`, if it exists.
#[tauri::command]
pub async fn disconnect_cluster(state: State<'_, AppState>, id: String) -> Result<(), IpcError> {
    let clusters = Arc::clone(&state.clusters);

    clusters.disconnect(&ClusterId::new(id)).await;

    Ok(())
}

/// Lists live connections.
#[tauri::command]
pub async fn list_connections(
    state: State<'_, AppState>,
) -> Result<Vec<ConnectionSnapshot>, IpcError> {
    let clusters = Arc::clone(&state.clusters);

    Ok(clusters.connections().await)
}

/// Lists namespaces in a connected cluster.
#[tauri::command]
pub async fn list_namespaces(
    state: State<'_, AppState>,
    id: String,
) -> Result<Vec<NamespaceSummary>, IpcError> {
    let clusters = Arc::clone(&state.clusters);

    clusters
        .list_namespaces(&ClusterId::new(id))
        .await
        .map_err(IpcError::from)
}

/// Lists pods in a namespace of a connected cluster.
#[tauri::command]
pub async fn list_pods(
    state: State<'_, AppState>,
    id: String,
    namespace: String,
) -> Result<Vec<PodSummary>, IpcError> {
    let clusters = Arc::clone(&state.clusters);

    clusters
        .list_pods(&ClusterId::new(id), &namespace)
        .await
        .map_err(IpcError::from)
}
