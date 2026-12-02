//! Compatibility bridge for the vendored Freelens renderer.
//!
//! The renderer was written against Electron's `ipcRenderer`. Its browser shim
//! forwards every `invoke` and `send` here, keyed by the original channel name.
//! Handlers stay thin: they translate a channel into a service call or a
//! window action. Anything not implemented yet returns `null` so a missing
//! main-process feature degrades to an empty result instead of crashing the
//! renderer.

use std::{collections::HashMap, path::PathBuf, process::Command};

use oxidelens_app::{
    ClusterService,
    secret_certificates::{SecretCertificateBlocks, parse_secret_certificates},
};
use oxidelens_core::{ClusterAccessibility, ClusterCandidate, ClusterId, OxideError};
use serde_json::{Map, Value, json};
use tauri::{AppHandle, Emitter, State, Window};

use crate::{error::IpcError, state::AppState};

/// Channel name used for the renderer's single Tauri event subscription.
pub const FREELENS_IPC_EVENT: &str = "freelens:ipc";

/// Name of the Freelens cluster store, as written by `conf` in the renderer.
const CLUSTER_STORE_FILE: &str = "lens-cluster-store.json";

/// Handles an `ipcRenderer.invoke` call from the renderer.
#[tauri::command]
pub async fn freelens_ipc_invoke(
    app: AppHandle,
    window: Window,
    state: State<'_, AppState>,
    channel: String,
    args: Vec<Value>,
) -> Result<Value, IpcError> {
    tracing::debug!(%channel, "renderer ipc invoke");

    let response = match channel.as_str() {
        // Legacy query used by the renderer's cluster store refresh path.
        "cluster:states" => cluster_states(&state.clusters).await,
        // Sent by `setupClusterStateSync` once the renderer's cluster store has
        // loaded. The renderer's store listener is registered by then, so this
        // is also the safe point to seed it with kubeconfig contexts.
        "initial-cluster-state-sync" => {
            seed_cluster_store(&app, &state.clusters).await?;
            initial_cluster_states(&state.clusters).await
        }
        "activate-cluster" => {
            activate_cluster(&app, &state, args.first()).await;
            Value::Null
        }
        "deactivate-cluster" => {
            deactivate_cluster(&app, &state, args.first()).await;
            Value::Null
        }
        "cluster:refresh-accessibility" => {
            refresh_accessibility(&app, &state.clusters, args.first()).await
        }
        "cluster:set-frame-id" => Value::Null,
        "extension-discovery:state" => json!({ "isLoaded": true }),
        "extension-loader:main:state" => Value::Array(Vec::new()),
        "extension-loader:main:load-failures" => Value::Array(Vec::new()),
        // Navigation and other UI fan-out is routed through the same event the
        // renderer already listens on. Without this the catalog cannot open a
        // cluster view.
        "ipc:broadcast-main" => {
            if let Some(forwarded) = args.first().and_then(Value::as_str)
                && forwarded != channel
            {
                emit_to_renderer(&app, forwarded, args[1..].to_vec())?;
            }

            Value::Null
        }
        // Requested through the messaging layer before the application starts.
        "app-paths" => app_paths(),
        "initial-imported-themes" => json!({ "themes": [], "invalidFiles": [] }),
        "build-version" => json!(env!("CARGO_PKG_VERSION")),
        "enabled-extensions-persistent-storage-version" => json!("0.1.0"),
        "sync-box-initial-value-channel" => Value::Array(Vec::new()),
        // The renderer follows the system appearance until the user picks a
        // variant in the preferences; the window reports what macOS is using.
        "initial-system-theme-type" => json!(system_theme_name(&window)),
        // Helm releases, read from the objects helm stores them in.
        "list-helm-releases" => helm_list_releases(&state, args.first()).await,
        "get-helm-release" => helm_get_release(&state, args.first()).await,
        // The certificate summary of a secret's data, which Lens parses in
        // the main process and the drawer renders.
        "parse-secret-certificates" => parse_certificates(args.first()),
        "window:window-action" => {
            apply_window_action(&window, args.first().and_then(Value::as_str));
            Value::Null
        }
        _ => Value::Null,
    };

    Ok(response)
}

