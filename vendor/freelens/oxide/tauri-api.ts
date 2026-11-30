// Thin access to the Tauri API injected with `withGlobalTauri: true`.
//
// Keeping the lookup dynamic means the renderer bundle does not depend on
// `@tauri-apps/api` at build time and can still be opened in a plain browser
// for a smoke check (every call resolves to an inert value).

interface TauriGlobal {
  core?: { invoke?: (command: string, args?: unknown) => Promise<unknown> };
  event?: {
    listen?: (
      event: string,
      handler: (event: { payload: unknown }) => void,
    ) => Promise<() => void>;
  };
}

function tauri(): TauriGlobal | undefined {
  return (globalThis as { __TAURI__?: TauriGlobal }).__TAURI__;
}

export async function invokeCommand<T>(command: string, args?: unknown): Promise<T> {
  const invoke = tauri()?.core?.invoke;

  if (!invoke) {
    throw new Error(`Tauri command "${command}" is unavailable outside the OxideLens shell`);
  }

  return (await invoke(command, args)) as T;
}

export async function listenEvent(
  event: string,
  handler: (payload: unknown) => void,
): Promise<() => void> {
  const listen = tauri()?.event?.listen;

  if (!listen) {
    return () => undefined;
  }

  return listen(event, (message) => handler(message.payload));
}
