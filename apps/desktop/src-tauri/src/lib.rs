#![forbid(unsafe_code)]
#![cfg_attr(test, allow(clippy::unwrap_used, clippy::expect_used))]
//! OxideLens desktop shell.
//!
//! The shell wires the Tauri runtime to application services. Command handlers
//! stay thin: they validate inputs, delegate to `oxidelens-app`, and map errors
//! to the IPC envelope. Business logic belongs in the service crates.

mod commands;
mod error;
mod state;

use std::sync::Arc;

use oxidelens_app::ClusterService;
use oxidelens_kube::{KubeClusterConnector, KubeconfigDiscovery};

pub use state::AppState;

/// Starts the Tauri application and blocks until the last window closes.
pub fn run() {
    init_tracing();

    let loader = Arc::new(KubeconfigDiscovery::from_env());
    let connector = Arc::new(KubeClusterConnector::from_env());
    let state = AppState {
        clusters: Arc::new(ClusterService::new(loader, connector)),
    };

    let result = tauri::Builder::default()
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
            commands::stop_pod_logs
        ])
        .run(tauri::generate_context!());

    if let Err(error) = result {
        tracing::error!(%error, "failed to run the OxideLens desktop shell");
        std::process::exit(1);
    }
}

fn init_tracing() {
    let filter = tracing_subscriber::EnvFilter::try_from_default_env()
        .unwrap_or_else(|_| tracing_subscriber::EnvFilter::new("info"));
    let _ = tracing_subscriber::fmt().with_env_filter(filter).try_init();
}