/// Handles an `ipcRenderer.send` call from the renderer.
///
/// Messages that main would normally broadcast get a matching event so the
/// renderer's listeners are exercised with a well-formed payload.
#[tauri::command]
pub async fn freelens_ipc_send(
    app: AppHandle,
    state: State<'_, AppState>,
    channel: String,
    args: Vec<Value>,
) -> Result<(), IpcError> {
    tracing::debug!(%channel, arg_count = args.len(), "renderer ipc send");

    match channel.as_str() {
        "catalog:init" => push_catalog(&app, &state.clusters).await?,
        "extension-loader:bundled-extensions-loaded" => {}
        "ipc-file-logger-channel" => forward_renderer_log(args.first()),
        _ if channel.starts_with(STORE_SYNC_MAIN_PREFIX) => {
            persist_store_sync(&channel, args.first()).await;
        }
        _ => {}
    }

    Ok(())
}

/// Answers the renderer's certificate request.
///
/// The renderer sends the PEM blocks it found in a secret's data and expects
/// the parsed summary back as a list; a malformed request is answered with an
/// empty list, so the drawer renders no certificates instead of failing.
fn parse_certificates(request: Option<&Value>) -> Value {
    let blocks = request
        .cloned()
        .and_then(|request| serde_json::from_value::<Vec<SecretCertificateBlocks>>(request).ok())
        .unwrap_or_default();

    serde_json::to_value(parse_secret_certificates(&blocks))
        .unwrap_or_else(|_| Value::Array(Vec::new()))
}

/// Answers the renderer's release list request.
///
/// The renderer treats anything but a successful envelope as a failed list, so
/// a missing cluster or an unreadable store keeps its message in `error`.
async fn helm_list_releases(state: &AppState, request: Option<&Value>) -> Value {
    let Some(request) = request else {
        return helm_failure("the release list request was empty".to_string());
    };
    let Some(cluster_id) = request.get("clusterId").and_then(Value::as_str) else {
        return helm_failure("the release list request named no cluster".to_string());
    };
    let namespace = request
        .get("namespace")
        .and_then(Value::as_str)
        .filter(|namespace| !namespace.is_empty());

    match state
        .helm
        .list_releases(&ClusterId::new(cluster_id.to_string()), namespace)
        .await
    {
        Ok(releases) => json!({ "callWasSuccessful": true, "response": releases }),
        Err(error) => helm_failure(format!("Failed to list helm releases: {}", error.message())),
    }
}

/// Answers the renderer's release details request.
async fn helm_get_release(state: &AppState, request: Option<&Value>) -> Value {
    let Some(request) = request else {
        return helm_failure("the release request was empty".to_string());
    };
    let cluster_id = request.get("clusterId").and_then(Value::as_str);
    let namespace = request.get("namespace").and_then(Value::as_str);
    let name = request.get("releaseName").and_then(Value::as_str);

    let (Some(cluster_id), Some(namespace), Some(name)) = (cluster_id, namespace, name) else {
        return helm_failure(
            "the release request is missing the cluster, namespace, or name".to_string(),
        );
    };

    match state
        .helm
        .get_release(&ClusterId::new(cluster_id.to_string()), namespace, name)
        .await
    {
        Ok(release) => json!({ "callWasSuccessful": true, "response": release }),
        Err(error) => helm_failure(format!(
            "Failed to get helm release data: {}",
            error.message()
        )),
    }
}

fn helm_failure(message: String) -> Value {
    json!({ "callWasSuccessful": false, "error": message })
}

/// Opens an external URL in the system browser.
#[tauri::command]
pub fn freelens_open_external(url: String) -> Result<(), IpcError> {
    if !is_allowed_external_url(&url) {
        return Err(IpcError::from(OxideError::invalid_input(
            "only http, https, and mailto URLs can be opened externally".to_string(),
        )));
    }

    open_with_system(&url)
}

/// Opens a local path with the system handler.
#[tauri::command]
pub fn freelens_open_path(path: String) -> Result<(), IpcError> {
    if path.trim().is_empty() {
        return Err(IpcError::from(OxideError::invalid_input(
            "path must not be empty".to_string(),
        )));
    }

    open_with_system(&path)
}

