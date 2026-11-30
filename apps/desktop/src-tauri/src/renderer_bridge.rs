//! Compatibility bridge for the vendored Freelens renderer.
//!
//! The renderer was written against Electron's `ipcRenderer`. Its browser shim
//! forwards every `invoke` and `send` here, keyed by the original channel name.
//! Handlers stay thin: they translate a channel into a service call or a
//! window action. Anything not implemented yet returns `null` so a missing
//! main-process feature degrades to an empty result instead of crashing the
//! renderer.

use std::process::Command;

use oxidelens_core::OxideError;
use serde_json::{Value, json};
use tauri::{AppHandle, Emitter, State, Window};

use crate::{error::IpcError, state::AppState};

/// Channel name used for the renderer's single Tauri event subscription.
pub const FREELENS_IPC_EVENT: &str = "freelens:ipc";

/// Handles an `ipcRenderer.invoke` call from the renderer.
#[tauri::command]
pub async fn freelens_ipc_invoke(
    window: Window,
    state: State<'_, AppState>,
    channel: String,
    args: Vec<Value>,
) -> Result<Value, IpcError> {
    tracing::debug!(%channel, "renderer ipc invoke");

    let response = match channel.as_str() {
        "cluster:states" => {
            let states: Vec<Value> = state
                .clusters
                .connections()
                .await
                .iter()
                .map(|connection| {
                    json!({
                        "id": connection.cluster.id,
                        "state": {
                            "online": true,
                            "disconnected": false,
                            "accessible": true,
                            "ready": true,
                            "isAdmin": false,
                            "allowedNamespaces": [],
                            "resourcesToShow": [],
                            "knownResources": [],
                            "isGlobalWatchEnabled": false,
                        }
                    })
                })
                .collect();

            Value::Array(states)
        }
        "extension-discovery:state" => json!({ "isLoaded": true }),
        "extension-loader:main:state" => Value::Array(Vec::new()),
        "extension-loader:main:load-failures" => Value::Array(Vec::new()),
        // Requested through the messaging layer before the application starts.
        "app-paths" => app_paths(),
        "initial-imported-themes" => json!({ "themes": [], "invalidFiles": [] }),
        "build-version" => json!(env!("CARGO_PKG_VERSION")),
        "enabled-extensions-persistent-storage-version" => json!("0.1.0"),
        "sync-box-initial-value-channel" => Value::Array(Vec::new()),
        "initial-cluster-state-sync" => Value::Array(Vec::new()),
        "initial-system-theme-type" => json!("dark"),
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
/// renderer's listeners are exercised with an empty, well-formed payload.
#[tauri::command]
pub async fn freelens_ipc_send(
    app: AppHandle,
    channel: String,
    args: Vec<Value>,
) -> Result<(), IpcError> {
    tracing::debug!(%channel, arg_count = args.len(), "renderer ipc send");

    match channel.as_str() {
        "catalog:init" => emit_to_renderer(&app, "catalog:items", vec![Value::Array(Vec::new())])?,
        "extension-loader:bundled-extensions-loaded" => {}
        _ => {}
    }

    Ok(())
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

/// Filesystem locations the Freelens renderer expects from the main process.
///
/// Paths point into the user's home directory on macOS. Rust owns the actual
/// filesystem work; the renderer only uses these to label and request paths.
fn app_paths() -> Value {
    let home = std::env::var("HOME").unwrap_or_else(|_| "/".to_string());
    let support = format!("{home}/Library/Application Support");
    let logs = format!("{home}/Library/Logs");

    json!({
        "currentApp": format!("{support}/OxideLens"),
        "home": home,
        "appData": support,
        "userData": format!("{support}/OxideLens"),
        "sessionData": format!("{support}/OxideLens"),
        "temp": std::env::temp_dir(),
        "exe": std::env::current_exe().ok(),
        "module": format!("{support}/OxideLens"),
        "desktop": format!("{home}/Desktop"),
        "documents": format!("{home}/Documents"),
        "downloads": format!("{home}/Downloads"),
        "music": format!("{home}/Music"),
        "pictures": format!("{home}/Pictures"),
        "videos": format!("{home}/Movies"),
        "logs": format!("{logs}/OxideLens"),
        "crashDumps": format!("{logs}/DiagnosticReports"),
        "recent": format!("{support}/OxideLens/recent"),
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
    use super::*;

    #[test]
    fn only_web_and_mail_schemes_are_opened_externally() {
        assert!(is_allowed_external_url("https://freelens.app"));
        assert!(is_allowed_external_url("http://localhost:8080"));
        assert!(is_allowed_external_url("mailto:dev@example.com"));
        assert!(!is_allowed_external_url("file:///etc/passwd"));
        assert!(!is_allowed_external_url("javascript:alert(1)"));
        assert!(!is_allowed_external_url("--help"));
    }
}
