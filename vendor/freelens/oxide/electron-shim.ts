// Browser stand-in for the Electron APIs the Freelens renderer imports.
//
// `ipcRenderer` maps onto two Tauri commands and one Tauri event, which lets
// the renderer run unmodified apart from this module and the Vite aliases.

import { invokeCommand, listenEvent } from "./tauri-api";

type IpcListener = (event: unknown, ...args: unknown[]) => void;

const listeners = new Map<string, Set<IpcListener>>();
let subscription: Promise<() => void> | undefined;

function eventForRenderer() {
  return { senderId: 0, frameId: 0, processId: 0 };
}

async function ensureSubscription() {
  if (subscription) {
    return subscription;
  }

  subscription = listenEvent("freelens:ipc", (payload) => {
    const message = payload as { channel: string; args: unknown[] };
    const handlers = listeners.get(message.channel);

    // Cache persistent stores so same-origin cluster frames can load them
    // synchronously through the `conf` shim when their dependency graph is
    // built. The root frame receives the seeded store before it creates any
    // cluster frame.
    if (message.channel.startsWith("store-sync-renderer:")) {
      try {
        localStorage.setItem(
          `oxide-conf:${message.channel.slice("store-sync-renderer:".length)}`,
          JSON.stringify(message.args[0]),
        );
      } catch {
        // Storage can be unavailable; the in-memory listener still runs.
      }
    }

    if (!handlers) {
      return;
    }

    for (const handler of [...handlers]) {
      handler(eventForRenderer(), ...message.args);
    }
  });

  return subscription;
}

function addListener(channel: string, listener: IpcListener) {
  let handlers = listeners.get(channel);

  if (!handlers) {
    handlers = new Set();
    listeners.set(channel, handlers);
  }

  handlers.add(listener);
  void ensureSubscription();
}

function removeListener(channel: string, listener: IpcListener) {
  listeners.get(channel)?.delete(listener);
}

/**
 * Channels that mint a one-time token for a terminal socket.
 *
 * The token authorizes a WebSocket against the main process' local proxy. In
 * OxideLens the socket never reaches a local proxy: `terminal-socket.ts`
 * recognizes it in the renderer and starts the PTY through Rust, so the token
 * has no consumer. It is answered locally instead of round-tripping through
 * IPC, which would turn the byte array into plain JSON.
 */
const SHELL_TOKEN_CHANNELS = new Set(["cluster:shell-api", "app:standalone-shell-api"]);

export const ipcRenderer = {
  invoke(channel: string, ...args: unknown[]) {
    if (SHELL_TOKEN_CHANNELS.has(channel)) {
      return Promise.resolve(new Uint8Array(32));
    }

    return invokeCommand("freelens_ipc_invoke", { channel, args });
  },
  send(channel: string, ...args: unknown[]) {
    void invokeCommand("freelens_ipc_send", { channel, args });
  },
  sendSync() {
    throw new Error("Synchronous IPC is not supported by the OxideLens bridge");
  },
  on(channel: string, listener: IpcListener) {
    addListener(channel, listener);
    return this;
  },
  once(channel: string, listener: IpcListener) {
    const wrapped: IpcListener = (event, ...args) => {
      removeListener(channel, wrapped);
      listener(event, ...args);
    };

    addListener(channel, wrapped);
    return this;
  },
  off(channel: string, listener: IpcListener) {
    removeListener(channel, listener);
    return this;
  },
  removeListener(channel: string, listener: IpcListener) {
    removeListener(channel, listener);
    return this;
  },
  removeAllListeners(channel: string) {
    listeners.delete(channel);
    return this;
  },
};

export const shell = {
  openExternal(url: string) {
    return invokeCommand("freelens_open_external", { url });
  },
  openPath(path: string) {
    return invokeCommand("freelens_open_path", { path });
  },
  showItemInFolder(path: string) {
    void invokeCommand("freelens_show_item_in_folder", { path });
  },
};

export const webFrame = {
  setZoomFactor() {},
  getZoomFactor() {
    return 1;
  },
  setZoomLevel() {},
  getZoomLevel() {
    return 0;
  },
  insertCSS() {
    return "";
  },
};

export const contextBridge = {
  exposeInMainWorld() {},
};

export const nativeImage = {
  createFromPath() {
    return {};
  },
};

export const webUtils = {
  getPathForFile() {
    return "";
  },
};

export const deprecate = {};

// Main-process APIs are absent in the renderer. Shared modules import these
// names and branch on their presence, so they must be exported as undefined.
export const app = undefined;
export const autoUpdater = undefined;
export const BaseWindow = undefined;
export const BrowserView = undefined;
export const BrowserWindow = undefined;
export const clipboard = undefined;
export const contentTracing = undefined;
export const crashReporter = undefined;
export const desktopCapturer = undefined;
export const dialog = undefined;
export const globalShortcut = undefined;
export const inAppPurchase = undefined;
export const ipcMain = undefined;
export const Menu = undefined;
export const MenuItem = undefined;
export const MessageChannelMain = undefined;
export const MessagePortMain = undefined;
export const nativeTheme = undefined;
export const net = undefined;
export const netLog = undefined;
export const Notification = undefined;
export const parentPort = undefined;
export const powerMonitor = undefined;
export const powerSaveBlocker = undefined;
export const protocol = undefined;
export const pushNotifications = undefined;
export const safeStorage = undefined;
export const screen = undefined;
export const session = undefined;
export const ShareMenu = undefined;
export const systemPreferences = undefined;
export const TouchBar = undefined;
export const Tray = undefined;
export const utilityProcess = undefined;
export const View = undefined;
export const webContents = undefined;
export const WebContentsView = undefined;
export const webFrameMain = undefined;

export default {
  ipcRenderer,
  shell,
  webFrame,
  contextBridge,
  nativeImage,
  webUtils,
  deprecate,
  app,
  ipcMain,
  webContents,
  protocol,
  session,
};
