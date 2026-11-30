import { invoke } from "@tauri-apps/api/core";

import type { ClusterCandidate } from "./types";

/// True when the page runs inside the Tauri shell rather than a plain browser.
export function isTauriRuntime(): boolean {
  return "__TAURI_INTERNALS__" in window;
}

/// Loads cluster contexts discovered in the user's kubeconfig files.
export function listClusters(): Promise<ClusterCandidate[]> {
  return invoke<ClusterCandidate[]>("list_clusters");
}
