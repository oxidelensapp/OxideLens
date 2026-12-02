# OxideLens renderer entry

The upstream Freelens renderer is written for an Electron renderer with Node
integration. This directory supplies the browser-side substitutions:

- `index.html`, `index.ts` — Tauri entry point; imports the upstream renderer.
- `fonts.scss`, `fonts/` — Open Sans (interface, Lens 2026.11's variable font) and JetBrains Mono
  (code, logs), with their OFL licences; overrides `--font-main` and `--font-monospace` under
  `html:root` so the override beats upstream's later `:root` block. The terminal and editor fonts
  stay user preferences; the shell seeds them with JetBrains Mono at 13px
  (`apps/desktop/src-tauri/src/user_store.rs`).
- `typography.scss` — the interface scale: Lens' 14/12/16 type steps, a minimum width per table
  column class so headers are not clipped mid-word, a single-line cluster name, and a steady
  sidebar gutter so labels do not rewrap when the nav starts scrolling.
- `lens-parity.scss` — the parts of Lens' look that a colour token cannot carry: the 49px top
  bar, 64px hotbar, 391px navigator, 36px view tabs and 21px status bar; the grey pill on the
  current item; the 26px navigator rows; the cluster dropdown and Navigator header; table, header and
  toolbar metrics; and the browser-tab shape of the view tabs.
- `context-menu.ts` — suppresses the platform context menu outside editable fields. Electron
  showed none unless the renderer asked for one, so in WebKit the native menu used to cover the
  hotbar's "Remove from Hotbar" and the table and terminal menus. Inputs, text areas and
  contenteditable elements keep the native menu for copy, paste and spell checking.
- `polyfills.ts` — `process`, `Buffer`, `global`, `setImmediate`, and
  `requestIdleCallback` globals; WebKit lacks the idle callback the renderer's
  render-delay component calls, and the catalog crashes without it.
- `electron-shim.ts` — `ipcRenderer`, `shell`, `webFrame`, and inert
  placeholders for main-process APIs.
- `tauri-api.ts` — dynamic access to the Tauri global and the `freelens:ipc`
  event. Tauri injects its API into the main frame only, so a same-origin
  cluster frame borrows `window.top.__TAURI__` for commands and events.
- `path-shim.ts` — POSIX path functions plus the `win32` object some
  dependencies destructure unconditionally.
- `os-shim.ts` — `os-browserify` plus `userInfo`, `hostname`, and `cpus`.
- `util-shim.ts` — Node `util` plus `isDeepStrictEqual` and explicit
  `promisify`/`callbackify` re-exports.
- `conf-shim.ts` — `conf` backed by a `localStorage` cache the shell fills from
  `store-sync-renderer` events; cluster frames need the store before their
  dependency graph starts.
- `cluster-frame-url.ts` — same-origin cluster frame URLs carrying the cluster
  id in the query string instead of a subdomain, which Tauri custom protocols
  do not resolve. The id is remembered in module state and `window.name` so
  router navigation and reloads keep the frame bound to its cluster.
- `kube-proxy.ts` — replaces `globalThis.fetch` and routes `/api-kube/` traffic
  to the shell's `freelens_kube_*` commands, completing responses directly and
  turning watches into a `ReadableStream` fed by a Tauri channel. It also
  answers the renderer's `/api/pods/port-forward/…` routes with the
  `freelens_port_forward_*` commands, which own the `kubectl port-forward`
  process, and its Helm `/api/v2/releases/<namespace>/<name>/{history,values}`
  routes with `freelens_helm_release_history` and `freelens_helm_release_values`,
  which read the release objects helm stores in the cluster. The metrics route
  (`POST /api/metrics`) is answered with an empty result set, which is what
  Freelens returns for a cluster without Prometheus; the views then show their
  own "metrics are not available" state instead of waiting forever.
- `tcp-port-used-shim.ts` — the renderer probes a local port after stopping a
  forward. Rust stops the process before the request resolves, and `net` has
  no browser equivalent, so the probe resolves immediately.
- `drag-region.ts` — turns the top bar into a window drag handle. The renderer
  declares `-webkit-app-region: drag`, which only Chromium implements; the shim
  starts the native Tauri drag on mousedown and leaves controls and upstream's
  `no-drag` elements clickable.
- `terminal-socket.ts` — recognizes the renderer's terminal WebSocket
  (`/api?...shellToken`) and presents it as a Rust PTY session instead, with
  the same `WebSocket` surface. Local and cluster shells run the user's shell;
  pod terminals run `kubectl exec`/`attach`. Every other URL uses the browser's
  WebSocket. The shell-token channels are answered in `electron-shim.ts`, since
  the token has no local proxy to protect.
- `querystring-shim.ts` — `node:querystring`, which the shared JSON API client
  uses to frame list parameters; without it Vite leaves an empty module and
  every list request throws.
- `fs-shim.ts`, `fs-promises-shim.ts`, `child-process-shim.ts` — permissive
  startup stubs: reads return empty values, writes are discarded, and process
  execution fails loudly. Real filesystem and process operations move to Rust
  commands; replace the stubs call site by call site.
- `../freelens/vite.oxide.config.ts` — browser-target Vite config and node
  polyfill aliases.

## Vendored files OxideLens changes

Some upstream files are edited rather than overlaid, for data or structure an overlay cannot
reach:

- `packages/core/src/features/theme/files/common/freelens.theme.yaml` — the default theme's
  tokens, for both variants, carry the Lens palette (blue `#3d90ce` accent, Lens' greys and
  status colours, `#ededed` sidebar and hotbar, `#f8f8f8` table header). The renderer applies
  these tokens as inline properties on `:root`. The navigator keeps Lens' exact values as well:
  `borderFaintColor` drives the selected and hovered row through the same `color-mix` Lens uses,
  the dark `borderColor` is `#2d2f31`, the light selection is `#e8e8e8`, and the hotbar cell is
  `#1f2123` in the dark theme and `#d2d2d2` in the light one.
- `packages/core/src/renderer/components/table/table.tsx` — `rowPadding` is 9.5 instead of 8, which
  makes the 36px rows of Lens 2026.11; the virtual list sizes its rows from this value, not from
  CSS.
- `packages/core/src/features/secret-certificates/renderer/secret-certificates.tsx` — the answer
  from the certificate channel is checked with `Array.isArray` before it is stored. The channel
  crosses IPC, and a reply that is not a list used to fail the whole cluster frame while a
  secret's details were open.
- `packages/core/src/renderer/components/config-secrets/secrets.tsx` — adds the Labels column
  (badges, as Lens 2026.11 shows it) to the Secrets table.
- `packages/core/src/renderer/components/layout/page-tabs.tsx` — the page tabs above the
  content. A page opens in a single preview tab (italic) that is replaced by the next page;
  double-clicking a tab pins it, pinned tabs stay, and closing the last tab returns to the
  catalog, as Lens does. The strip renders per cluster frame, so each open cluster keeps its
  own tabs for the session.
- `packages/core/src/renderer/components/tabs/tabs.tsx` — `Tab` gained the optional `ephemeral`
  flag and the close button the page tabs use.
- `packages/core/src/renderer/components/layout/siblings-in-tab-layout.tsx` — no longer renders
  the fork's section tabs (Config Maps / Secrets / …); Lens has one page tab per open page, and
  the page title lives in the tab.
- `packages/core/src/renderer/frames/cluster-frame/cluster-frame-layout-child-component.injectable.tsx`
  and `cluster-frame.module.css` — put the page tab strip above the routed page and give the
  page the remaining height.
- `packages/core/src/renderer/components/config-secrets/secret-details.tsx` — renders the
  `SecretDockerConfig` section between the data and the certificates. The section itself lives in
  `packages/core/src/features/secret-docker-config`; it parses the `.dockerconfigjson` and
  `.dockercfg` values in the renderer, masks the password and identity token until they are
  shown, and is an OxideLens addition (Lens shows only the base64 value).
- `packages/core/src/renderer/components/layout/sidebar-storage/sidebar-storage.injectable.ts` —
  the default width is 391px, and the storage key is `sidebar-v3` so an existing 200px profile
  opens at Lens' width once.
- `packages/core/src/renderer/components/layout/main-layout.tsx` — the resizer allows Lens' wider
  navigator (up to 700px) instead of stopping at 400px.
- `packages/core/src/renderer/components/layout/sidebar.tsx` — owns Lens' navigator scope stack:
  Home, Kubernetes Clusters, Local Kubeconfigs, or one cluster. The stack is kept in session
  storage so the cluster frame opened by a drill reads the scope its predecessor chose.
- `packages/core/src/renderer/components/layout/lens-navigator.tsx` — the drill-down tree itself.
  Home and Local Kubeconfigs list every context from the catalog registry; a cluster scopes the
  tree to one context and its pages. The row toggles expansion, the chevron activates the cluster
  through Rust and then navigates to `/cluster/<id>`, and a failed activation leaves the frame in
  place with Lens' refresh and warning controls. `sidebar-cluster.tsx` and its stylesheet are
  removed.
- `packages/core/src/renderer/components/layout/navigator-header.tsx` — Lens' scope selector,
  which names the current scope and lists the scopes back to Home, and the magnifier that opens
  the cluster command palette.
- `packages/core/src/renderer/components/layout/navigator-scope.ts` — the scope type, labels and
  the session-stored stack shared by the header and the tree.
- `packages/core/src/renderer/components/avatar/lens-cluster-color.ts` — the default cluster icon
  colour of Lens. Lens seeds randomColor with the catalog entity id and asks for the dark
  luminosity; this local port of the deterministic part gives the same colour, and it is why the
  context icon matches Lens' rather than the fork's contrast-safe hash.
- `packages/core/src/renderer/components/avatar/cluster-icon.tsx` and `kubernetes-wheel.svg` —
  the default cluster icon itself: Lens' Kubernetes wheel filled with that colour, with no
  background circle, in the navigator and on the page tab.
- `packages/core/src/renderer/components/layout/sidebar-item.tsx` and
  `sidebar-items.module.scss` — rows are 26px high, the expand arrow sits before the icon, icons
  are 16px and each level indents by 8px, which is Lens' tree geometry. The guide line of the
  column that belongs to the open cluster takes that cluster's colour. The favorites pin is gone
  with the favorites group, which Lens does not have.
- `packages/core/src/features/hotbar/storage/common/storage.injectable.ts` — a new profile starts
  with every hotbar cell empty, and the fork's Welcome and Catalog shortcuts are removed from
  existing stores.
- `packages/core/src/renderer/components/cluster/cluster-overview-sidebar-item.injectable.tsx` —
  the page is titled "Overview" and uses the dashboard icon, as Lens names it.
- `packages/core/src/renderer/components/{config,network,events}/*-sidebar-item.injectable.tsx` —
  the group icons are Lens' settings, share and schedule glyphs.
- `packages/core/src/renderer/components/config-{mutating,validating}-webhook-configurations/*sidebar-items.injectable.ts`
  — the labels read "Mutating/Validating Webhook Configurations", as in Lens.
- `packages/core/src/renderer/components/status-bar/status-bar.tsx` and
  `status-bar.module.scss` — the connected cluster and its server version sit in the status bar
  after the registered items. The version comes from `metadata.kubeVersion`, which the shell adds
  to the catalog entity on connection. Lens' license, upgrade and account items are deliberately
  not reproduced.

Build from the repository root:

```sh
scripts/build-oxide-renderer.sh
```

The output is `vendor/freelens/oxide/dist`, which the Tauri shell serves when
the OxideLens renderer configuration is selected.

Run it with the overlay config:

```sh
TAURI_CONFIG="$(cat apps/desktop/src-tauri/tauri.oxide.conf.json)" \
  cargo run -p oxidelens-desktop
```

With the Tauri CLI, the equivalent is
`tauri dev --config apps/desktop/src-tauri/tauri.oxide.conf.json`.

`TAURI_CONFIG` must be present while the Rust crate is built, not only while
the binary runs, because Tauri embeds the resolved config at compile time.

## Current limitations

- Filesystem reads return `{}`/empty lists and writes are discarded. Stores are
  seeded and persisted through the `store-sync-*` channels, not through `conf`.
- Kubernetes requests and watches from cluster frames go through Rust, which
  discovers resources and reviews permissions on connect. Resource views work
  for the kinds that discovery and the permission reviews report.
- Terminals run local shells and pod `exec`/`attach`. Node shells, debug
  containers, and terminal resumption across a reload are not implemented.
- Port-forwards run `kubectl port-forward` from the system `PATH` (or
  `$KUBECTL`); a bundled kubectl is not shipped yet.
- General process execution and extension installation still need Rust
  commands.
