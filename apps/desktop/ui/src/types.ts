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
