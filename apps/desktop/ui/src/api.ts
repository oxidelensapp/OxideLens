import { invoke } from "@tauri-apps/api/core";

import type {
  ClusterCandidate,
  ConnectionSnapshot,
  NamespaceSummary,
  PodSummary,
} from "./types";

/// True when the page runs inside the Tauri shell rather than a plain browser.
export function isTauriRuntime(): boolean {
  return "__TAURI_INTERNALS__" in window;
}

/// Loads cluster contexts discovered in the user's kubeconfig files.
export function listClusters(): Promise<ClusterCandidate[]> {
  return invoke<ClusterCandidate[]>("list_clusters");
}

/// Connects to a cluster context.
export function connectCluster(id: string): Promise<ConnectionSnapshot> {
  return invoke<ConnectionSnapshot>("connect_cluster", { id });
}

/// Closes a cluster connection.
export function disconnectCluster(id: string): Promise<void> {
  return invoke<void>("disconnect_cluster", { id });
}

/// Lists live connections.
export function listConnections(): Promise<ConnectionSnapshot[]> {
  return invoke<ConnectionSnapshot[]>("list_connections");
}

/// Lists namespaces in a connected cluster.
export function listNamespaces(id: string): Promise<NamespaceSummary[]> {
  return invoke<NamespaceSummary[]>("list_namespaces", { id });
}

/// Lists pods in a namespace of a connected cluster.
export function listPods(id: string, namespace: string): Promise<PodSummary[]> {
  return invoke<PodSummary[]>("list_pods", { id, namespace });
}
