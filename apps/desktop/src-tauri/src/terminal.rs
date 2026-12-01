//! Terminal sessions for the vendored renderer.
//!
//! The renderer opens a WebSocket for every terminal tab and speaks Freelens'
//! `TerminalMessage` JSON protocol over it. A webview has no local proxy to
//! upgrade that socket, so `oxide/terminal-socket.ts` hands the request to the
//! commands here instead and Rust owns the PTY. Local shells run the user's
//! shell, and pod terminals run `kubectl exec`/`attach`, which keeps credential
//! handling and the Kubernetes protocol out of the renderer.

use std::{
    collections::HashMap,
    io::{Read, Write},
    path::PathBuf,
    sync::{Arc, Mutex},
};

use oxidelens_core::{ClusterId, OxideError};
use portable_pty::{ChildKiller, CommandBuilder, MasterPty, PtySize, native_pty_system};
use serde::{Deserialize, Serialize};
use tauri::{State, ipc::Channel};

use crate::{error::IpcError, state::AppState};

/// The shell a terminal tab asks for.
#[derive(Clone, Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ShellRequest {
    /// Identifier the renderer uses for this socket; unique per connection.
    pub id: String,
    /// Cluster hosting the terminal, absent for a standalone shell.
    pub cluster_id: Option<String>,
    /// One of `standalone`, `local`, `pod-exec`, `pod-attach`, `node`.
    #[serde(default = "default_kind")]
    pub kind: String,
    pub namespace: Option<String>,
    pub pod: Option<String>,
    pub container: Option<String>,
    /// Whether the pod runs Windows containers, whose shell is PowerShell.
    #[serde(default)]
    pub windows: bool,
    #[serde(default = "default_columns")]
    pub columns: u16,
    #[serde(default = "default_rows")]
    pub rows: u16,
}

fn default_kind() -> String {
    "standalone".to_string()
}

fn default_columns() -> u16 {
    80
}

fn default_rows() -> u16 {
    24
}

/// One frame pushed to the renderer's terminal socket.
#[derive(Clone, Debug, Serialize)]
#[serde(tag = "type", rename_all = "camelCase")]
pub enum TerminalEvent {
    /// A message of the Freelens terminal protocol.
    Message { message: TerminalMessage },
    /// The process ended; the shim closes the socket with this code.
    Closed { code: i32 },
    /// The session could not start or broke; the shim raises a socket error.
    Error { message: String },
}

/// A message of the Freelens terminal protocol.
#[derive(Clone, Debug, Serialize)]
#[serde(tag = "type", rename_all = "lowercase")]
pub enum TerminalMessage {
    Stdout { data: String },
    Status { data: TerminalStatus },
    Connected,
}

/// The transient status line a shell session shows while it starts.
#[derive(Clone, Debug, Serialize)]
pub struct TerminalStatus {
    message: String,
    level: &'static str,
}

/// A live PTY and the process running inside it.
pub struct TerminalSession {
    /// Cluster the terminal belongs to; disconnecting it stops the session.
    cluster_id: Option<ClusterId>,
    writer: Mutex<Box<dyn Write + Send>>,
    killer: Mutex<Box<dyn ChildKiller + Send + Sync>>,
    master: Mutex<Box<dyn MasterPty + Send>>,
}

/// Terminals started on behalf of the renderer, keyed by the renderer's id.
#[derive(Default)]
pub struct TerminalRegistry {
    sessions: Mutex<HashMap<String, Arc<TerminalSession>>>,
}

impl TerminalRegistry {
    fn insert(&self, id: String, session: Arc<TerminalSession>) {
        let mut sessions = self
            .sessions
            .lock()
            .unwrap_or_else(|error| error.into_inner());

        if let Some(previous) = sessions.insert(id, session) {
            kill(&previous);
        }
    }

    fn get(&self, id: &str) -> Option<Arc<TerminalSession>> {
        self.sessions
            .lock()
            .unwrap_or_else(|error| error.into_inner())
            .get(id)
            .cloned()
    }

    fn remove(&self, id: &str) -> Option<Arc<TerminalSession>> {
        self.sessions
            .lock()
            .unwrap_or_else(|error| error.into_inner())
            .remove(id)
    }

    /// Stops every terminal that targets `cluster_id`.
    pub fn close_for_cluster(&self, cluster_id: &ClusterId) {
        let mut sessions = self
            .sessions
            .lock()
            .unwrap_or_else(|error| error.into_inner());
        let stale: Vec<String> = sessions
            .iter()
            .filter(|(_, session)| session.cluster_id.as_ref() == Some(cluster_id))
            .map(|(id, _)| id.clone())
            .collect();

        for id in stale {
            if let Some(session) = sessions.remove(&id) {
                kill(&session);
            }
        }
    }
}