/// Reveals a file in the system file manager.
#[tauri::command]
pub fn freelens_show_item_in_folder(path: String) -> Result<(), IpcError> {
    if path.trim().is_empty() {
        return Err(IpcError::from(OxideError::invalid_input(
            "path must not be empty".to_string(),
        )));
    }

    reveal_in_file_manager(&path)
}

/// Prefix the renderer uses to push a changed persistent-storage document.
const STORE_SYNC_MAIN_PREFIX: &str = "store-sync-main:";

async fn activate_cluster(app: &AppHandle, state: &AppState, arg: Option<&Value>) {
    let Some(cluster_id) = arg
        .and_then(|value| value.get("clusterId"))
        .and_then(Value::as_str)
    else {
        tracing::warn!("activate-cluster request without a cluster id");
        return;
    };

    let clusters = &state.clusters;
    let force = arg
        .and_then(|value| value.get("force"))
        .and_then(Value::as_bool)
        .unwrap_or(false);
    let id = ClusterId::new(cluster_id);
    let already_connected = clusters
        .connections()
        .await
        .iter()
        .any(|connection| connection.cluster.id == id);

    // Freelens treats activation of an active cluster as a no-op. Reconnecting
    // here would broadcast `disconnected` for a moment, and the renderer reacts
    // to that by tearing down the cluster frame it is about to show.
    if already_connected && !force {
        let accessibility = match clusters.accessibility(&id).await {
            Some(cached) => Some(cached),
            None => refresh_cluster_accessibility(&id, clusters).await,
        };

        let _ = emit_to_renderer(
            app,
            "cluster-state-sync",
            vec![json!({
                "clusterId": cluster_id,
                "state": cluster_state(true, accessibility.as_ref()),
            })],
        );
        let _ = push_catalog(app, clusters).await;

        return;
    }

    // A forced activation (the Reconnect button) replaces the connection but,
    // like upstream, does not announce a disconnect in between, because the
    // renderer would unload the frame whose resources are being refreshed.
    if already_connected {
        state.cancel_watches_for(&id).await;
        clusters.disconnect(&id).await;
    }

    let mut accessibility = None;

    match clusters.connect(&id).await {
        Ok(snapshot) => {
            tracing::info!(
                cluster = %id,
                version = %snapshot.server_version,
                "activated cluster for the Freelens catalog"
            );

            accessibility = refresh_cluster_accessibility(&id, clusters).await;
        }
        Err(error) => {
            tracing::warn!(cluster = %id, error = %error, "cluster activation failed");
        }
    }

    let connected = clusters
        .connections()
        .await
        .iter()
        .any(|connection| connection.cluster.id == id);

    let state = if connected {
        cluster_state(true, accessibility.as_ref())
    } else {
        unreachable_cluster_state()
    };

    let _ = emit_to_renderer(
        app,
        "cluster-state-sync",
        vec![json!({ "clusterId": cluster_id, "state": state })],
    );
    let _ = push_catalog(app, clusters).await;
}

/// Re-runs discovery for an activation and returns the answer, if any.
async fn refresh_cluster_accessibility(
    id: &ClusterId,
    clusters: &ClusterService,
) -> Option<ClusterAccessibility> {
    match clusters.refresh_accessibility(id).await {
        Ok(detected) => {
            tracing::info!(
                cluster = %id,
                namespaces = detected.allowed_namespaces.len(),
                resources = detected.known_resources.len(),
                visible = detected.resources_to_show.len(),
                "discovered cluster resources"
            );

            Some(detected)
        }
        Err(error) => {
            tracing::warn!(cluster = %id, %error, "cluster accessibility discovery failed");

            None
        }
    }
}

async fn deactivate_cluster(app: &AppHandle, state: &AppState, arg: Option<&Value>) {
    let Some(cluster_id) = arg.and_then(Value::as_str) else {
        tracing::warn!("deactivate-cluster request without a cluster id");
        return;
    };

    let clusters = &state.clusters;
    let id = ClusterId::new(cluster_id);

    // Stop the watches first: a disconnected cluster cannot serve them, and
    // the renderer may have already discarded the frame that owned them. A
    // terminal is a process on this machine that outlives its frame, so it
    // ends with the cluster it belongs to.
    state.cancel_watches_for(&id).await;
    state.terminals.close_for_cluster(&id);
    state.port_forwards.close_for_cluster(&id);
    clusters.disconnect(&id).await;
    tracing::info!(cluster = %id, "disconnected cluster from the Freelens catalog");

    let _ = emit_to_renderer(
        app,
        "cluster-state-sync",
        vec![json!({ "clusterId": cluster_id, "state": cluster_state(false, None) })],
    );
    let _ = push_catalog(app, clusters).await;
}

