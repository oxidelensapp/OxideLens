import { Buffer } from "buffer";
import process from "process";

type GlobalWithNode = typeof globalThis & {
  Buffer?: typeof Buffer;
  global?: typeof globalThis;
  process?: typeof process & { isMainFrame?: boolean };
  setImmediate?: (callback: (...args: unknown[]) => void, ...args: unknown[]) => unknown;
  clearImmediate?: (handle: unknown) => void;
  requestIdleCallback?: (callback: (deadline: IdleDeadlineLike) => void) => number;
  cancelIdleCallback?: (handle: number) => void;
};

interface IdleDeadlineLike {
  didTimeout: boolean;
  timeRemaining: () => number;
}

const globalWithNode = globalThis as GlobalWithNode;

globalWithNode.process = Object.assign(process, {
  env: { ...process.env, NODE_ENV: "production" },
  // Cluster frames are same-origin iframes. The renderer selects its root
  // frame or cluster frame application from this flag.
  isMainFrame: globalThis.top === globalThis.self,
  platform: "darwin",
  emitWarning: (warning: unknown) => console.warn(warning),
});
globalWithNode.Buffer = Buffer;
globalWithNode.global = globalThis;
globalWithNode.setImmediate ??= (callback, ...args) => setTimeout(callback, 0, ...args);
globalWithNode.clearImmediate ??= (handle) => clearTimeout(handle as ReturnType<typeof setTimeout>);

// WebKit, the macOS webview, has no requestIdleCallback. The renderer's
// render-delay component calls it while mounting the catalog and crashes the
// page without it; a short timeout keeps the same deferral with a bounded
// slice of budget.
globalWithNode.requestIdleCallback ??= (callback) => {
  const start = Date.now();

  return setTimeout(() => {
    callback({
      didTimeout: false,
      timeRemaining: () => Math.max(0, 50 - (Date.now() - start)),
    });
  }, 1) as unknown as number;
};
globalWithNode.cancelIdleCallback ??= (handle) => clearTimeout(handle);
