import { invoke } from "@tauri-apps/api/core";

import type {
  ClusterCandidate,
  ConnectionSnapshot,
  NamespaceSummary,
  PodDetail,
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

/// Returns details, containers, conditions, and recent events for a pod.
export function getPodDetail(
  id: string,
  namespace: string,
  pod: string,
): Promise<PodDetail> {
  return invoke<PodDetail>("get_pod_detail", { id, namespace, pod });
}

/// Returns the read-only YAML manifest of a pod.
export function getPodManifest(
  id: string,
  namespace: string,
  pod: string,
): Promise<string> {
  return invoke<string>("get_pod_manifest", { id, namespace, pod });
}

/// Starts streaming logs for a pod. Lines arrive as Tauri events.
export function startPodLogs(
  streamId: string,
  id: string,
  namespace: string,
  pod: string,
  container: string | null,
  follow: boolean,
): Promise<void> {
  return invoke<void>("start_pod_logs", {
    request: {
      streamId,
      clusterId: id,
      namespace,
      pod,
      container,
      follow,
    },
  });
}

/// Stops a pod log stream by id.
export function stopPodLogs(streamId: string): Promise<void> {
  return invoke<void>("stop_pod_logs", { streamId });
}
