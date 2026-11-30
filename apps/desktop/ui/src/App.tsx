import { useCallback, useEffect, useMemo, useRef, useState } from "react";
import { listen } from "@tauri-apps/api/event";

import {
  connectCluster,
  disconnectCluster,
  getPodManifest,
  isTauriRuntime,
  listClusters,
  listConnections,
  listNamespaces,
  listPods,
  startPodLogs,
  stopPodLogs,
} from "./api";
import {
  isIpcError,
  type ClusterCandidate,
  type ConnectionSnapshot,
  type LogEndedEvent,
  type LogErrorEvent,
  type LogLineEvent,
  type NamespaceSummary,
  type PodSummary,
} from "./types";

interface LogPanel {
  streamId: string;
  namespace: string;
  pod: string;
  containers: string[];
  container: string | null;
}

interface ManifestPanel {
  namespace: string;
  pod: string;
  content: string;
}

type LoadState =
  | { status: "loading" }
  | { status: "ready"; clusters: ClusterCandidate[] }
  | { status: "error"; message: string };

type AsyncState = "idle" | "loading" | "ready" | "error";

function errorMessage(error: unknown): string {
  if (isIpcError(error)) {
    return error.message;
  }

  if (error instanceof Error) {
    return error.message;
  }

  return String(error);
}

function initials(value: string): string {
  const trimmed = value.trim();

  return trimmed.length === 0 ? "?" : trimmed.slice(0, 2).toUpperCase();
}

function phaseClass(phase: string): string {
  return `phase phase-${phase.toLowerCase()}`;
}

function RefreshIcon({ spinning }: { spinning: boolean }) {
  return (
    <svg
      className={spinning ? "icon spinning" : "icon"}
      viewBox="0 0 24 24"
      fill="none"
      stroke="currentColor"
      strokeWidth="1.8"
      strokeLinecap="round"
      strokeLinejoin="round"
      aria-hidden="true"
    >
      <path d="M21 12a9 9 0 1 1-2.64-6.36" />
      <path d="M21 3v6h-6" />
    </svg>
  );
}

function ClusterIcon() {
  return (
    <svg
      viewBox="0 0 24 24"
      fill="none"
      stroke="currentColor"
      strokeWidth="1.7"
      strokeLinecap="round"
      strokeLinejoin="round"
      aria-hidden="true"
    >
      <rect x="3" y="4" width="18" height="6" rx="2" />
      <rect x="3" y="14" width="18" height="6" rx="2" />
      <path d="M7 7h.01M7 17h.01" />
    </svg>
  );
}

