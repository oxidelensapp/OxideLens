// Thin access to the Tauri API injected with `withGlobalTauri: true`.
//
// Keeping the lookup dynamic means the renderer bundle does not depend on
// `@tauri-apps/api` at build time and can still be opened in a plain browser
// for a smoke check (every call resolves to an inert value).
//
// Tauri injects its API into the main frame only. Cluster frames are
// same-origin iframes, so they borrow the root frame's API rather than getting
// a copy of their own; without this the frame cannot invoke commands or listen
// for events and never leaves its loading screen.

interface TauriGlobal {
  core?: {
    invoke?: (command: string, args?: unknown) => Promise<unknown>;
    Channel?: new <T>() => { onmessage: ((message: T) => void) | null };
  };
  event?: {
    listen?: (
      event: string,
      handler: (event: { payload: unknown }) => void,
    ) => Promise<() => void>;
  };
  window?: {
    getCurrentWindow?: () => { startDragging?: () => Promise<void> };
  };
}

type GlobalWithTauri = { __TAURI__?: TauriGlobal };

/**
 * Returns the Tauri API for this document: its own copy when the shell injected
 * one, otherwise the root frame's copy for a same-origin cluster frame.
 */
export function tauriGlobal(): TauriGlobal | undefined {
  const own = (globalThis as GlobalWithTauri).__TAURI__;

  if (own) {
    return own;
  }

  try {
    const top = window.top as (Window & GlobalWithTauri) | null;

    if (top && top !== window) {
      return top.__TAURI__;
    }
  } catch {
    // Cross-origin frames cannot reach the top window; stay inert.
  }

  return undefined;
}

export async function invokeCommand<T>(command: string, args?: unknown): Promise<T> {
  const invoke = tauriGlobal()?.core?.invoke;

  if (!invoke) {
    throw new Error(`Tauri command "${command}" is unavailable outside the OxideLens shell`);
  }

  return (await invoke(command, args)) as T;
}

export async function listenEvent(
  event: string,
  handler: (payload: unknown) => void,
): Promise<() => void> {
  const listen = tauriGlobal()?.event?.listen;

  if (!listen) {
    return () => undefined;
  }

  return listen(event, (message) => handler(message.payload));
}
