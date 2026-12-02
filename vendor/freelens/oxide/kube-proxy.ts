// Kubernetes API transport for the webview.
//
// The renderer's `KubeJsonApi` requests `https://<origin>/api-kube/…` and
// expects a local proxy in the main process to route it to the cluster. Electron
// achieved that with `freelens-proxy` and Chromium host-resolver rules; a
// webview has neither. Instead, `installKubeProxy` replaces `globalThis.fetch`
// and turns those requests into Tauri commands, so the Rust core keeps the
// credentials and the only traffic that leaves the renderer is IPC.
//
// Everything that is not under `/api-kube/` goes to the original `fetch`,
// including asset loads and the temporary filesystem endpoints.

import { getClusterIdFromHost } from "./cluster-frame-url";
import { invokeCommand, tauriGlobal } from "./tauri-api";

/** Prefix the renderer's Kubernetes client puts in front of API paths. */
const API_PREFIX = "/api-kube/";

interface ProxyResponse {
  status: number;
  contentType?: string | null;
  body: string;
}

interface WatchMessage {
  type: "chunk" | "end";
  data?: string;
  error?: string | null;
}

interface ChannelLike<T> {
  onmessage: ((message: T) => void) | null;
}

type ChannelConstructor = new <T>() => ChannelLike<T>;

const nativeFetch = globalThis.fetch.bind(globalThis);

/** Installs the proxy in place of the browser's `fetch`. */
export function installKubeProxy(): void {
  globalThis.fetch = kubeFetch as typeof globalThis.fetch;
}

async function kubeFetch(
  input: RequestInfo | URL,
  init?: RequestInit,
): Promise<Response> {
  const method = (
    init?.method ??
    (typeof input === "object" && "method" in input ? input.method : "GET")
  ).toUpperCase();
  const forward = describePortForward(input, method);

  if (forward) {
    return portForwardResponse(forward);
  }

  const helm = describeHelmRoute(input, method);

  if (helm) {
    return helmResponse(helm);
  }

  if (isMetricsRoute(input, method)) {
    return metricsResponse();
  }

  const request = describeRequest(input, init);

  if (request === undefined) {
    return nativeFetch(input as RequestInfo, init);
  }

  const clusterId = getClusterIdFromHost(location.host);

  if (!clusterId) {
    return statusResponse(
      400,
      "OxideLens received a Kubernetes request from a frame that is not bound to a cluster.",
    );
  }

  if (request.watch) {
    return watchResponse(clusterId, request.path, init?.signal);
  }

  const response = await invokeCommand<ProxyResponse>("freelens_kube_request", {
    clusterId,
    method: request.method,
    path: request.path,
    body: request.body ?? null,
    contentType: request.contentType ?? null,
  });

  return new Response(response.body, {
    status: response.status,
    headers: { "content-type": response.contentType ?? "application/json" },
  });
}

interface DescribedRequest {
  method: string;
  /** Path and query relative to the API server root. */
  path: string;
  body?: string;
  contentType?: string;
  watch: boolean;
}

/**
 * Returns the proxy description for a Kubernetes request, or `undefined` when
 * the URL belongs to something else.
 */
function describeRequest(
  input: RequestInfo | URL,
  init?: RequestInit,
): DescribedRequest | undefined {
  const url =
    typeof input === "string"
      ? input
      : input instanceof URL
        ? input.href
        : input.url;

  let parsed: URL;

  try {
    parsed = new URL(url, location.href);
  } catch {
    return undefined;
  }

  if (!parsed.pathname.startsWith(API_PREFIX)) {
    return undefined;
  }

  const method = (
    init?.method ??
    (typeof input === "object" && "method" in input ? input.method : "GET")
  ).toUpperCase();

  return {
    method,
    path: `${parsed.pathname.slice("/api-kube".length)}${parsed.search}`,
    body: readBody(init?.body),
    contentType: readContentType(init?.headers),
    watch: isWatch(parsed.searchParams),
  };
}

interface PortForwardRequest {
  clusterId: string | undefined;
  method: string;
  namespace: string;
  kind: string;
  name: string;
  port: number;
  forwardPort: number;
  address: string | undefined;
}

/**
 * Recognizes the main-process port-forward routes the renderer calls through
 * its `apiBase` client: `/api/pods/port-forward/<namespace>/<kind>/<name>`.
 */
function describePortForward(
  input: RequestInfo | URL,
  method: string,
): PortForwardRequest | undefined {
  const url =
    typeof input === "string"
      ? input
      : input instanceof URL
        ? input.href
        : input.url;
  let parsed: URL;

  try {
    parsed = new URL(url, location.href);
  } catch {
    return undefined;
  }

  const match = /^\/api\/pods\/port-forward\/([^/]+)\/([^/]+)\/([^/]+)$/.exec(parsed.pathname);

  if (!match) {
    return undefined;
  }

  const [, namespace = "", kind = "", name = ""] = match.map((part) => decodeURIComponent(part));
  const port = Number(parsed.searchParams.get("port") ?? 0);
  const forwardPort = Number(parsed.searchParams.get("forwardPort") ?? 0);

  return {
    clusterId: getClusterIdFromHost(location.host),
    method,
    namespace,
    kind,
    name,
    port: Number.isFinite(port) ? port : 0,
    forwardPort: Number.isFinite(forwardPort) ? forwardPort : 0,
    address: parsed.searchParams.get("address") ?? undefined,
  };
}