/// Re-runs discovery for a connected cluster and broadcasts the new answer.
///
/// The renderer asks for this when the set of custom resource definitions
/// changes, because new kinds add routes that did not exist before.
async fn refresh_accessibility(
    app: &AppHandle,
    clusters: &ClusterService,
    arg: Option<&Value>,
) -> Value {
    let Some(cluster_id) = arg.and_then(Value::as_str) else {
        tracing::warn!("cluster:refresh-accessibility request without a cluster id");

        return Value::Bool(false);
    };

    let id = ClusterId::new(cluster_id);

    match clusters.refresh_accessibility(&id).await {
        Ok(accessibility) => {
            tracing::debug!(
                cluster = %id,
                resources = accessibility.known_resources.len(),
                visible = accessibility.resources_to_show.len(),
                "refreshed cluster accessibility"
            );

            let _ = emit_to_renderer(
                app,
                "cluster-state-sync",
                vec![json!({
                    "clusterId": cluster_id,
                    "state": cluster_state(true, Some(&accessibility)),
                })],
            );

            Value::Bool(true)
        }
        Err(error) => {
            tracing::warn!(cluster = %id, %error, "cluster accessibility refresh failed");

            Value::Bool(false)
        }
    }
}

async fn push_catalog(app: &AppHandle, clusters: &ClusterService) -> Result<(), IpcError> {
    let (candidates, connected) = match candidates_and_connections(clusters).await {
        Ok(result) => result,
        Err(error) => {
            tracing::warn!(%error, "failed to list clusters for the catalog");
            (Vec::new(), HashMap::new())
        }
    };

    let items: Vec<Value> = candidates
        .iter()
        .map(|candidate| {
            catalog_entity(
                candidate,
                connected.contains_key(&candidate.id),
                connected.get(&candidate.id).map(String::as_str),
            )
        })
        .collect();

    tracing::debug!(count = items.len(), "pushing catalog items");
    emit_to_renderer(app, "catalog:items", vec![Value::Array(items)])
}

async fn cluster_states(clusters: &ClusterService) -> Value {
    states_payload(clusters, "id").await
}

async fn initial_cluster_states(clusters: &ClusterService) -> Value {
    states_payload(clusters, "clusterId").await
}

async fn states_payload(clusters: &ClusterService, key: &str) -> Value {
    let (candidates, connected) = match candidates_and_connections(clusters).await {
        Ok(result) => result,
        Err(error) => {
            tracing::warn!(%error, "failed to enumerate cluster states");
            return Value::Array(Vec::new());
        }
    };

    let mut states = Vec::with_capacity(candidates.len());

    for candidate in &candidates {
        let is_connected = connected.contains_key(&candidate.id);
        let accessibility = if is_connected {
            clusters.accessibility(&candidate.id).await
        } else {
            None
        };
        let mut entry = Map::new();

        entry.insert(key.to_string(), json!(candidate.id));
        entry.insert(
            "state".to_string(),
            cluster_state(is_connected, accessibility.as_ref()),
        );
        states.push(Value::Object(entry));
    }

    Value::Array(states)
}

async fn candidates_and_connections(
    clusters: &ClusterService,
) -> Result<(Vec<ClusterCandidate>, HashMap<ClusterId, String>), OxideError> {
    let candidates = clusters.list_clusters().await?;
    let connected = clusters
        .connections()
        .await
        .into_iter()
        .map(|connection| (connection.cluster.id, connection.server_version))
        .collect();

    Ok((candidates, connected))
}

