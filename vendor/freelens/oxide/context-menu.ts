/**
 * WKWebView opens its own context menu on right-click. Lens was an Electron
 * application, where right-clicks only reach the renderer: the hotbar, tables
 * and terminal draw their own menus or paste from the clipboard, and a native
 * menu used to overlap them.
 *
 * The platform menu stays available in editable fields, where it carries the
 * clipboard actions and spell checking that the renderer does not reimplement.
 */
export function installContextMenuGuard() {
  window.addEventListener("contextmenu", (event) => {
    const target = event.target;

    if (
      target instanceof Element &&
      target.closest('input, textarea, [contenteditable]:not([contenteditable="false"])')
    ) {
      return;
    }

    event.preventDefault();
  });
}