export default function App() {
  const [state, setState] = useState<LoadState>({ status: "loading" });
  const [selectedId, setSelectedId] = useState<string | null>(null);
  const [filter, setFilter] = useState("");
  const [refreshing, setRefreshing] = useState(false);
  const [connections, setConnections] = useState<Record<string, ConnectionSnapshot>>({});
  const [connectingId, setConnectingId] = useState<string | null>(null);
  const [connectionError, setConnectionError] = useState<string | null>(null);

  const [namespaces, setNamespaces] = useState<NamespaceSummary[]>([]);
  const [namespacesState, setNamespacesState] = useState<AsyncState>("idle");
  const [selectedNamespace, setSelectedNamespace] = useState<string | null>(null);
  const [pods, setPods] = useState<PodSummary[]>([]);
  const [podsState, setPodsState] = useState<AsyncState>("idle");
  const [podsError, setPodsError] = useState<string | null>(null);
  const [podsReloadToken, setPodsReloadToken] = useState(0);

  const [logPanel, setLogPanel] = useState<LogPanel | null>(null);
  const [logLines, setLogLines] = useState<string[]>([]);
  const [logError, setLogError] = useState<string | null>(null);
  const [logLoading, setLogLoading] = useState(false);
  const activeStreamRef = useRef<string | null>(null);
  const logViewRef = useRef<HTMLPreElement | null>(null);

  const [manifestPanel, setManifestPanel] = useState<ManifestPanel | null>(null);
  const [manifestError, setManifestError] = useState<string | null>(null);
  const [manifestLoading, setManifestLoading] = useState(false);

  const refresh = useCallback(async () => {
    setRefreshing(true);

    if (!isTauriRuntime()) {
      setState({
        status: "error",
        message:
          "The renderer is running outside the Tauri shell. Start the desktop app with `cargo run -p oxidelens-desktop`.",
      });
      setRefreshing(false);
      return;
    }

    try {
      const [clusters, liveConnections] = await Promise.all([
        listClusters(),
        listConnections(),
      ]);

      setState({ status: "ready", clusters });
      setConnections(
        Object.fromEntries(
          liveConnections.map((connection) => [connection.cluster.id, connection]),
        ),
      );
      setSelectedId((current) =>
        current && clusters.some((cluster) => cluster.id === current)
          ? current
          : (clusters[0]?.id ?? null),
      );
    } catch (error) {
      setState({ status: "error", message: errorMessage(error) });
    } finally {
      setRefreshing(false);
    }
  }, []);

  useEffect(() => {
    void refresh();
  }, [refresh]);

  useEffect(() => {
    if (!isTauriRuntime()) {
      return;
    }

    const unlisteners: Array<() => void> = [];
    let disposed = false;

    const register = async () => {
      const unlistenLine = await listen<LogLineEvent>("pod-log-line", (event) => {
        if (event.payload.streamId !== activeStreamRef.current) {
          return;
        }

        setLogLines((current) => {
          const next = [...current, event.payload.line];

          return next.length > 2000 ? next.slice(next.length - 2000) : next;
        });
      });
      const unlistenError = await listen<LogErrorEvent>("pod-log-error", (event) => {
        if (event.payload.streamId !== activeStreamRef.current) {
          return;
        }

        setLogError(event.payload.message);
        setLogLoading(false);
      });
      const unlistenEnded = await listen<LogEndedEvent>("pod-log-ended", (event) => {
        if (event.payload.streamId !== activeStreamRef.current) {
          return;
        }

        activeStreamRef.current = null;
        setLogLoading(false);
      });

      if (disposed) {
        unlistenLine();
        unlistenError();
        unlistenEnded();
      } else {
        unlisteners.push(unlistenLine, unlistenError, unlistenEnded);
      }
    };

    void register();

    return () => {
      disposed = true;

      for (const unlisten of unlisteners) {
        unlisten();
      }
    };
  }, []);

  useEffect(() => {
    const view = logViewRef.current;

    if (view) {
      view.scrollTop = view.scrollHeight;
    }
  }, [logLines]);

  useEffect(
    () => () => {
      const streamId = activeStreamRef.current;

      if (streamId) {
        void stopPodLogs(streamId).catch(() => undefined);
      }
    },
    [],
  );

  const clusters = state.status === "ready" ? state.clusters : [];
  const selected = clusters.find((cluster) => cluster.id === selectedId) ?? null;
  const selectedConnection = selectedId ? connections[selectedId] : undefined;

  const visibleClusters = useMemo(() => {
    const query = filter.trim().toLowerCase();

    if (query.length === 0) {
      return clusters;
    }

    return clusters.filter((cluster) =>
      [cluster.contextName, cluster.clusterName, cluster.server ?? ""]
        .join(" ")
        .toLowerCase()
        .includes(query),
    );
  }, [clusters, filter]);

  useEffect(() => {
    if (!selectedId || !selectedConnection) {
      setNamespaces([]);
      setNamespacesState("idle");
      setSelectedNamespace(null);
      setPods([]);
      setPodsState("idle");
      return;
    }

    let cancelled = false;
    setNamespacesState("loading");
    setConnectionError(null);

    listNamespaces(selectedId)
      .then((items) => {
        if (cancelled) {
          return;
        }

        setNamespaces(items);
        setNamespacesState("ready");
        setSelectedNamespace((current) =>
          current && items.some((namespace) => namespace.name === current)
            ? current
            : (items[0]?.name ?? null),
        );
      })
      .catch((error: unknown) => {
        if (cancelled) {
          return;
        }

        setNamespacesState("error");
        setNamespaces([]);
        setConnectionError(errorMessage(error));
      });

    return () => {
      cancelled = true;
    };
  }, [selectedId, selectedConnection, podsReloadToken]);

  useEffect(() => {
    if (!selectedId || !selectedNamespace || !selectedConnection) {
      setPods([]);
      setPodsState("idle");
      return;
    }

    let cancelled = false;
    setPodsState("loading");
    setPodsError(null);

    listPods(selectedId, selectedNamespace)
      .then((items) => {
        if (cancelled) {
          return;
        }

        setPods(items);
        setPodsState("ready");
      })
      .catch((error: unknown) => {
        if (cancelled) {
          return;
        }

        setPods([]);
        setPodsState("error");
        setPodsError(errorMessage(error));
      });

    return () => {
      cancelled = true;
    };
  }, [selectedId, selectedNamespace, selectedConnection, podsReloadToken]);

  function stopCurrentLogs() {
    const streamId = activeStreamRef.current;

    activeStreamRef.current = null;

    if (streamId) {
      void stopPodLogs(streamId).catch(() => undefined);
    }
  }

  async function openLogsFor(
    namespace: string,
    pod: string,
    containers: string[],
    container: string | null,
  ) {
    if (!selectedId) {
      return;
    }

    stopCurrentLogs();

    const streamId = `logs-${crypto.randomUUID()}`;

    activeStreamRef.current = streamId;
    setLogPanel({ streamId, namespace, pod, containers, container });
    setLogLines([]);
    setLogError(null);
    setLogLoading(true);

    try {
      await startPodLogs(streamId, selectedId, namespace, pod, container, true);
    } catch (error) {
      setLogError(errorMessage(error));
      setLogLoading(false);

      if (activeStreamRef.current === streamId) {
        activeStreamRef.current = null;
      }
    }
  }

  async function openLogs(pod: PodSummary) {
    const container = pod.containers.length > 0 ? pod.containers[0]! : null;

    await openLogsFor(pod.namespace, pod.name, pod.containers, container);
  }

  async function stopLogs() {
    const streamId = activeStreamRef.current;

    activeStreamRef.current = null;

    if (streamId) {
      try {
        await stopPodLogs(streamId);
      } catch (error) {
        setLogError(errorMessage(error));
      }
    }

    setLogLoading(false);
  }

  function closeLogs() {
    stopCurrentLogs();
    setLogPanel(null);
    setLogLines([]);
    setLogError(null);
    setLogLoading(false);
  }

  async function openManifest(pod: PodSummary) {
    if (!selectedId) {
      return;
    }

    setManifestPanel({ namespace: pod.namespace, pod: pod.name, content: "" });
    setManifestError(null);
    setManifestLoading(true);

    try {
      const content = await getPodManifest(
        selectedId,
        pod.namespace,
        pod.name,
      );

      setManifestPanel({
        namespace: pod.namespace,
        pod: pod.name,
        content,
      });
    } catch (error) {
      setManifestError(errorMessage(error));
    } finally {
      setManifestLoading(false);
    }
  }

  function closeManifest() {
    setManifestPanel(null);
    setManifestError(null);
    setManifestLoading(false);
  }

  async function handleConnect(cluster: ClusterCandidate) {
    setConnectingId(cluster.id);
    setConnectionError(null);

    try {
      const snapshot = await connectCluster(cluster.id);
      setConnections((current) => ({ ...current, [cluster.id]: snapshot }));
    } catch (error) {
      setConnectionError(errorMessage(error));
    } finally {
      setConnectingId(null);
    }
  }

  async function handleDisconnect(cluster: ClusterCandidate) {
    closeLogs();
    closeManifest();

    try {
      await disconnectCluster(cluster.id);
      setConnections((current) => {
        const next = { ...current };

        delete next[cluster.id];

        return next;
      });
    } catch (error) {
      setConnectionError(errorMessage(error));
    }
  }

  function handleSelect(cluster: ClusterCandidate) {
    if (cluster.id !== selectedId) {
      closeLogs();
      closeManifest();
      setSelectedNamespace(null);
      setPods([]);
      setConnectionError(null);
    }

    setSelectedId(cluster.id);
  }

  const connectedCount = Object.keys(connections).length;

  return (
    <div className="app">
      <header className="titlebar" data-tauri-drag-region>
        <div className="brand" data-tauri-drag-region>
          <span className="brand-mark" aria-hidden="true">
            O
          </span>
          <span className="brand-name" data-tauri-drag-region>
            OxideLens
          </span>
          <span className="brand-tag">alpha</span>
        </div>
        <div className="titlebar-meta">
          <span className="runtime-pill">
            <span className="dot" />
            Rust core
          </span>
        </div>
      </header>

      <div className="workspace">
        <aside className="sidebar">
          <div className="sidebar-header">
            <div>
              <h2>Clusters</h2>
              <p>
                {clusters.length} context{clusters.length === 1 ? "" : "s"} ·{" "}
                {connectedCount} connected
              </p>
            </div>
            <button
              type="button"
              className="icon-button"
              onClick={() => void refresh()}
              aria-label="Refresh clusters"
              title="Refresh clusters"
            >
              <RefreshIcon spinning={refreshing} />
            </button>
          </div>

          <div className="search-wrap">
            <input
              className="search"
              type="search"
              value={filter}
              onChange={(event) => setFilter(event.target.value)}
              placeholder="Filter contexts"
              spellCheck={false}
            />
          </div>

          <div className="cluster-list" role="listbox" aria-label="Kubeconfig contexts">
            {state.status === "loading" && <p className="sidebar-note">Reading kubeconfig…</p>}

            {state.status === "error" && (
              <div className="sidebar-error">
                <p>{state.message}</p>
                <button type="button" className="text-button" onClick={() => void refresh()}>
                  Try again
                </button>
              </div>
            )}

            {state.status === "ready" && visibleClusters.length === 0 && (
              <p className="sidebar-note">
                {clusters.length === 0
                  ? "No contexts found. Add a kubeconfig at ~/.kube/config."
                  : "No contexts match the filter."}
              </p>
            )}

            {visibleClusters.map((cluster) => {
              const connected = connections[cluster.id] !== undefined;

              return (
                <button
                  key={cluster.id}
                  type="button"
                  role="option"
                  aria-selected={cluster.id === selectedId}
                  className={
                    cluster.id === selectedId ? "cluster-item selected" : "cluster-item"
                  }
                  onClick={() => handleSelect(cluster)}
                >
                  <span className="cluster-avatar">{initials(cluster.contextName)}</span>
                  <span className="cluster-text">
                    <span className="cluster-name">
                      {cluster.contextName}
                      {connected && <span className="connected-dot" title="Connected" />}
                    </span>
                    <span className="cluster-sub">
                      {cluster.namespace ?? "default"} · {cluster.clusterName}
                    </span>
                  </span>
                </button>
              );
            })}
          </div>
        </aside>

        <main className="content">
          {selected ? (
            <section className="details">
              <div className="details-heading">
                <span className="cluster-avatar large">{initials(selected.contextName)}</span>
                <div>
                  <h1>{selected.contextName}</h1>
                  <p>{selected.server ?? "server address is not declared in the kubeconfig"}</p>
                </div>
                {selectedConnection ? (
                  <span className="badge connected">
                    connected · {selectedConnection.serverVersion}
                  </span>
                ) : (
                  <span className="badge">disconnected</span>
                )}
              </div>

              <div className="actions">
                {selectedConnection ? (
                  <button
                    type="button"
                    className="button secondary"
                    onClick={() => void handleDisconnect(selected)}
                  >
                    Disconnect
                  </button>
                ) : (
                  <button
                    type="button"
                    className="button primary"
                    disabled={connectingId === selected.id}
                    onClick={() => void handleConnect(selected)}
                  >
                    {connectingId === selected.id ? "Connecting…" : "Connect"}
                  </button>
                )}
                {selectedConnection && (
                  <button
                    type="button"
                    className="icon-button"
                    title="Reload namespaces and pods"
                    aria-label="Reload namespaces and pods"
                    onClick={() => setPodsReloadToken((token) => token + 1)}
                  >
                    <RefreshIcon spinning={namespacesState === "loading" || podsState === "loading"} />
                  </button>
                )}
              </div>

              {connectionError && <div className="error-banner">{connectionError}</div>}

              <dl className="facts">
                <div>
                  <dt>Cluster</dt>
                  <dd>{selected.clusterName}</dd>
                </div>
                <div>
                  <dt>User</dt>
                  <dd>{selected.userName ?? "—"}</dd>
                </div>
                <div>
                  <dt>Default namespace</dt>
                  <dd>{selected.namespace ?? "default"}</dd>
                </div>
                <div>
                  <dt>Kubeconfig</dt>
                  <dd className="mono" title={selected.kubeconfigPath}>
                    {selected.kubeconfigPath}
                  </dd>
                </div>
              </dl>

              {!selectedConnection ? (
                <p className="next-step">
                  Credentials stay in the Rust core. Connect to list namespaces and read pods;
                  log streaming and manifest editing are the next slices.
                </p>
              ) : (
                <section className="resources">
                  <div className="resources-toolbar">
                    <h2>Pods</h2>
                    {namespacesState === "ready" && namespaces.length > 0 && (
                      <label className="namespace-picker">
                        <span>Namespace</span>
                        <select
                          value={selectedNamespace ?? ""}
                          onChange={(event) => setSelectedNamespace(event.target.value)}
                        >
                          {namespaces.map((namespace) => (
                            <option key={namespace.name} value={namespace.name}>
                              {namespace.name}
                            </option>
                          ))}
                        </select>
                      </label>
                    )}
                  </div>

                  {namespacesState === "loading" && (
                    <p className="sidebar-note">Loading namespaces…</p>
                  )}

                  {namespacesState === "ready" && namespaces.length === 0 && (
                    <p className="sidebar-note">No namespaces are visible to this user.</p>
                  )}

                  {podsState === "loading" && <p className="sidebar-note">Loading pods…</p>}

                  {podsState === "error" && <div className="error-banner">{podsError}</div>}

                  {podsState === "ready" && pods.length === 0 && (
                    <p className="sidebar-note">
                      No pods in {selectedNamespace ?? "this namespace"}.
                    </p>
                  )}

                  {podsState === "ready" && pods.length > 0 && (
                    <div className="table-wrap">
                      <table className="resource-table">
                        <thead>
                          <tr>
                            <th>Name</th>
                            <th>Ready</th>
                            <th>Status</th>
                            <th>Restarts</th>
                            <th>Node</th>
                            <th>Actions</th>
                          </tr>
                        </thead>
                        <tbody>
                          {pods.map((pod) => (
                            <tr key={`${pod.namespace}/${pod.name}`}>
                              <td>
                                <button
                                  type="button"
                                  className="pod-link mono"
                                  title={`Show logs for ${pod.name}`}
                                  onClick={() => void openLogs(pod)}
                                >
                                  {pod.name}
                                </button>
                              </td>
                              <td>
                                {pod.readyContainers}/{pod.totalContainers}
                              </td>
                              <td>
                                <span className={phaseClass(pod.phase)}>{pod.phase}</span>
                              </td>
                              <td>{pod.restarts}</td>
                              <td className="muted">{pod.node ?? "—"}</td>
                              <td className="row-actions">
                                <button
                                  type="button"
                                  className="row-action"
                                  title={`Show YAML for ${pod.name}`}
                                  onClick={() => void openManifest(pod)}
                                >
                                  YAML
                                </button>
                              </td>
                            </tr>
                          ))}
                        </tbody>
                      </table>
                    </div>
                  )}
                </section>
              )}

              {manifestPanel && (
                <section className="logs-panel">
                  <header className="logs-header">
                    <div>
                      <h2>Manifest</h2>
                      <p>
                        {manifestPanel.namespace}/{manifestPanel.pod}
                      </p>
                    </div>
                    <div className="logs-actions">
                      {manifestLoading && <span className="logs-status">loading…</span>}
                      <button
                        type="button"
                        className="icon-button"
                        aria-label="Close manifest"
                        title="Close manifest"
                        onClick={closeManifest}
                      >
                        <svg
                          viewBox="0 0 24 24"
                          fill="none"
                          stroke="currentColor"
                          strokeWidth="1.8"
                          strokeLinecap="round"
                          className="icon"
                          aria-hidden="true"
                        >
                          <path d="M6 6l12 12M18 6L6 18" />
                        </svg>
                      </button>
                    </div>
                  </header>

                  {manifestError && <div className="error-banner">{manifestError}</div>}

                  <pre className="yaml-view">
                    {manifestPanel.content ||
                      (manifestLoading ? "Loading manifest…" : "Manifest is empty.")}
                  </pre>
                </section>
              )}

              {logPanel && (
                <section className="logs-panel">
                  <header className="logs-header">
                    <div>
                      <h2>Logs</h2>
                      <p>
                        {logPanel.namespace}/{logPanel.pod}
                      </p>
                    </div>
                    <div className="logs-actions">
                      {logPanel.containers.length > 1 && (
                        <select
                          className="container-select"
                          aria-label="Container"
                          value={logPanel.container ?? ""}
                          onChange={(event) => {
                            const container = event.target.value || null;
                            void openLogsFor(
                              logPanel.namespace,
                              logPanel.pod,
                              logPanel.containers,
                              container,
                            );
                          }}
                        >
                          {logPanel.containers.map((container) => (
                            <option key={container} value={container}>
                              {container}
                            </option>
                          ))}
                        </select>
                      )}
                      {logLoading && <span className="logs-status">streaming…</span>}
                      <button
                        type="button"
                        className="button secondary"
                        onClick={() => void stopLogs()}
                        disabled={!logLoading && activeStreamRef.current === null}
                      >
                        Stop
                      </button>
                      <button
                        type="button"
                        className="icon-button"
                        aria-label="Close logs"
                        title="Close logs"
                        onClick={closeLogs}
                      >
                        <svg
                          viewBox="0 0 24 24"
                          fill="none"
                          stroke="currentColor"
                          strokeWidth="1.8"
                          strokeLinecap="round"
                          className="icon"
                          aria-hidden="true"
                        >
                          <path d="M6 6l12 12M18 6L6 18" />
                        </svg>
                      </button>
                    </div>
                  </header>

                  {logError && <div className="error-banner">{logError}</div>}

                  <pre className="log-view" ref={logViewRef}>
                    {logLines.length > 0
                      ? logLines.join("\n")
                      : logLoading
                        ? "Waiting for log lines…"
                        : "No log lines."}
                  </pre>
                </section>
              )}
            </section>
          ) : (
            <section className="empty">
              <div className="empty-mark">
                <ClusterIcon />
              </div>
              <h1>Welcome to OxideLens</h1>
              <p>
                Select a kubeconfig context to inspect it. The Rust core reads your kubeconfig
                without sending credentials to the webview.
              </p>
            </section>
          )}
        </main>
      </div>

      <footer className="statusbar">
        <span>kube-rs · Tauri</span>
        <span>
          {state.status === "ready" ? `${clusters.length} contexts` : "…"} ·{" "}
          {connectedCount === 1 ? "1 connection" : `${connectedCount} connections`}
        </span>
      </footer>
    </div>
  );
}