async function portForwardResponse(request: PortForwardRequest): Promise<Response> {
  const { clusterId, method, namespace, kind, name, port, forwardPort, address } = request;

  if (!clusterId) {
    return mainApiResponse(400, {
      message: "Port forwarding needs a cluster frame.",
    });
  }

  try {
    if (method === "POST") {
      const localPort = await invokeCommand<number>("freelens_port_forward_start", {
        request: {
          clusterId,
          namespace,
          kind,
          name,
          port,
          forwardPort,
          address: address ?? null,
        },
      });

      return mainApiResponse(200, { port: localPort });
    }

    if (method === "GET") {
      const localPort = await invokeCommand<number | null>("freelens_port_forward_get", {
        request: { clusterId, namespace, kind, name, port },
      });

      return mainApiResponse(200, { port: localPort });
    }

    if (method === "DELETE") {
      await invokeCommand("freelens_port_forward_stop", {
        request: { clusterId, namespace, kind, name, port },
      });

      return mainApiResponse(200, { status: true });
    }

    return mainApiResponse(400, {
      message: `Port forwarding does not support ${method}.`,
    });
  } catch (error) {
    return mainApiResponse(400, { message: messageOf(error) });
  }
}

interface HelmRoute {
  clusterId: string | undefined;
  kind: "history" | "values";
  namespace: string;
  name: string;
  all: boolean;
}

/**
 * Recognizes the main-process Helm routes the renderer requests through its
 * `apiBase` client: `/api/v2/releases/<namespace>/<name>/history` and
 * `/values`. The rest of the Helm API, such as install and rollback, is not
 * implemented yet and falls through to the webview, which answers 404.
 */
function describeHelmRoute(input: RequestInfo | URL, method: string): HelmRoute | undefined {
  if (method !== "GET") {
    return undefined;
  }

  const url =
    typeof input === "string"
      ? input
      : input instanceof URL
        ? input.href
        : input.url;
  let parsed: URL;

  try {
    parsed = new URL(url, location.href);
  } catch {
    return undefined;
  }

  const match = /^\/api\/v2\/releases\/([^/]+)\/([^/]+)\/(history|values)$/.exec(parsed.pathname);

  if (!match) {
    return undefined;
  }

  const [, namespace = "", name = "", kind = ""] = match.map((part) => decodeURIComponent(part));
  const all = parsed.searchParams.get("all");

  return {
    clusterId: getClusterIdFromHost(location.host),
    kind: kind === "values" ? "values" : "history",
    namespace,
    name,
    all: all === "true" || all === "1",
  };
}

/**
 * Recognizes the metrics route the renderer polls through its `apiBase`
 * client: `POST /api/metrics`. Freelens answers it from the main process,
 * which reads the cluster's Prometheus configuration; without one it replies
 * with an empty result set so the views render their "metrics are not
 * available" state.
 */
function isMetricsRoute(input: RequestInfo | URL, method: string): boolean {
  if (method !== "POST") {
    return false;
  }

  const url =
    typeof input === "string"
      ? input
      : input instanceof URL
        ? input.href
        : input.url;

  try {
    return new URL(url, location.href).pathname === "/api/metrics";
  } catch {
    return false;
  }
}

/**
 * Answers a metrics request with no data.
 *
 * OxideLens has no Prometheus integration yet, and the renderer does not treat
 * a failed metrics request as "no metrics": its async computed stays pending
 * forever, which leaves the cluster overview and the pod drawer spinning. The
 * webview answers an unknown `/api` path with a plain 501 page, so the request
 * has to be handled here. An empty response, shaped like the one Freelens
 * returns for a cluster without Prometheus, turns the spinners into the
 * renderer's own "metrics are not available" placeholders.
 */
function metricsResponse(): Response {
  return mainApiResponse(200, { response: {} });
}

async function helmResponse(route: HelmRoute): Promise<Response> {
  const { clusterId, kind, namespace, name, all } = route;

  if (!clusterId) {
    return mainApiResponse(400, {
      message: "Helm releases need a cluster frame.",
    });
  }

  try {
    if (kind === "values") {
      const values = await invokeCommand<string>("freelens_helm_release_values", {
        clusterId,
        namespace,
        name,
        all,
      });

      return new Response(values, {
        status: 200,
        headers: { "content-type": "text/plain" },
      });
    }

    const history = await invokeCommand<unknown>("freelens_helm_release_history", {
      clusterId,
      namespace,
      name,
    });

    return mainApiResponse(200, history);
  } catch (error) {
    return mainApiResponse(statusOf(error), { message: messageOf(error) });
  }
}