fn kill(session: &TerminalSession) {
    let mut killer = session
        .killer
        .lock()
        .unwrap_or_else(|error| error.into_inner());

    let _ = killer.kill();
}

fn status(message: impl Into<String>, level: &'static str) -> TerminalMessage {
    TerminalMessage::Status {
        data: TerminalStatus {
            message: message.into(),
            level,
        },
    }
}

fn stdout(data: impl Into<String>) -> TerminalMessage {
    TerminalMessage::Stdout { data: data.into() }
}

/// Opens a terminal and streams it over `events`.
#[tauri::command]
pub async fn freelens_shell_open(
    state: State<'_, AppState>,
    request: ShellRequest,
    events: Channel<TerminalEvent>,
) -> Result<(), IpcError> {
    if request.id.trim().is_empty() {
        return Err(IpcError::from(OxideError::invalid_input(
            "terminal id must not be empty".to_string(),
        )));
    }

    let _ = events.send(TerminalEvent::Message {
        message: status("Starting shell ...", "info"),
    });

    let command = shell_command(&state, &request).await?;
    let size = PtySize {
        rows: request.rows.max(1),
        cols: request.columns.max(1),
        pixel_width: 0,
        pixel_height: 0,
    };
    let cluster_id = request.cluster_id.clone().map(ClusterId::new);
    let id = request.id.clone();

    let result = spawn_terminal(command, size, events.clone(), cluster_id, id);

    match result {
        Ok(session) => {
            state.terminals.insert(request.id, session);

            Ok(())
        }
        Err(error) => {
            let message = error.to_string();
            let _ = events.send(TerminalEvent::Error {
                message: message.clone(),
            });

            Err(IpcError::from(OxideError::unavailable(message)))
        }
    }
}

/// Writes standard input to a terminal.
#[tauri::command]
pub async fn freelens_shell_write(
    state: State<'_, AppState>,
    id: String,
    data: String,
) -> Result<(), IpcError> {
    let Some(session) = state.terminals.get(&id) else {
        return Err(IpcError::from(OxideError::NotFound(format!(
            "terminal \"{id}\" is not open"
        ))));
    };

    tokio::task::spawn_blocking(move || {
        let mut writer = session
            .writer
            .lock()
            .unwrap_or_else(|error| error.into_inner());

        writer.write_all(data.as_bytes())
    })
    .await
    .map_err(|error| IpcError::from(OxideError::internal(error.to_string())))?
    .map_err(|error| IpcError::from(OxideError::internal(error.to_string())))?;

    Ok(())
}

/// Resizes a terminal's PTY.
#[tauri::command]
pub async fn freelens_shell_resize(
    state: State<'_, AppState>,
    id: String,
    columns: u16,
    rows: u16,
) -> Result<(), IpcError> {
    let Some(session) = state.terminals.get(&id) else {
        return Err(IpcError::from(OxideError::NotFound(format!(
            "terminal \"{id}\" is not open"
        ))));
    };

    tokio::task::spawn_blocking(move || {
        let master = session
            .master
            .lock()
            .unwrap_or_else(|error| error.into_inner());

        master.resize(PtySize {
            rows: rows.max(1),
            cols: columns.max(1),
            pixel_width: 0,
            pixel_height: 0,
        })
    })
    .await
    .map_err(|error| IpcError::from(OxideError::internal(error.to_string())))?
    .map_err(|error| IpcError::from(OxideError::internal(error.to_string())))?;

    Ok(())
}

/// Closes a terminal and ends its process.
#[tauri::command]
pub async fn freelens_shell_close(state: State<'_, AppState>, id: String) -> Result<(), IpcError> {
    if let Some(session) = state.terminals.remove(&id) {
        tokio::task::spawn_blocking(move || kill(&session))
            .await
            .map_err(|error| IpcError::from(OxideError::internal(error.to_string())))?;
    }

    Ok(())
}