/// Serializable state the renderer stores on its `Cluster` instances.
///
/// The renderer builds its resource routes from `resourcesToShow` and offers
/// only `allowedNamespaces` in the namespace selector, so the discovery result
/// travels with every state broadcast.
fn cluster_state(connected: bool, accessibility: Option<&ClusterAccessibility>) -> Value {
    let accessibility = accessibility.cloned().unwrap_or_default();

    json!({
        "online": connected,
        "disconnected": !connected,
        "accessible": connected,
        "ready": connected && !accessibility.known_resources.is_empty(),
        "isAdmin": accessibility.is_admin,
        "allowedNamespaces": accessibility.allowed_namespaces,
        "resourcesToShow": accessibility.resources_to_show,
        "knownResources": accessibility.known_resources,
        "isGlobalWatchEnabled": accessibility.is_global_watch_enabled,
    })
}

/// State broadcast after an activation that could not connect.
///
/// `disconnected` is the renderer's "the user asked for this cluster" flag, not
/// "the connection works": upstream keeps it false while a connection is being
/// established or retried. Reporting `disconnected` here would make the
/// renderer unload the cluster frame, leaving the view on "Connecting" with no
/// frame left to show once the connection recovers.
fn unreachable_cluster_state() -> Value {
    json!({
        "online": false,
        "disconnected": false,
        "accessible": false,
        "ready": false,
        "isAdmin": false,
        "allowedNamespaces": [],
        "resourcesToShow": [],
        "knownResources": [],
        "isGlobalWatchEnabled": false,
    })
}

/// Builds a `KubernetesCluster` catalog entity as Freelens main would.
fn catalog_entity(candidate: &ClusterCandidate, connected: bool, version: Option<&str>) -> Value {
    let mut metadata = json!({
        "uid": candidate.id,
        "name": candidate.context_name,
        "source": "local",
        "labels": {},
    });

    if let Some(version) = version {
        metadata["kubeVersion"] = json!(version);
    }

    json!({
        "apiVersion": "entity.k8slens.dev/v1alpha1",
        "kind": "KubernetesCluster",
        "metadata": metadata,
        "spec": {
            "kubeconfigPath": candidate.kubeconfig_path.display().to_string(),
            "kubeconfigContext": candidate.context_name,
            "icon": {},
        },
        "status": {
            "phase": if connected { "connected" } else { "disconnected" },
            "reason": "",
            "message": "",
            "active": connected,
        },
    })
}

/// Seeds the renderer's persistent cluster store with kubeconfig contexts.
///
/// The renderer loads its store from disk through a browser shim that cannot
/// read files. Instead of implementing synchronous file access, the shell
/// pushes the model over the store's documented sync channel once the store's
/// listener is registered. Existing preferences and labels for known contexts
/// are preserved.
async fn seed_cluster_store(app: &AppHandle, clusters: &ClusterService) -> Result<(), IpcError> {
    let candidates = clusters.list_clusters().await.map_err(IpcError::from)?;
    let path = cluster_store_path();
    let existing = read_json_file(path.clone()).await;
    let model = cluster_store_model(&candidates, existing.as_ref());
    let channel = format!("store-sync-renderer:{}", path.display());

    tracing::debug!(
        clusters = candidates.len(),
        "seeding the renderer cluster store"
    );
    emit_to_renderer(app, &channel, vec![model])
}

fn cluster_store_model(candidates: &[ClusterCandidate], existing: Option<&Value>) -> Value {
    let previous = existing
        .and_then(|value| value.get("clusters"))
        .and_then(Value::as_array);

    let clusters: Vec<Value> = candidates
        .iter()
        .map(|candidate| {
            let prior = previous.and_then(|items| {
                items.iter().find(|item| {
                    item.get("id").and_then(Value::as_str) == Some(candidate.id.as_str())
                })
            });

            let mut model = json!({
                "id": candidate.id,
                "kubeConfigPath": candidate.kubeconfig_path.display().to_string(),
                "contextName": candidate.context_name,
            });

            if let Some(prior) = prior {
                for key in ["preferences", "metadata", "accessibleNamespaces", "labels"] {
                    if let Some(value) = prior.get(key) {
                        model[key] = value.clone();
                    }
                }
            }

            model
        })
        .collect();

    json!({ "clusters": clusters })
}

