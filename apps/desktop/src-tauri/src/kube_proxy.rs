//! Proxy for the renderer's Kubernetes API traffic.
//!
//! The vendored Freelens renderer builds requests for `https://<origin>/api-kube/…`
//! and lets the main process route them to the cluster. Electron did that with a
//! local proxy and Chromium host-resolver rules; the webview has neither, so the
//! renderer shim sends every such request here instead. The commands stay thin:
//! they validate the path, call [`ClusterService`](oxidelens_app::ClusterService),
//! and adapt bytes to the IPC envelope. Credentials never leave Rust.

use futures_util::StreamExt as _;
use oxidelens_core::{ApiRequest, ClusterId, OxideError};
use serde::Serialize;
use tauri::{State, ipc::Channel};

use crate::{
    error::IpcError,
    state::{AppState, WatchSubscription},
};

/// Prefix the renderer's Kubernetes client puts in front of API paths.
const API_PATH_PREFIX: &str = "/api-kube";

/// Complete response returned for one proxied request.
#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ProxyResponse {
    /// Status code returned by the API server.
    status: u16,
    /// Value of the `Content-Type` header, when the server sent one.
    content_type: Option<String>,
    /// Response body decoded as UTF-8.
    body: String,
}

/// One message of a streamed response.
#[derive(Clone, Debug, Serialize)]
#[serde(rename_all = "camelCase", tag = "type")]
pub enum WatchMessage {
    /// A chunk of the response body, base64-encoded to survive JSON.
    Chunk {
        /// Base64 of the raw chunk.
        data: String,
    },
    /// The response ended, either because the server closed it or on error.
    End {
        /// Credential-free error message, when the stream failed.
        error: Option<String>,
    },
}

/// Forwards one API request and returns the complete response.
#[tauri::command]
pub async fn freelens_kube_request(
    state: State<'_, AppState>,
    cluster_id: String,
    method: String,
    path: String,
    body: Option<String>,
    content_type: Option<String>,
) -> Result<ProxyResponse, IpcError> {
    let request = ApiRequest {
        method,
        path: api_path(&path)?.to_string(),
        content_type: content_type
            .or_else(|| body.as_ref().map(|_| "application/json".to_string())),
        body: body.map(String::into_bytes),
    };

    tracing::debug!(cluster = %cluster_id, method = %request.method, path = %request.path, "proxying Kubernetes request");

    let response = state
        .clusters
        .api_request(&ClusterId::new(cluster_id), &request)
        .await
        .map_err(IpcError::from)?;

    Ok(ProxyResponse {
        status: response.status,
        content_type: response.content_type,
        body: String::from_utf8_lossy(&response.body).into_owned(),
    })
}

/// Starts a streamed API request, such as a watch.
///
/// Returns the response status as soon as the API server answers; the body
/// arrives as base64 chunks on `events` until it ends. The renderer stops the
/// stream with [`freelens_kube_watch_cancel`] or by dropping it.
#[tauri::command]
pub async fn freelens_kube_watch(
    state: State<'_, AppState>,
    cluster_id: String,
    path: String,
    watch_id: String,
    events: Channel<WatchMessage>,
) -> Result<u16, IpcError> {
    if watch_id.trim().is_empty() {
        return Err(IpcError::from(OxideError::invalid_input(
            "watch id must not be empty".to_string(),
        )));
    }

    let id = ClusterId::new(cluster_id.clone());
    let request = ApiRequest {
        method: "GET".to_string(),
        path: api_path(&path)?.to_string(),
        content_type: None,
        body: None,
    };

    tracing::debug!(cluster = %cluster_id, watch = %watch_id, path = %request.path, "opening Kubernetes watch");

    let response = state
        .clusters
        .api_stream(&id, &request)
        .await
        .map_err(IpcError::from)?;
    let status = response.status;
    let cancellation = tokio_util::sync::CancellationToken::new();

    {
        let mut watches = state.kube_watches.lock().await;

        if let Some(previous) = watches.insert(
            watch_id.clone(),
            WatchSubscription {
                cluster_id: id.clone(),
                cancellation: cancellation.clone(),
            },
        ) {
            previous.cancellation.cancel();
        }
    }

    let app_state = state.inner().clone();

    tauri::async_runtime::spawn(async move {
        let mut body = response.body;
        let error = loop {
            tokio::select! {
                () = cancellation.cancelled() => break None,
                item = body.next() => match item {
                    Some(Ok(chunk)) => {
                        let message = WatchMessage::Chunk {
                            data: base64::Engine::encode(
                                &base64::engine::general_purpose::STANDARD,
                                chunk,
                            ),
                        };

                        if events.send(message).is_err() {
                            break None;
                        }
                    }
                    Some(Err(error)) => break Some(error.message().to_string()),
                    None => break None,
                },
            }
        };

        let _ = events.send(WatchMessage::End { error });
        app_state.kube_watches.lock().await.remove(&watch_id);
    });

    Ok(status)
}

/// Stops a streamed request started with [`freelens_kube_watch`].
///
/// Cancelling an unknown or already finished watch is not an error: the
/// renderer races cancellation against the server closing the stream.
#[tauri::command]
pub async fn freelens_kube_watch_cancel(
    state: State<'_, AppState>,
    watch_id: String,
) -> Result<(), IpcError> {
    if let Some(subscription) = state.kube_watches.lock().await.remove(&watch_id) {
        subscription.cancellation.cancel();
    }

    Ok(())
}

/// Strips the renderer's proxy prefix and returns the API path.
///
/// Only the path is accepted: the cluster's server address is joined by the
/// adapter, so a request cannot name another host.
fn api_path(path: &str) -> Result<&str, IpcError> {
    let stripped = path.strip_prefix(API_PATH_PREFIX).unwrap_or(path);

    if !stripped.starts_with('/') || stripped.starts_with("//") {
        return Err(IpcError::from(OxideError::invalid_input(
            "proxied path must start with /api-kube/ or /".to_string(),
        )));
    }

    Ok(stripped)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn strips_the_renderer_prefix() {
        assert_eq!(
            api_path("/api-kube/api/v1/pods?limit=500").unwrap(),
            "/api/v1/pods?limit=500"
        );
        assert_eq!(api_path("/api/v1/pods").unwrap(), "/api/v1/pods");
    }

    #[test]
    fn rejects_paths_that_are_not_absolute() {
        assert!(api_path("/api-kubex").is_err());
        assert!(api_path("api/v1/pods").is_err());
        assert!(api_path("//evil.example.test").is_err());
    }

    #[test]
    fn serialises_watch_messages_for_the_renderer() {
        let chunk = WatchMessage::Chunk {
            data: "eyJ0eXBlIjoiQURERUQifQ==".to_string(),
        };
        let end = WatchMessage::End { error: None };

        assert_eq!(
            serde_json::to_string(&chunk).unwrap(),
            r#"{"type":"chunk","data":"eyJ0eXBlIjoiQURERUQifQ=="}"#
        );
        assert_eq!(
            serde_json::to_string(&end).unwrap(),
            r#"{"type":"end","error":null}"#
        );
    }

    #[test]
    fn serialises_proxy_responses_in_camel_case() {
        let response = ProxyResponse {
            status: 200,
            content_type: Some("application/json".to_string()),
            body: "{}".to_string(),
        };

        assert_eq!(
            serde_json::to_string(&response).unwrap(),
            r#"{"status":200,"contentType":"application/json","body":"{}"}"#
        );
    }
}