/// Builds the command a terminal runs.
///
/// Kubernetes names are validated because they end up as `kubectl` arguments,
/// and the kubeconfig path and context come from the shell's own candidate
/// list rather than from the renderer.
async fn shell_command(
    state: &AppState,
    request: &ShellRequest,
) -> Result<CommandBuilder, IpcError> {
    tracing::debug!(
        kind = %request.kind,
        cluster = ?request.cluster_id,
        namespace = ?request.namespace,
        pod = ?request.pod,
        "building a terminal command"
    );

    match request.kind.as_str() {
        "standalone" | "local" => Ok(local_shell()),
        "pod-exec" | "pod-attach" => {
            let cluster_id = request.cluster_id.as_deref().ok_or_else(|| {
                IpcError::from(OxideError::invalid_input(
                    "a pod terminal needs a cluster".to_string(),
                ))
            })?;
            let namespace = request.namespace.as_deref().unwrap_or("default");
            let pod = request.pod.as_deref().unwrap_or_default();

            if !is_dns_label(namespace) {
                return Err(IpcError::from(OxideError::invalid_input(format!(
                    "invalid namespace name \"{namespace}\""
                ))));
            }

            if !is_dns_subdomain(pod) {
                return Err(IpcError::from(OxideError::invalid_input(format!(
                    "invalid pod name \"{pod}\""
                ))));
            }

            if let Some(container) = request.container.as_deref()
                && !is_dns_label(container)
            {
                return Err(IpcError::from(OxideError::invalid_input(format!(
                    "invalid container name \"{container}\""
                ))));
            }

            let candidate = state
                .clusters
                .list_clusters()
                .await
                .map_err(IpcError::from)?
                .into_iter()
                .find(|candidate| candidate.id.as_str() == cluster_id)
                .ok_or_else(|| {
                    OxideError::NotFound(format!("cluster context \"{cluster_id}\" was not found"))
                })?;
            let mut command = CommandBuilder::new(resolve_kubectl());
            command.args([
                "--context",
                &candidate.context_name,
                "--kubeconfig",
                &candidate.kubeconfig_path.display().to_string(),
            ]);

            if request.kind == "pod-attach" {
                command.args(["attach", "-it", "-n", namespace, pod]);
            } else {
                command.args(["exec", "-it", "-n", namespace, pod]);
            }

            if let Some(container) = request.container.as_deref() {
                command.args(["-c", container]);
            }

            if request.kind == "pod-exec" {
                if request.windows {
                    command.args(["--", "powershell.exe", "-NoLogo"]);
                } else {
                    command.args([
                        "--",
                        "/bin/sh",
                        "-c",
                        "command -v bash >/dev/null 2>&1 && exec bash; \
                         command -v ash >/dev/null 2>&1 && exec ash; exec sh",
                    ]);
                }
            }

            Ok(command)
        }
        other => Err(IpcError::from(OxideError::invalid_input(format!(
            "terminal kind \"{other}\" is not supported"
        )))),
    }
}

/// Builds the user's own shell with a PATH that works for a GUI launch.
fn local_shell() -> CommandBuilder {
    let shell = std::env::var("SHELL")
        .ok()
        .filter(|shell| !shell.trim().is_empty())
        .or_else(|| {
            ["/bin/zsh", "/bin/bash", "/bin/sh"]
                .into_iter()
                .find(|path| std::path::Path::new(path).exists())
                .map(str::to_string)
        })
        .unwrap_or_else(|| "/bin/sh".to_string());
    let mut command = CommandBuilder::new(shell);
    let path = std::env::var("PATH").unwrap_or_default();
    let fallback = "/opt/homebrew/bin:/usr/local/bin:/usr/bin:/bin:/usr/sbin:/sbin";

    command.env(
        "PATH",
        if path.is_empty() {
            fallback.to_string()
        } else {
            format!("{path}:{fallback}")
        },
    );
    command.env("TERM", "xterm-256color");
    command.env("COLORTERM", "truecolor");

    command
}

/// Resolves `kubectl` even when the app was started outside a login shell.
fn resolve_kubectl() -> String {
    if let Some(path) = std::env::var_os("KUBECTL")
        && !path.is_empty()
    {
        return PathBuf::from(path).display().to_string();
    }

    let candidates = [
        "/opt/homebrew/bin/kubectl",
        "/usr/local/bin/kubectl",
        "/usr/bin/kubectl",
    ];

    for candidate in candidates {
        if std::path::Path::new(candidate).is_file() {
            return candidate.to_string();
        }
    }

    "kubectl".to_string()
}