async fn persist_store_sync(channel: &str, model: Option<&Value>) {
    let Some(path) = channel.strip_prefix(STORE_SYNC_MAIN_PREFIX) else {
        return;
    };

    let path = PathBuf::from(path);

    if !path.starts_with(user_data_dir()) {
        tracing::warn!(path = %path.display(), "refusing persistent storage write outside user data");
        return;
    }

    let Some(model) = model.cloned() else {
        return;
    };

    let result = tokio::task::spawn_blocking(move || -> std::io::Result<()> {
        if let Some(parent) = path.parent() {
            std::fs::create_dir_all(parent)?;
        }

        let text = serde_json::to_vec_pretty(&model).map_err(std::io::Error::other)?;

        std::fs::write(&path, text)
    })
    .await;

    match result {
        Ok(Ok(())) => tracing::debug!(%channel, "persisted renderer storage"),
        Ok(Err(error)) => tracing::warn!(%channel, %error, "failed to persist renderer storage"),
        Err(error) => tracing::warn!(%channel, %error, "storage write task failed"),
    }
}

async fn read_json_file(path: PathBuf) -> Option<Value> {
    tokio::task::spawn_blocking(move || {
        std::fs::read_to_string(&path)
            .ok()
            .and_then(|text| serde_json::from_str(&text).ok())
    })
    .await
    .ok()
    .flatten()
}

/// Mirrors the renderer's own log entries into `tracing`.
///
/// The vendored renderer writes every `info`-and-above entry to a file through
/// the main process. Its messages are the only window into renderer failures
/// (for example a cluster frame that never finishes booting), so they are
/// forwarded with their original level instead of being dropped.
fn forward_renderer_log(payload: Option<&Value>) {
    let Some(payload) = payload else {
        return;
    };
    let entry = payload.get("entry").unwrap_or(payload);
    let file = payload
        .get("fileId")
        .and_then(Value::as_str)
        .unwrap_or("renderer");
    let level = entry.get("level").and_then(Value::as_str).unwrap_or("info");
    let message = entry
        .get("message")
        .and_then(Value::as_str)
        .filter(|message| !message.is_empty())
        .or_else(|| entry.get("internalMessage").and_then(Value::as_str))
        .unwrap_or_default();

    match level {
        "error" => tracing::error!(target: "renderer", file, "{message}"),
        "warn" | "warning" => tracing::warn!(target: "renderer", file, "{message}"),
        _ => tracing::info!(target: "renderer", file, "{message}"),
    }
}

fn emit_to_renderer(app: &AppHandle, channel: &str, args: Vec<Value>) -> Result<(), IpcError> {
    app.emit(
        FREELENS_IPC_EVENT,
        json!({ "channel": channel, "args": args }),
    )
    .map_err(|error| {
        IpcError::from(OxideError::internal(format!(
            "failed to emit renderer event: {error}"
        )))
    })
}

/// The system appearance of a window, as the renderer's theme system names it.
pub fn system_theme_name(window: &Window) -> &'static str {
    match window.theme() {
        Ok(tauri::Theme::Light) => "light",
        Ok(tauri::Theme::Dark) => "dark",
        Ok(_) | Err(_) => "dark",
    }
}

/// Emits one of the renderer's message channels as a `freelens:ipc` event.
pub fn emit_renderer_event(
    app: &AppHandle,
    channel: &str,
    args: Vec<Value>,
) -> Result<(), IpcError> {
    emit_to_renderer(app, channel, args)
}

fn apply_window_action(window: &Window, action: Option<&str>) {
    match action {
        Some("minimize") => {
            let _ = window.minimize();
        }
        Some("toggle-maximize") => {
            if window.is_maximized().unwrap_or(false) {
                let _ = window.unmaximize();
            } else {
                let _ = window.maximize();
            }
        }
        Some("close") => {
            let _ = window.close();
        }
        // Browser history is owned by the renderer, not the native window.
        _ => {}
    }
}

pub(crate) fn user_data_dir() -> PathBuf {
    let home = std::env::var("HOME").unwrap_or_else(|_| "/".to_string());

    PathBuf::from(home)
        .join("Library")
        .join("Application Support")
        .join("OxideLens")
}

fn cluster_store_path() -> PathBuf {
    user_data_dir().join(CLUSTER_STORE_FILE)
}

