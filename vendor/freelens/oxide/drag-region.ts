// Makes the Freelens top bar drag the window.
//
// Electron implements `-webkit-app-region: drag`, which is a Chromium feature:
// the renderer's top bar declares it, and WebKit ignores the declaration, so
// the bar swallows the drag. This shim reproduces the behaviour through
// Tauri's native window drag. Controls keep working: upstream marks them with
// `preventedDragging`, and links, buttons, and form fields never start a drag.
//
// The listener runs in every frame. A cluster frame is a same-origin iframe
// with no Tauri API of its own, so the drag command goes through the root
// frame's API (see `tauri-api.ts`).

import { tauriGlobal } from "./tauri-api";

/** The top bar of the root frame and of a cluster frame. */
const TOP_BAR_SELECTOR = '[class*="topBar"]';

/** Controls and upstream's explicit `no-drag` marker. */
const CONTROL_SELECTOR = [
  "a",
  "button",
  "input",
  "select",
  "textarea",
  "label",
  "summary",
  '[contenteditable="true"]',
  '[role="button"]',
  '[role="link"]',
  '[role="menuitem"]',
  '[role="tab"]',
  '[class*="preventedDragging"]',
].join(", ");

export function installWindowDrag(): void {
  document.addEventListener("mousedown", (event) => {
    if (event.button !== 0) {
      return;
    }

    const target = event.target;

    if (!(target instanceof Element)) {
      return;
    }

    if (!target.closest(TOP_BAR_SELECTOR) || target.closest(CONTROL_SELECTOR)) {
      return;
    }

    const currentWindow = tauriGlobal()?.window?.getCurrentWindow?.();
    const startDragging = currentWindow?.startDragging;

    if (!currentWindow || !startDragging) {
      return;
    }

    // Keeps the press from selecting the label under the cursor; the native
    // drag takes over from here.
    event.preventDefault();
    void startDragging.call(currentWindow);
  });
}
