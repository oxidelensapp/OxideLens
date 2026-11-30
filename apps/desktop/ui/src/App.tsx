import { useCallback, useEffect, useMemo, useState } from "react";

import { isTauriRuntime, listClusters } from "./api";
import { isIpcError, type ClusterCandidate } from "./types";

type LoadState =
  | { status: "loading" }
  | { status: "ready"; clusters: ClusterCandidate[] }
  | { status: "error"; message: string };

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
      const clusters = await listClusters();
      setState({ status: "ready", clusters });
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

  const selected = clusters.find((cluster) => cluster.id === selectedId) ?? null;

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
              <p>{clusters.length} context{clusters.length === 1 ? "" : "s"}</p>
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

            {visibleClusters.map((cluster) => (
              <button
                key={cluster.id}
                type="button"
                role="option"
                aria-selected={cluster.id === selectedId}
                className={
                  cluster.id === selectedId ? "cluster-item selected" : "cluster-item"
                }
                onClick={() => setSelectedId(cluster.id)}
              >
                <span className="cluster-avatar">{initials(cluster.contextName)}</span>
                <span className="cluster-text">
                  <span className="cluster-name">{cluster.contextName}</span>
                  <span className="cluster-sub">
                    {cluster.namespace ?? "default"} · {cluster.clusterName}
                  </span>
                </span>
              </button>
            ))}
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
                <span className="badge">disconnected</span>
              </div>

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

              <p className="next-step">
                Connection lifecycle, namespaces, pods, logs, and manifests land in the next
                vertical slice. This panel already reads real kubeconfig data through the Rust
                core.
              </p>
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
        <span>{state.status === "ready" ? `${clusters.length} contexts` : "…"}</span>
      </footer>
    </div>
  );
}
