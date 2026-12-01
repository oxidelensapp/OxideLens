//! Port forwarding for the vendored renderer.
//!
//! Freelens asks its main process to forward a pod or service port through the
//! local `/api/pods/port-forward/...` routes, which spawn `kubectl
//! port-forward`. The webview has no such routes, so `oxide/kube-proxy.ts`
//! translates them into the commands here. Rust owns the process: credentials
//! stay in the kubeconfig, Kubernetes names are validated before they become
//! arguments, and the renderer only receives the local port.

use std::{
    collections::HashMap,
    io::{BufRead, BufReader},
    process::{Child, Command, Stdio},
    sync::{
        Arc, Mutex,
        atomic::{AtomicBool, Ordering},
        mpsc,
    },
    time::{Duration, Instant},
};

use oxidelens_core::{ClusterId, OxideError};
use serde::Deserialize;
use tauri::State;

use crate::{
    error::IpcError,
    kubectl::{is_dns_label, is_dns_subdomain, resolve_kubectl},
    state::AppState,
};

/// How long `kubectl` may take to print the local port.
const START_TIMEOUT: Duration = Duration::from_secs(15);

/// Identity of a forward, matching `PortForward.getPortforward` upstream: the
/// local port is not part of it.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
struct ForwardKey {
    cluster_id: String,
    namespace: String,
    kind: String,
    name: String,
    port: u16,
}

/// A port-forward request from the renderer's `/api/pods/port-forward` client.
#[derive(Clone, Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PortForwardRequest {
    pub cluster_id: String,
    pub namespace: String,
    pub kind: String,
    pub name: String,
    pub port: u16,
    #[serde(default)]
    pub forward_port: u16,
    #[serde(default)]
    pub address: Option<String>,
}

impl PortForwardRequest {
    fn key(&self) -> ForwardKey {
        ForwardKey {
            cluster_id: self.cluster_id.clone(),
            namespace: self.namespace.clone(),
            kind: self.kind.clone(),
            name: self.name.clone(),
            port: self.port,
        }
    }
}

/// A running `kubectl port-forward` process.
pub struct Forward {
    key: ForwardKey,
    local_port: u16,
    child: Mutex<Child>,
    stopped: AtomicBool,
}

/// Forwards started on behalf of the renderer.
#[derive(Default)]
pub struct PortForwardRegistry {
    entries: Mutex<HashMap<ForwardKey, Arc<Forward>>>,
}

impl PortForwardRegistry {
    fn get(&self, key: &ForwardKey) -> Option<Arc<Forward>> {
        let mut entries = self
            .entries
            .lock()
            .unwrap_or_else(|error| error.into_inner());

        if entries
            .get(key)
            .is_some_and(|forward| forward.stopped.load(Ordering::Relaxed))
        {
            entries.remove(key);
        }

        entries.get(key).cloned()
    }

    fn insert(&self, forward: Arc<Forward>) {
        let mut entries = self
            .entries
            .lock()
            .unwrap_or_else(|error| error.into_inner());
        let previous = entries.insert(forward.key.clone(), forward);

        if let Some(previous) = previous {
            kill(&previous);
        }
    }

    fn remove(&self, key: &ForwardKey) -> Option<Arc<Forward>> {
        self.entries
            .lock()
            .unwrap_or_else(|error| error.into_inner())
            .remove(key)
    }

    /// Removes `forward` only if it is still the entry stored under `key`.
    ///
    /// A forward that stopped just as it was being replaced must not remove
    /// its replacement from the registry.
    fn remove_if_same(&self, key: &ForwardKey, forward: &Arc<Forward>) {
        let mut entries = self
            .entries
            .lock()
            .unwrap_or_else(|error| error.into_inner());

        if entries
            .get(key)
            .is_some_and(|current| Arc::ptr_eq(current, forward))
        {
            entries.remove(key);
        }
    }

    /// Stops every forward, for application shutdown.
    pub fn close_all(&self) {
        let mut entries = self
            .entries
            .lock()
            .unwrap_or_else(|error| error.into_inner());

        for (_, forward) in entries.drain() {
            kill(&forward);
        }
    }

    /// Stops every forward that belongs to `cluster_id`.
    pub fn close_for_cluster(&self, cluster_id: &ClusterId) {
        let mut entries = self
            .entries
            .lock()
            .unwrap_or_else(|error| error.into_inner());
        let stale: Vec<ForwardKey> = entries
            .keys()
            .filter(|key| key.cluster_id == cluster_id.as_str())
            .cloned()
            .collect();

        for key in stale {
            if let Some(forward) = entries.remove(&key) {
                kill(&forward);
            }
        }
    }
}

