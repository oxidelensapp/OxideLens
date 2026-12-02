#![forbid(unsafe_code)]
#![cfg_attr(test, allow(clippy::unwrap_used, clippy::expect_used))]
//! OxideLens desktop shell.
//!
//! The shell wires the Tauri runtime to application services. Command handlers
//! stay thin: they validate inputs, delegate to `oxidelens-app`, and map errors
//! to the IPC envelope. Business logic belongs in the service crates.

mod commands;
mod error;
mod helm;
mod kube_proxy;
mod kubectl;
mod port_forward;
mod renderer_bridge;
mod state;
mod terminal;
mod user_store;

use std::sync::Arc;

use oxidelens_app::ClusterService;
use oxidelens_kube::{KubeClusterConnector, KubeconfigDiscovery};

pub use state::AppState;

/// Starts the Tauri application and blocks until the last window closes.
pub fn run() {
    init_tracing();
    user_store::apply_brand_defaults_in_user_dir();

    let loader = Arc::new(KubeconfigDiscovery::from_env());
    let connector = Arc::new(KubeClusterConnector::from_env());
    let state = AppState::new(Arc::new(ClusterService::new(loader, connector)));

    let context = tauri::generate_context!();
    tracing::debug!(
        with_global_tauri = context.config().app.with_global_tauri,
        frontend_dist = ?context.config().build.frontend_dist,
        "tauri configuration"
    );

    let app = match tauri::Builder::default()
        .manage(state)
        .invoke_handler(tauri::generate_handler![
            commands::list_clusters,
            commands::connect_cluster,
            commands::disconnect_cluster,
            commands::list_connections,
            commands::list_namespaces,
            commands::list_pods,
            commands::get_pod_detail,
            commands::get_pod_manifest,
            commands::start_pod_logs,
            commands::stop_pod_logs,
            renderer_bridge::freelens_ipc_invoke,
            renderer_bridge::freelens_ipc_send,
            renderer_bridge::freelens_open_external,
            renderer_bridge::freelens_open_path,
            renderer_bridge::freelens_show_item_in_folder,
            kube_proxy::freelens_kube_request,
            kube_proxy::freelens_kube_watch,
            kube_proxy::freelens_kube_watch_cancel,
            terminal::freelens_shell_open,
            terminal::freelens_shell_write,
            terminal::freelens_shell_resize,
            terminal::freelens_shell_close,
            helm::freelens_helm_release_history,
            helm::freelens_helm_release_values,
            port_forward::freelens_port_forward_start,
            port_forward::freelens_port_forward_get,
            port_forward::freelens_port_forward_stop
        ])
        .on_window_event(|window, event| {
            use tauri::Manager;

            // The renderer keeps the system appearance in a MobX box and only
            // learns about a change from this message.
            if let tauri::WindowEvent::ThemeChanged(theme) = event {
                let name = match theme {
                    tauri::Theme::Light => "light",
                    tauri::Theme::Dark => "dark",
                    _ => return,
                };

                if let Err(error) = renderer_bridge::emit_renderer_event(
                    window.app_handle(),
                    "system-theme-type-update",
                    vec![serde_json::json!(name)],
                ) {
                    tracing::warn!(?error, "failed to broadcast the system theme change");
                }
            }
        })
        .build(context)
    {
        Ok(app) => app,
        Err(error) => {
            tracing::error!(%error, "failed to build the OxideLens desktop shell");
            std::process::exit(1);
        }
    };

    app.run(|handle, event| {
        if let tauri::RunEvent::Exit = event {
            use tauri::Manager;

            let state = handle.state::<AppState>();

            // Child processes do not end with their parent: a PTY ignores the
            // shell closing, and kubectl keeps its listener, so stop both.
            state.terminals.close_all();
            state.port_forwards.close_all();
        }
    });
}

fn init_tracing() {
    let filter = tracing_subscriber::EnvFilter::try_from_default_env()
        .unwrap_or_else(|_| tracing_subscriber::EnvFilter::new("info"));
    let _ = tracing_subscriber::fmt().with_env_filter(filter).try_init();
}
