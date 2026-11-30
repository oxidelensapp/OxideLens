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
  containers: string[];
  restarts: number;
  node: string | null;
}

/// Controller that owns a pod.
export interface PodOwner {
  kind: string;
  name: string;
}

/// Container state inside a pod.
export interface PodContainerDetail {
  name: string;
  image: string;
  ready: boolean;
  restartCount: number;
  state: string;
  startedAt: string | null;
}

/// Condition reported in the pod status.
export interface PodCondition {
  kind: string;
  status: string;
  reason: string | null;
  message: string | null;
  lastTransitionTime: string | null;
}

/// Event that references a pod.
export interface PodEvent {
  eventType: string;
  reason: string;
  message: string;
  count: number;
  lastTimestamp: string | null;
}

/// Detailed, read-only view of a pod.
export interface PodDetail {
  name: string;
  namespace: string;
  phase: string;
  node: string | null;
  podIp: string | null;
  hostIp: string | null;
  qosClass: string | null;
  startTime: string | null;
  owner: PodOwner | null;
  labels: Record<string, string>;
  containers: PodContainerDetail[];
  conditions: PodCondition[];
  events: PodEvent[];
}

/// Event payload emitted for each pod log line.
export interface LogLineEvent {
  streamId: string;
  line: string;
}

/// Event payload emitted when a pod log stream fails.
export interface LogErrorEvent {
  streamId: string;
  message: string;
}

/// Event payload emitted when a pod log stream ends.
export interface LogEndedEvent {
  streamId: string;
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