fn kill(forward: &Forward) {
    forward.stopped.store(true, Ordering::Relaxed);

    let mut child = forward
        .child
        .lock()
        .unwrap_or_else(|error| error.into_inner());
    let _ = child.kill();
    let _ = child.wait();
}

/// Starts a forward and returns the local port it listens on.
#[tauri::command]
pub async fn freelens_port_forward_start(
    state: State<'_, AppState>,
    request: PortForwardRequest,
) -> Result<u16, IpcError> {
    if !matches!(request.kind.as_str(), "pod" | "service") {
        return Err(IpcError::from(OxideError::invalid_input(format!(
            "port-forward kind \"{}\" is not supported",
            request.kind
        ))));
    }

    if !is_dns_label(&request.namespace) {
        return Err(IpcError::from(OxideError::invalid_input(format!(
            "invalid namespace name \"{}\"",
            request.namespace
        ))));
    }

    let valid_name = if request.kind == "pod" {
        is_dns_subdomain(&request.name)
    } else {
        is_dns_label(&request.name)
    };

    if !valid_name {
        return Err(IpcError::from(OxideError::invalid_input(format!(
            "invalid resource name \"{}\"",
            request.name
        ))));
    }

    if request.port == 0 {
        return Err(IpcError::from(OxideError::invalid_input(
            "remote port must not be zero".to_string(),
        )));
    }

    let address = normalized_address(request.address.as_deref())?;
    let key = request.key();

    if let Some(forward) = state.port_forwards.get(&key) {
        return Ok(forward.local_port);
    }

    let candidate = state
        .clusters
        .list_clusters()
        .await
        .map_err(IpcError::from)?
        .into_iter()
        .find(|candidate| candidate.id.as_str() == request.cluster_id)
        .ok_or_else(|| {
            OxideError::NotFound(format!(
                "cluster context \"{}\" was not found",
                request.cluster_id
            ))
        })?;

    let forward_port = request.forward_port;
    let forward = tokio::task::spawn_blocking(move || {
        start_forward(
            &key,
            &candidate.context_name,
            &candidate.kubeconfig_path.display().to_string(),
            forward_port,
            &address,
        )
    })
    .await
    .map_err(|error| IpcError::from(OxideError::internal(error.to_string())))??;

    let local_port = forward.local_port;
    let key = forward.key.clone();
    let registry = state.port_forwards.clone();

    state.port_forwards.insert(forward.clone());

    std::thread::spawn(move || monitor(forward, registry, key));

    Ok(local_port)
}

/// Returns the port of an active forward, or `None` when it is not running.
#[tauri::command]
pub async fn freelens_port_forward_get(
    state: State<'_, AppState>,
    request: PortForwardRequest,
) -> Result<Option<u16>, IpcError> {
    Ok(state
        .port_forwards
        .get(&request.key())
        .map(|forward| forward.local_port))
}

/// Stops a forward. Stopping one that is not running is not an error.
#[tauri::command]
pub async fn freelens_port_forward_stop(
    state: State<'_, AppState>,
    request: PortForwardRequest,
) -> Result<(), IpcError> {
    if let Some(forward) = state.port_forwards.remove(&request.key()) {
        tokio::task::spawn_blocking(move || kill(&forward))
            .await
            .map_err(|error| IpcError::from(OxideError::internal(error.to_string())))?;
    }

    Ok(())
}

fn normalized_address(address: Option<&str>) -> Result<String, IpcError> {
    let address = address
        .unwrap_or("localhost")
        .replace(char::is_whitespace, "");

    if address.is_empty()
        || address.len() > 128
        || address.starts_with('-')
        || !address.bytes().all(|byte| {
            byte.is_ascii_alphanumeric() || matches!(byte, b'.' | b',' | b':' | b'-' | b'_')
        })
    {
        return Err(IpcError::from(OxideError::invalid_input(format!(
            "invalid forward address \"{address}\""
        ))));
    }

    Ok(address)
}

