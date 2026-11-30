import { useCallback, useEffect, useMemo, useState } from "react";

import {
  connectCluster,
  disconnectCluster,
  isTauriRuntime,
  listClusters,
  listConnections,
  listNamespaces,
  listPods,
} from "./api";
import {
  isIpcError,
  type ClusterCandidate,
  type ConnectionSnapshot,
  type NamespaceSummary,
  type PodSummary,
} from "./types";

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
                          </tr>
                        </thead>
                        <tbody>
                          {pods.map((pod) => (
                            <tr key={`${pod.namespace}/${pod.name}`}>
                              <td className="mono strong">{pod.name}</td>
                              <td>
                                {pod.readyContainers}/{pod.totalContainers}
                              </td>
                              <td>
                                <span className={phaseClass(pod.phase)}>{pod.phase}</span>
                              </td>
                              <td>{pod.restarts}</td>
                              <td className="muted">{pod.node ?? "—"}</td>
                            </tr>
                          ))}
                        </tbody>
                      </table>
                    </div>
                  )}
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
