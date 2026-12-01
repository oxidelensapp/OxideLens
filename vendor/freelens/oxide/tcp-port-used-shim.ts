// Browser replacement for `tcp-port-used`.
//
// The renderer uses `waitUntilFree` after asking the main process to stop a
// port-forward. In OxideLens the stop runs in Rust and waits for the kubectl
// process to exit, so the port is already released when the request resolves;
// probing it from the webview would need Node's `net`, which does not exist in
// a browser.

export async function waitUntilFree(): Promise<void> {}

export async function waitUntilFreeOnHost(): Promise<void> {}

export async function waitUntilUsed(): Promise<void> {}

export async function waitUntilUsedOnHost(): Promise<void> {}

export default {
  waitUntilFree,
  waitUntilFreeOnHost,
  waitUntilUsed,
  waitUntilUsedOnHost,
};