fn start_forward(
    key: &ForwardKey,
    context: &str,
    kubeconfig: &str,
    forward_port: u16,
    address: &str,
) -> Result<Arc<Forward>, IpcError> {
    let mut command = Command::new(resolve_kubectl());
    command
        .args([
            "--context",
            context,
            "--kubeconfig",
            kubeconfig,
            "port-forward",
            "--address",
            address,
            "-n",
            &key.namespace,
            &format!("{}/{}", key.kind, key.name),
            &format!("{forward_port}:{}", key.port),
        ])
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped());

    tracing::debug!(
        cluster = %key.cluster_id,
        resource = %format!("{}/{}", key.kind, key.name),
        port = key.port,
        forward_port,
        "starting a port-forward"
    );

    let mut child = command
        .spawn()
        .map_err(|error| OxideError::unavailable(format!("failed to start kubectl: {error}")))?;
    let stdout = child.stdout.take();
    let stderr = child.stderr.take();
    let (port_tx, port_rx) = mpsc::channel::<u16>();
    let errors = Arc::new(Mutex::new(Vec::new()));

    if let Some(stdout) = stdout {
        std::thread::spawn(move || {
            for line in BufReader::new(stdout).lines() {
                let Ok(line) = line else {
                    return;
                };

                tracing::debug!(%line, "port-forward stdout");

                if let Some(port) = forwarding_port(&line)
                    && port_tx.send(port).is_err()
                {
                    // The start already returned; keep draining so kubectl can
                    // keep writing "Handling connection" lines.
                }
            }
        });
    }

    if let Some(stderr) = stderr {
        let errors = errors.clone();

        std::thread::spawn(move || {
            for line in BufReader::new(stderr).lines() {
                let Ok(line) = line else {
                    return;
                };

                tracing::debug!(%line, "port-forward stderr");

                if let Ok(mut errors) = errors.lock()
                    && errors.len() < 8
                {
                    errors.push(line);
                }
            }
        });
    }

    let deadline = Instant::now() + START_TIMEOUT;

    loop {
        if let Ok(port) = port_rx.recv_timeout(Duration::from_millis(100)) {
            return Ok(Arc::new(Forward {
                key: key.clone(),
                local_port: port,
                child: Mutex::new(child),
                stopped: AtomicBool::new(false),
            }));
        }

        if let Ok(Some(status)) = child.try_wait() {
            // Let the stderr thread drain the last lines of the failure.
            std::thread::sleep(Duration::from_millis(100));

            let message = error_message(&errors);

            return Err(IpcError::from(OxideError::unavailable(
                if message.is_empty() {
                    format!("kubectl exited with {status} before forwarding a port")
                } else {
                    message
                },
            )));
        }

        if Instant::now() >= deadline {
            let _ = child.kill();
            let _ = child.wait();

            return Err(IpcError::from(OxideError::unavailable(
                "kubectl did not open the forwarded port in time".to_string(),
            )));
        }
    }
}

fn error_message(errors: &Arc<Mutex<Vec<String>>>) -> String {
    let lines = errors
        .lock()
        .map(|errors| errors.clone())
        .unwrap_or_default();
    let message = lines.join("\n");
    let message = message.trim();

    message.chars().take(800).collect()
}

/// Extracts the local port from `Forwarding from 127.0.0.1:61477 -> 80`.
fn forwarding_port(line: &str) -> Option<u16> {
    let rest = line.trim().strip_prefix("Forwarding from ")?;
    let address = rest.split(" ->").next()?;
    let port = address.rsplit(':').next()?;

    port.parse().ok()
}

fn monitor(forward: Arc<Forward>, registry: Arc<PortForwardRegistry>, key: ForwardKey) {
    loop {
        {
            let mut child = forward
                .child
                .lock()
                .unwrap_or_else(|error| error.into_inner());

            match child.try_wait() {
                Ok(Some(_)) | Err(_) => break,
                Ok(None) => {}
            }
        }

        std::thread::sleep(Duration::from_secs(1));
    }

    forward.stopped.store(true, Ordering::Relaxed);
    registry.remove_if_same(&key, &forward);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_the_forwarded_port_from_kubectl_output() {
        assert_eq!(
            forwarding_port("Forwarding from 127.0.0.1:61477 -> 80"),
            Some(61477)
        );
        assert_eq!(
            forwarding_port("Forwarding from [::1]:61477 -> 80"),
            Some(61477)
        );
        assert_eq!(forwarding_port("Handling connection for 61477"), None);
        assert_eq!(forwarding_port("error: unable to forward port"), None);
    }

    #[test]
    fn normalizes_and_validates_forward_addresses() {
        assert_eq!(normalized_address(None).unwrap(), "localhost");
        assert_eq!(normalized_address(Some("127.0.0.1")).unwrap(), "127.0.0.1");
        assert_eq!(
            normalized_address(Some(" 127.0.0.1,::1 ")).unwrap(),
            "127.0.0.1,::1"
        );
        assert!(normalized_address(Some("-x")).is_err());
        assert!(normalized_address(Some("bad;host")).is_err());
        assert!(normalized_address(Some("")).is_err());
    }
}
