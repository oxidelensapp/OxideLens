//! Helm routes the renderer calls through its local API client.
//!
//! Freelens serves the release history and values over HTTP routes of the main
//! process (`/api/v2/releases/<namespace>/<name>/…`). The webview has no main
//! process, so the renderer's fetch shim turns those URLs into these commands
//! and returns the same bodies the upstream routes produce: JSON for history,
//! plain text for values.

use oxidelens_core::ClusterId;
use serde_json::Value;
use tauri::State;

use crate::{error::IpcError, state::AppState};

/// Returns every revision of a release, oldest first.
#[tauri::command]
pub async fn freelens_helm_release_history(
    state: State<'_, AppState>,
    cluster_id: String,
    namespace: String,
    name: String,
) -> Result<Value, IpcError> {
    let revisions = state
        .helm
        .release_history(&ClusterId::new(cluster_id), &namespace, &name)
        .await
        .map_err(IpcError::from)?;

    Ok(serde_json::to_value(revisions).unwrap_or(Value::Array(Vec::new())))
}

/// Renders the values of a release as YAML, as `helm get values` does.
#[tauri::command]
pub async fn freelens_helm_release_values(
    state: State<'_, AppState>,
    cluster_id: String,
    namespace: String,
    name: String,
    all: bool,
) -> Result<String, IpcError> {
    state
        .helm
        .release_values(&ClusterId::new(cluster_id), &namespace, &name, all)
        .await
        .map_err(IpcError::from)
}