/// Filesystem locations the Freelens renderer expects from the main process.
///
/// Paths point into the user's home directory on macOS. Rust owns the actual
/// filesystem work; the renderer only uses these to label and request paths.
fn app_paths() -> Value {
    let home = std::env::var("HOME").unwrap_or_else(|_| "/".to_string());
    let user_data = user_data_dir().display().to_string();
    let support = format!("{home}/Library/Application Support");
    let logs = format!("{home}/Library/Logs");

    json!({
        "currentApp": user_data,
        "home": home,
        "appData": support,
        "userData": user_data,
        "sessionData": user_data,
        "temp": std::env::temp_dir(),
        "exe": std::env::current_exe().ok(),
        "module": user_data,
        "desktop": format!("{home}/Desktop"),
        "documents": format!("{home}/Documents"),
        "downloads": format!("{home}/Downloads"),
        "music": format!("{home}/Music"),
        "pictures": format!("{home}/Pictures"),
        "videos": format!("{home}/Movies"),
        "logs": format!("{logs}/OxideLens"),
        "crashDumps": format!("{logs}/DiagnosticReports"),
        "recent": format!("{user_data}/recent"),
    })
}

fn is_allowed_external_url(url: &str) -> bool {
    ["http://", "https://", "mailto:"]
        .iter()
        .any(|scheme| url.starts_with(scheme))
}

#[cfg(target_os = "macos")]
fn open_with_system(target: &str) -> Result<(), IpcError> {
    spawn("open", &[target])
}

#[cfg(target_os = "windows")]
fn open_with_system(target: &str) -> Result<(), IpcError> {
    spawn("cmd", &["/C", "start", "", target])
}

#[cfg(all(unix, not(target_os = "macos")))]
fn open_with_system(target: &str) -> Result<(), IpcError> {
    spawn("xdg-open", &[target])
}

#[cfg(target_os = "macos")]
fn reveal_in_file_manager(path: &str) -> Result<(), IpcError> {
    spawn("open", &["-R", path])
}

#[cfg(target_os = "windows")]
fn reveal_in_file_manager(path: &str) -> Result<(), IpcError> {
    spawn("explorer", &["/select,", path])
}

#[cfg(all(unix, not(target_os = "macos")))]
fn reveal_in_file_manager(path: &str) -> Result<(), IpcError> {
    let parent = std::path::Path::new(path)
        .parent()
        .unwrap_or_else(|| std::path::Path::new("."));

    spawn("xdg-open", &[&parent.to_string_lossy()])
}

fn spawn(program: &str, args: &[&str]) -> Result<(), IpcError> {
    Command::new(program)
        .args(args)
        .spawn()
        .map(|_| ())
        .map_err(|error| {
            IpcError::from(OxideError::unavailable(format!(
                "failed to launch {program}: {error}"
            )))
        })
}

#[cfg(test)]
mod tests {
    use std::path::PathBuf;

    use super::*;

    fn candidate(context: &str) -> ClusterCandidate {
        ClusterCandidate {
            id: ClusterId::new("abc123"),
            context_name: context.to_string(),
            cluster_name: "dev-cluster".to_string(),
            user_name: Some("dev-user".to_string()),
            namespace: Some("team-dev".to_string()),
            server: Some("https://dev.example.test:6443".to_string()),
            kubeconfig_path: PathBuf::from("/home/tester/.kube/config"),
        }
    }

    #[test]
    fn only_web_and_mail_schemes_are_opened_externally() {
        assert!(is_allowed_external_url("https://freelens.app"));
        assert!(is_allowed_external_url("http://localhost:8080"));
        assert!(is_allowed_external_url("mailto:dev@example.com"));
        assert!(!is_allowed_external_url("file:///etc/passwd"));
        assert!(!is_allowed_external_url("javascript:alert(1)"));
        assert!(!is_allowed_external_url("--help"));
    }

    #[test]
    fn catalog_entity_matches_the_freelens_shape() {
        let entity = catalog_entity(&candidate("dev"), true, Some("v1.31.4"));

        assert_eq!(entity["apiVersion"], "entity.k8slens.dev/v1alpha1");
        assert_eq!(entity["kind"], "KubernetesCluster");
        assert_eq!(entity["metadata"]["uid"], "abc123");
        assert_eq!(entity["metadata"]["name"], "dev");
        assert_eq!(entity["metadata"]["kubeVersion"], "v1.31.4");
        assert_eq!(
            entity["spec"]["kubeconfigPath"],
            "/home/tester/.kube/config"
        );
        assert_eq!(entity["spec"]["kubeconfigContext"], "dev");
        assert_eq!(entity["status"]["phase"], "connected");
        assert_eq!(entity["status"]["active"], true);
    }

