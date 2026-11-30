use std::sync::Arc;

use oxidelens_core::ClusterCandidate;
use tauri::State;

use crate::{error::IpcError, state::AppState};

/// Lists every cluster context discovered in the user's kubeconfig files.
#[tauri::command]
pub async fn list_clusters(state: State<'_, AppState>) -> Result<Vec<ClusterCandidate>, IpcError> {
    let clusters = Arc::clone(&state.clusters);

    clusters.list_clusters().await.map_err(IpcError::from)
}