fn spawn_terminal(
    command: CommandBuilder,
    size: PtySize,
    events: Channel<TerminalEvent>,
    cluster_id: Option<ClusterId>,
    id: String,
) -> Result<Arc<TerminalSession>, OxideError> {
    let pty = native_pty_system()
        .openpty(size)
        .map_err(|error| OxideError::unavailable(format!("failed to open a PTY: {error}")))?;
    let mut child = pty
        .slave
        .spawn_command(command)
        .map_err(|error| OxideError::unavailable(format!("failed to start the shell: {error}")))?;
    let reader = pty
        .master
        .try_clone_reader()
        .map_err(|error| OxideError::unavailable(format!("failed to read the PTY: {error}")))?;
    let writer = pty
        .master
        .take_writer()
        .map_err(|error| OxideError::unavailable(format!("failed to write to the PTY: {error}")))?;
    let killer = child.clone_killer();

    let session = Arc::new(TerminalSession {
        cluster_id,
        writer: Mutex::new(writer),
        killer: Mutex::new(killer),
        master: Mutex::new(pty.master),
    });

    let _ = events.send(TerminalEvent::Message {
        message: TerminalMessage::Connected,
    });
    let reader_events = events.clone();
    tauri::async_runtime::spawn_blocking(move || read_terminal(reader, reader_events));

    tauri::async_runtime::spawn_blocking(move || {
        let code = child
            .wait()
            .map(|status| status.exit_code() as i32)
            .unwrap_or(1);
        let _ = events.send(TerminalEvent::Message {
            message: stdout(format!("\n\x1b[0m\x1b[1m[Process exited with code {code}]")),
        });
        let _ = events.send(TerminalEvent::Closed { code });
    });

    tracing::debug!(terminal = %id, "started a terminal session");

    Ok(session)
}

fn read_terminal(mut reader: Box<dyn Read + Send>, events: Channel<TerminalEvent>) {
    let mut buffer = [0u8; 8192];
    let mut pending = Vec::new();

    loop {
        match reader.read(&mut buffer) {
            Ok(0) => break,
            Ok(read) => {
                let data = decode_utf8(&mut pending, &buffer[..read]);

                if data.is_empty() {
                    continue;
                }

                if events
                    .send(TerminalEvent::Message {
                        message: stdout(data),
                    })
                    .is_err()
                {
                    break;
                }
            }
            Err(error) => {
                tracing::debug!(%error, "terminal read failed");
                break;
            }
        }
    }
}

/// Decodes a PTY chunk without splitting multi-byte characters across chunks.
///
/// A read can end in the middle of a UTF-8 sequence; the incomplete tail is
/// kept for the next chunk instead of becoming a replacement character.
fn decode_utf8(pending: &mut Vec<u8>, chunk: &[u8]) -> String {
    pending.extend_from_slice(chunk);
    let mut decoded = String::new();

    loop {
        match std::str::from_utf8(pending) {
            Ok(text) => {
                decoded.push_str(text);
                pending.clear();

                return decoded;
            }
            Err(error) => {
                let valid = error.valid_up_to();
                decoded.push_str(&String::from_utf8_lossy(&pending[..valid]));

                match error.error_len() {
                    Some(length) => {
                        decoded.push('\u{FFFD}');
                        pending.drain(..valid + length);
                    }
                    None => {
                        pending.drain(..valid);

                        return decoded;
                    }
                }
            }
        }
    }
}

fn is_dns_label(name: &str) -> bool {
    let bytes = name.as_bytes();

    !bytes.is_empty()
        && bytes.len() <= 63
        && bytes
            .iter()
            .all(|byte| byte.is_ascii_lowercase() || byte.is_ascii_digit() || *byte == b'-')
        && bytes[0] != b'-'
        && bytes[bytes.len() - 1] != b'-'
}

fn is_dns_subdomain(name: &str) -> bool {
    !name.is_empty() && name.len() <= 253 && name.split('.').all(is_dns_label)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn validates_kubernetes_names() {
        assert!(is_dns_label("default"));
        assert!(is_dns_label("kube-system"));
        assert!(!is_dns_label(""));
        assert!(!is_dns_label("-pod"));
        assert!(!is_dns_label("Pod"));
        assert!(!is_dns_label("a b"));

        assert!(is_dns_subdomain("web-0"));
        assert!(is_dns_subdomain("pod.example"));
        assert!(!is_dns_subdomain(""));
        assert!(!is_dns_subdomain("pod..example"));
    }

    #[test]
    fn utf8_characters_survive_chunk_boundaries() {
        let mut pending = Vec::new();
        let bytes = "aюb".as_bytes();

        assert_eq!(decode_utf8(&mut pending, &bytes[..2]), "a");
        assert_eq!(decode_utf8(&mut pending, &bytes[2..3]), "ю");
        assert_eq!(decode_utf8(&mut pending, &bytes[3..]), "b");
        assert!(pending.is_empty());
    }

    #[test]
    fn invalid_bytes_become_replacement_characters() {
        let mut pending = Vec::new();

        assert_eq!(decode_utf8(&mut pending, &[0xff, b'a']), "\u{FFFD}a");
        assert!(pending.is_empty());
    }

    #[test]
    fn local_shell_has_a_terminal_path() {
        let command = local_shell();
        let path = command
            .get_env("PATH")
            .map(|path| path.to_string_lossy().into_owned())
            .unwrap_or_default();

        assert!(path.contains("/usr/local/bin"));
    }
}