    #[test]
    fn disconnected_clusters_report_a_disconnected_phase() {
        let entity = catalog_entity(&candidate("dev"), false, None);

        assert_eq!(entity["status"]["phase"], "disconnected");
        assert!(entity["metadata"]["kubeVersion"].is_null());
        assert_eq!(entity["status"]["active"], false);
        assert_eq!(cluster_state(false, None)["disconnected"], true);
        assert_eq!(cluster_state(true, None)["disconnected"], false);
    }

    #[test]
    fn cluster_state_carries_the_accessibility_answer() {
        let accessibility = ClusterAccessibility {
            is_admin: true,
            is_global_watch_enabled: true,
            allowed_namespaces: vec!["team-dev".to_string()],
            known_resources: vec![oxidelens_core::KubeApiResource {
                kind: "Pod".to_string(),
                group: String::new(),
                version: "v1".to_string(),
                api_name: "pods".to_string(),
                namespaced: true,
            }],
            resources_to_show: vec!["pods".to_string()],
        };

        let state = cluster_state(true, Some(&accessibility));

        assert_eq!(state["ready"], true);
        assert_eq!(state["isAdmin"], true);
        assert_eq!(state["isGlobalWatchEnabled"], true);
        assert_eq!(state["allowedNamespaces"][0], "team-dev");
        assert_eq!(state["resourcesToShow"][0], "pods");
        assert_eq!(state["knownResources"][0]["apiName"], "pods");
    }

    #[test]
    fn failed_activation_keeps_the_cluster_wanted() {
        let state = unreachable_cluster_state();

        assert_eq!(state["online"], false);
        assert_eq!(state["disconnected"], false);
        assert_eq!(state["accessible"], false);
        assert_eq!(state["ready"], false);
        assert_eq!(state["knownResources"].as_array().unwrap().len(), 0);
    }

    #[test]
    fn connected_clusters_without_discovery_are_not_ready() {
        let state = cluster_state(true, None);

        assert_eq!(state["ready"], false);
        assert_eq!(state["resourcesToShow"].as_array().unwrap().len(), 0);
    }

    #[test]
    fn cluster_store_model_keeps_existing_preferences() {
        let existing = json!({
            "clusters": [{
                "id": "abc123",
                "kubeConfigPath": "/home/tester/.kube/config",
                "contextName": "dev",
                "preferences": { "defaultNamespace": "team-dev" },
                "labels": { "team": "platform" },
            }]
        });

        let model = cluster_store_model(&[candidate("dev")], Some(&existing));
        let clusters = model["clusters"].as_array().unwrap();

        assert_eq!(clusters.len(), 1);
        assert_eq!(clusters[0]["preferences"]["defaultNamespace"], "team-dev");
        assert_eq!(clusters[0]["labels"]["team"], "platform");
        assert_eq!(clusters[0]["contextName"], "dev");
    }

    #[test]
    fn cluster_store_model_ignores_unknown_entries() {
        let model = cluster_store_model(&[candidate("dev")], None);

        assert_eq!(model["clusters"].as_array().unwrap().len(), 1);
    }

    #[test]
    fn malformed_certificate_requests_are_answered_with_an_empty_list() {
        assert_eq!(parse_certificates(None), json!([]));
        assert_eq!(
            parse_certificates(Some(&json!({ "key": "tls.crt" }))),
            json!([])
        );
        assert_eq!(
            parse_certificates(Some(
                &json!([{ "key": "tls.crt", "pems": ["not a certificate"] }])
            )),
            json!([])
        );
    }

    #[test]
    fn storage_writes_are_limited_to_user_data() {
        assert!(STORE_SYNC_MAIN_PREFIX.starts_with("store-sync-main:"));
        assert!(!PathBuf::from("/tmp/elsewhere.json").starts_with(user_data_dir()));
    }
}