/** Maps the command's error category onto the status the renderer expects. */
function statusOf(error: unknown): number {
  if (error && typeof error === "object" && "kind" in error) {
    switch ((error as { kind: unknown }).kind) {
      case "notFound":
        return 404;
      case "unauthorized":
        return 403;
      case "invalidInput":
        return 400;
    }
  }

  return 500;
}

function messageOf(error: unknown): string {
  if (typeof error === "string") {
    return error;
  }

  if (error && typeof error === "object" && "message" in error) {
    const message = (error as { message: unknown }).message;

    if (typeof message === "string") {
      return message;
    }
  }

  return "Port forwarding failed.";
}

function mainApiResponse(status: number, body: unknown): Response {
  return new Response(JSON.stringify(body), {
    status,
    headers: { "content-type": "application/json" },
  });
}

function readBody(body: RequestInit["body"]): string | undefined {
  if (body === undefined || body === null) {
    return undefined;
  }

  if (typeof body === "string") {
    return body;
  }

  if (body instanceof Uint8Array) {
    return new TextDecoder().decode(body);
  }

  if (body instanceof ArrayBuffer) {
    return new TextDecoder().decode(new Uint8Array(body));
  }

  // Freelens serialises every request body to JSON before calling `fetch`.
  return String(body);
}

function readContentType(headers: HeadersInit | undefined): string | undefined {
  if (!headers) {
    return undefined;
  }

  if (headers instanceof Headers) {
    return headers.get("content-type") ?? undefined;
  }

  const entries = Array.isArray(headers)
    ? headers
    : Object.entries(headers as Record<string, string>);

  for (const [name, value] of entries) {
    if (String(name).toLowerCase() === "content-type") {
      return String(value);
    }
  }

  return undefined;
}

function isWatch(params: URLSearchParams): boolean {
  const watch = params.get("watch");

  return watch !== null && watch !== "" && watch !== "0" && watch !== "false";
}

/**
 * Serves a watch from a Rust stream.
 *
 * The status is known as soon as the API server answers; the body arrives as
 * base64 chunks over a channel. Chunks that arrive before the `ReadableStream`
 * exists are buffered, because the command can emit before `invoke` resolves.
 */
async function watchResponse(
  clusterId: string,
  path: string,
  signal: AbortSignal | null | undefined,
): Promise<Response> {
  const Channel = channelConstructor();

  if (!Channel) {
    return statusResponse(
      500,
      "OxideLens cannot stream Kubernetes watches: the Tauri channel API is unavailable.",
    );
  }

  const watchId = `watch-${crypto.randomUUID()}`;
  const channel = new Channel<WatchMessage>();
  const pending: Uint8Array[] = [];
  let controller: ReadableStreamDefaultController<Uint8Array> | undefined;
  let settled = false;
  let failure: string | null = null;

  const finish = (error: string | null) => {
    if (settled) {
      return;
    }

    settled = true;
    failure = error;
    signal?.removeEventListener("abort", onAbort);

    if (!controller) {
      return;
    }

    if (error) {
      controller.error(new Error(error));
    } else {
      controller.close();
    }
  };

  channel.onmessage = (message) => {
    if (message.type === "chunk" && typeof message.data === "string") {
      const chunk = decodeBase64(message.data);

      if (controller && !settled) {
        controller.enqueue(chunk);
      } else {
        pending.push(chunk);
      }

      return;
    }

    if (message.type === "end") {
      finish(message.error ?? null);
    }
  };

  const stop = () => {
    void invokeCommand("freelens_kube_watch_cancel", { watchId }).catch(() => undefined);
  };

  let aborted = false;
  const onAbort = () => {
    aborted = true;
    stop();
    finish("The Kubernetes watch was aborted.");
  };

  signal?.addEventListener("abort", onAbort, { once: true });

  const status = await invokeCommand<number>("freelens_kube_watch", {
    clusterId,
    path,
    watchId,
    events: channel,
  });

  // An abort during the opening request may have raced the registration in
  // Rust; the watch exists now, so stop it again rather than leave it running.
  if (aborted) {
    stop();
  }

  const body = new ReadableStream<Uint8Array>({
    start(streamController) {
      controller = streamController;

      for (const chunk of pending) {
        streamController.enqueue(chunk);
      }

      pending.length = 0;

      if (settled) {
        if (failure) {
          streamController.error(new Error(failure));
        } else {
          streamController.close();
        }
      }
    },
    cancel() {
      stop();
    },
  });

  return new Response(body, {
    status,
    headers: { "content-type": "application/json" },
  });
}

function channelConstructor(): ChannelConstructor | undefined {
  return tauriGlobal()?.core?.Channel;
}

function decodeBase64(value: string): Uint8Array {
  const binary = atob(value);
  const bytes = new Uint8Array(binary.length);

  for (let index = 0; index < binary.length; index += 1) {
    bytes[index] = binary.charCodeAt(index);
  }

  return bytes;
}

function statusResponse(status: number, message: string): Response {
  return new Response(
    JSON.stringify({
      kind: "Status",
      apiVersion: "v1",
      status: "Failure",
      message,
      reason: "InternalError",
      code: status,
    }),
    { status, headers: { "content-type": "application/json" } },
  );
}
