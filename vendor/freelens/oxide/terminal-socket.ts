// Terminal transport for the webview.
//
// Freelens opens a WebSocket to `/api` for every terminal tab and speaks its
// `TerminalMessage` JSON protocol over it. A webview has no local proxy that
// upgrades that socket, so this shim recognizes the terminal URL, starts a PTY
// in Rust instead, and presents the same `WebSocket` surface to the renderer.
// Every other URL still goes to the browser's WebSocket.

import { getClusterIdFromHost } from "./cluster-frame-url";
import { invokeCommand, tauriGlobal } from "./tauri-api";

/** The protocol messages the Rust session knows. */
type TerminalMessage =
  | { type: "stdout"; data: string }
  | { type: "status"; data: { message: string; level: string } }
  | { type: "connected" };

/** The frames the renderer writes into the socket. */
type TerminalInput =
  | TerminalMessage
  | { type: "stdin"; data: string }
  | { type: "resize"; data: { width: number; height: number } }
  | { type: "ping" };

type TerminalEvent =
  | { type: "message"; message: TerminalMessage }
  | { type: "closed"; code: number }
  | { type: "error"; message: string };

interface ChannelLike<T> {
  onmessage: ((message: T) => void) | null;
}

type ChannelConstructor = new <T>() => ChannelLike<T>;

interface ShellRequest {
  id: string;
  clusterId?: string;
  /** `standalone`, `local`, `pod-exec`, `pod-attach`, `node`, or an unsupported type. */
  kind: string;
  namespace?: string;
  pod?: string;
  container?: string;
  /** Whether the pod runs Windows containers, whose shell is PowerShell. */
  windows?: boolean;
  columns: number;
  rows: number;
}

type SocketListener = (event: { data?: string; code?: number; wasClean?: boolean }) => void;

const CONNECTING = 0;
const OPEN = 1;
const CLOSED = 3;

const NativeWebSocket = globalThis.WebSocket;

/** Installs the terminal transport in place of the browser's `WebSocket`. */
export function installTerminalSockets(): void {
  if (!NativeWebSocket) {
    return;
  }

  const patched = function (this: unknown, url: string | URL, protocols?: string | string[]) {
    const href = typeof url === "string" ? url : url.href;

    if (isTerminalUrl(href)) {
      return new TerminalSocket(href);
    }

    return new NativeWebSocket(url, protocols);
  } as unknown as typeof WebSocket;

  patched.prototype = NativeWebSocket.prototype;
  patched.CONNECTING = CONNECTING;
  patched.OPEN = OPEN;
  patched.CLOSING = 2;
  patched.CLOSED = CLOSED;

  globalThis.WebSocket = patched;
}

/**
 * Whether a socket URL is a terminal request.
 *
 * The path and the shell token are what `TerminalApi.connect` puts on the URL;
 * nothing else in the renderer opens such a socket.
 */
function isTerminalUrl(href: string): boolean {
  try {
    const url = new URL(href, location.href);

    return url.pathname === "/api" && url.searchParams.has("shellToken");
  } catch {
    return false;
  }
}

class TerminalSocket {
  readonly url: string;
  readyState = CONNECTING;

  private readonly id: string;
  private readonly listeners = new Map<string, Set<SocketListener>>();
  private readonly pending: TerminalEvent[] = [];
  private settled = false;

  constructor(href: string) {
    this.url = href;

    const url = new URL(href, location.href);
    const request = describeTerminal(url);
    this.id = request.id;

    // The renderer adds its listeners right after the constructor returns, so
    // the open frame must not be dispatched before that.
    setTimeout(() => void this.start(request), 0);
  }

  addEventListener(type: string, listener: SocketListener): void {
    let handlers = this.listeners.get(type);

    if (!handlers) {
      handlers = new Set();
      this.listeners.set(type, handlers);
    }

    handlers.add(listener);
  }

  removeEventListener(type: string, listener: SocketListener): void {
    this.listeners.get(type)?.delete(listener);
  }

