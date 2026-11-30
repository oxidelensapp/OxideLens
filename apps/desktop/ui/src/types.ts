/// Wire model mirrored by `ClusterCandidate` in `oxidelens-core`.
export interface ClusterCandidate {
  id: string;
  contextName: string;
  clusterName: string;
  userName: string | null;
  namespace: string | null;
  server: string | null;
  kubeconfigPath: string;
}

/// Wire model mirrored by `ConnectionSnapshot` in `oxidelens-app`.
export interface ConnectionSnapshot {
  cluster: ClusterCandidate;
  serverVersion: string;
}

/// Wire model mirrored by `NamespaceSummary` in `oxidelens-core`.
export interface NamespaceSummary {
  name: string;
  phase: string | null;
}

/// Wire model mirrored by `PodSummary` in `oxidelens-core`.
export interface PodSummary {
  name: string;
  namespace: string;
  phase: string;
  readyContainers: number;
  totalContainers: number;
  restarts: number;
  node: string | null;
}

export type IpcErrorKind =
  | "invalidInput"
  | "notFound"
  | "unauthorized"
  | "unavailable"
  | "internal";

/// Error envelope produced by the desktop shell.
export interface IpcError {
  kind: IpcErrorKind;
  message: string;
}

export function isIpcError(value: unknown): value is IpcError {
  return (
    typeof value === "object" &&
    value !== null &&
    "kind" in value &&
    "message" in value &&
    typeof (value as IpcError).message === "string"
  );
}
