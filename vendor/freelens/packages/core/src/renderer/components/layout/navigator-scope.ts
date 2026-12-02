/**
 * Copyright (c) Freelens Authors. All rights reserved.
 * Licensed under MIT License. See LICENSE in root directory for more information.
 */

import type { KubernetesCluster } from "../../../common/catalog-entities";

/**
 * The scope of Lens' drill-down navigator.
 *
 * Lens does not show every cluster and every page in one tree. The navigator
 * starts at Home, can be narrowed to the Kubernetes Clusters section, to the
 * local kubeconfig contexts, or to a single cluster, and the selector above the
 * tree lists the scopes back to Home.
 */
export type NavigatorScope =
  | { kind: "home" }
  | { kind: "kubernetes" }
  | { kind: "local" }
  | { kind: "cluster"; clusterId: string };

/** Session key of the scope stack, shared with the next cluster frame. */
const scopeStorageKey = "oxide-navigator-scope";

export const scopeKey = (scope: NavigatorScope): string =>
  scope.kind === "cluster" ? `cluster:${scope.clusterId}` : scope.kind;

/** The stack Lens builds when a context is opened from the local list. */
export const clusterScopeStack = (clusterId: string): NavigatorScope[] => [
  { kind: "home" },
  { kind: "kubernetes" },
  { kind: "local" },
  { kind: "cluster", clusterId },
];

export const homeScopeStack = (): NavigatorScope[] => [{ kind: "home" }];

/** The label Lens prints in the navigator selector for a scope. */
export const scopeLabel = (scope: NavigatorScope, clusters: KubernetesCluster[]): string => {
  switch (scope.kind) {
    case "home":
      return "Home";
    case "kubernetes":
      return "Kubernetes Clusters";
    case "local":
      return "Local Kubeconfigs";
    case "cluster":
      return clusters.find((cluster) => cluster.getId() === scope.clusterId)?.getName() ?? "Cluster";
  }
};

const isScope = (value: unknown): value is NavigatorScope => {
  if (!value || typeof value !== "object") {
    return false;
  }

  const candidate = value as { kind?: unknown; clusterId?: unknown };

  switch (candidate.kind) {
    case "home":
    case "kubernetes":
    case "local":
      return true;
    case "cluster":
      return typeof candidate.clusterId === "string" && candidate.clusterId.length > 0;
    default:
      return false;
  }
};

/**
 * Reads the scope stack saved by the frame that opened this cluster.
 *
 * A cluster scope that does not belong to the frame's cluster is dropped: the
 * frame may have been opened from the catalog while the previous frame was
 * still scoped to another cluster.
 */
export const loadScopeStack = (activeClusterId: string | undefined): NavigatorScope[] => {
  try {
    const saved = globalThis.sessionStorage?.getItem(scopeStorageKey);

    if (!saved) {
      return homeScopeStack();
    }

    const parsed: unknown = JSON.parse(saved);

    if (!Array.isArray(parsed) || parsed.length === 0 || !parsed.every(isScope)) {
      return homeScopeStack();
    }

    const stack = parsed as NavigatorScope[];
    const last = stack[stack.length - 1]!;

    if (last.kind === "cluster" && last.clusterId !== activeClusterId) {
      return homeScopeStack();
    }

    return stack;
  } catch {
    return homeScopeStack();
  }
};

/** Persists the scope for the cluster frame that the next navigation opens. */
export const saveScopeStack = (stack: NavigatorScope[]): void => {
  try {
    globalThis.sessionStorage?.setItem(scopeStorageKey, JSON.stringify(stack));
  } catch {
    // Session storage is a convenience; a frame opened without it starts at Home.
  }
};