  send(command: string): void {
    if (this.readyState !== OPEN) {
      return;
    }

    let message: TerminalInput;

    try {
      message = JSON.parse(command) as TerminalInput;
    } catch {
      return;
    }

    switch (message.type) {
      case "stdin":
        void invokeCommand("freelens_shell_write", { id: this.id, data: message.data }).catch(() => undefined);
        break;
      case "resize":
        void invokeCommand("freelens_shell_resize", {
          id: this.id,
          columns: message.data.width,
          rows: message.data.height,
        }).catch(() => undefined);
        break;
      default:
        // Pings and anything the session does not consume need no answer.
        break;
    }
  }

  close(): void {
    if (this.settled) {
      return;
    }

    this.settled = true;
    this.readyState = CLOSING;
    void invokeCommand("freelens_shell_close", { id: this.id }).catch(() => undefined);
    this.readyState = CLOSED;
    this.dispatch("close", { code: 1000, wasClean: true });
  }

  private async start(request: ShellRequest): Promise<void> {
    const Channel = tauriGlobal()?.core?.Channel as ChannelConstructor | undefined;

    if (!Channel) {
      this.fail("The terminal bridge is not available outside the OxideLens shell");
      return;
    }

    const channel = new Channel<TerminalEvent>();
    channel.onmessage = (event) => this.receive(event);

    try {
      await invokeCommand("freelens_shell_open", { request, events: channel });
    } catch (error) {
      this.receive({ type: "error", message: String(error) });
      return;
    }

    if (this.settled) {
      return;
    }

    this.readyState = OPEN;
    this.dispatch("open", {});
    this.flush();
  }

  private receive(event: TerminalEvent): void {
    if (this.settled) {
      return;
    }

    if (this.readyState !== OPEN) {
      this.pending.push(event);
      return;
    }

    this.handle(event);
  }

  private flush(): void {
    for (const event of this.pending.splice(0)) {
      this.handle(event);
    }
  }

  private handle(event: TerminalEvent): void {
    switch (event.type) {
      case "message":
        this.dispatch("message", { data: JSON.stringify(event.message) });
        break;
      case "closed":
        this.settled = true;
        this.readyState = CLOSED;
        this.dispatch("close", { code: 1000, wasClean: true });
        break;
      case "error":
        this.dispatch("message", {
          data: JSON.stringify({
            type: "status",
            data: { message: event.message, level: "error" },
          }),
        });
        this.settled = true;
        this.readyState = CLOSED;
        this.dispatch("close", { code: 1000, wasClean: true });
        break;
    }
  }

  private fail(message: string): void {
    this.receive({ type: "error", message });
    this.flush();
  }

  private dispatch(type: string, event: { data?: string; code?: number; wasClean?: boolean }): void {
    for (const listener of [...(this.listeners.get(type) ?? [])]) {
      listener(event);
    }
  }
}

/** Maps the renderer's socket URL onto a shell request. */
function describeTerminal(url: URL): ShellRequest {
  const params = url.searchParams;
  const clusterId = getClusterIdFromHost(location.host);
  const type = params.get("type") ?? undefined;
  const pod = params.get("pod") ?? undefined;
  const node = params.get("node") ?? undefined;
  const tabId = params.get("id") ?? "terminal";
  const standalone = type === "standalone" || !clusterId;

  let kind = "local";

  if (standalone) {
    kind = "standalone";
  } else if (type === "pod-exec" || type === "pod-attach") {
    kind = type;
  } else if (node) {
    kind = "node";
  } else if (type) {
    // A type this shell cannot open (debug containers today). Rust reports it
    // as an unsupported kind instead of silently starting a local shell.
    kind = type;
  }

  const podTerminal = kind === "pod-exec" || kind === "pod-attach";

  return {
    id: `${tabId}:${uniqueId()}`,
    clusterId: standalone ? undefined : clusterId,
    kind,
    namespace: podTerminal ? (params.get("namespace") ?? "default") : undefined,
    pod: podTerminal ? (pod ?? "") : undefined,
    container: podTerminal ? (params.get("container") ?? undefined) : undefined,
    windows: podTerminal && params.get("os") === "windows",
    columns: 80,
    rows: 24,
  };
}

function uniqueId(): string {
  try {
    return globalThis.crypto.randomUUID();
  } catch {
    return Math.random().toString(36).slice(2);
  }
}
