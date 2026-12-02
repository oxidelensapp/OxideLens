# Architecture

OxideLens replaces the Electron/Node.js main process of Freelens with a Rust core while keeping
the Freelens renderer as the user interface. This document describes the target architecture,
the crate boundaries, and the decisions behind them.

## 1. Runtime topology

```
┌───────────────────────────── WebView (React + TS) ─────────────────────────────┐
│  Freelens renderer (vendored) / interim OxideLens shell                        │
│  typed bridge: invoke(command, args) + listen(event)                            │
└───────────────────────────────────┬────────────────────────────────────────────┘
                                    │ Tauri IPC (JSON, camelCase)
┌───────────────────────────────────▼────────────────────────────────────────────┐
│ apps/desktop (Rust)  — commands, capabilities, window/menu, AppState           │
│        │                                                                       │
│        ▼                                                                       │
│ crates/oxidelens-app — services: cluster registry, resource queries, streaming  │
│        │            \                                                          │
│        ▼             ▼                                                         │
│ crates/oxidelens-core   crates/oxidelens-kube                                  │
│ domain + ports          kube-rs adapters (kubeconfig, client, readers)          │
└───────────────────────────────────┬────────────────────────────────────────────┘
                                    │ HTTPS / WebSocket
                              Kubernetes API server
```

The webview never talks to Kubernetes directly. It only calls typed Tauri commands and
subscribes to typed events. This keeps credentials and transport in Rust.

## 2. Crates

### `oxidelens-core`

Pure domain: identifiers, value objects, connection state, resource summaries, and the ports
(traits) that adapters implement. No `tokio`, no `kube`, no `tauri`, no filesystem. This crate is
the easiest to test and must stay dependency-light.

Key ports (grow over time):

- `KubeconfigLoader` — discover kubeconfig paths and parse contexts.
- `ClusterConnector` — establish a connection and return a `ClusterApi` handle.
- `ClusterApi` — server version, resource queries, and a cancellable log stream.

### `oxidelens-kube`

Implements the core ports with `kube`/`kube-client`: kubeconfig discovery (`$KUBECONFIG`, or
`~/.kube/config` together with the other YAML files beside it), client construction, typed reads,
watch streams, log streams, and read-only YAML rendering via `serde-saphyr`. Contexts with the same
name across files are merged once, first file wins, as kubectl and Lens do. All Kubernetes and TLS details stay here. Errors are mapped
to core error types; no `kube` types leak outward.

TLS uses rustls with the `ring` provider (kube's `ring` feature). rustls 0.23 refuses to pick a
process-level `CryptoProvider` when no backend feature is enabled, so the provider choice is
pinned in the workspace dependency table rather than left to feature unification.

### `oxidelens-app`

Application services and use-cases. Holds the cluster registry keyed by `ClusterId`, validates
inputs, orchestrates ports, and exposes DTO-shaped results to the desktop layer. It is
transport-agnostic: the same services can be driven by Tauri, tests, or a future CLI.

### `apps/desktop`

The Tauri shell: window/menu/tray wiring, command handlers (thin), capabilities, and the React
renderer under `ui/`. Command handlers validate arguments, call services, and map errors to a
serialisable envelope.

The product renderer is the vendored Freelens UI at `vendor/freelens`, pinned to upstream
`v2.1.0` (`c4700f9`). It is built for the webview by `vendor/freelens/freelens/vite.oxide.config.ts`;
`vendor/freelens/oxide/` supplies the Tauri entry point, an `electron` shim, and Node polyfills.
`ipcRenderer.invoke` and `send` are routed to the `freelens_ipc_invoke` / `freelens_ipc_send`
commands, and renderer listeners receive one Tauri event (`freelens:ipc`) carrying the original
channel and arguments. Upstream files are left untouched where a shim can carry the difference.
Filesystem and process APIs fail loudly until they become Rust commands.

Branding does not edit upstream sources either. `oxide/fonts.scss` declares the Open Sans,
Inter and JetBrains Mono faces bundled in `oxide/fonts/` and points `--font-main` and
`--font-monospace` at them; the declarations sit under `html:root`, because upstream declares the
same variables in `app.scss`, which loads later, and a more specific selector wins without
`!important`. Open Sans, bundled as the same variable font Lens 2026.11 embeds, is the default
interface face; the page is 14px/21px at weight 500, as in Lens. The terminal keeps its own
preference (`--font-terminal` via the user store), and the editor font is a preference as well,
so neither is forced. The shell seeds both with JetBrains Mono at 13px and migrates the upstream
default (Roboto Mono at 12px) once, because Roboto Mono is not part of the brand font set and
would otherwise fall back to whatever monospace the system picks.

The app looks like the Lens it was forked from. Appearance follows the system: the shell answers
the renderer's `initial-system-theme-type` request from the window's theme and broadcasts
`system-theme-type-update` when the window reports a change, so the light and dark variants switch
with macOS instead of staying dark. The palette is the Lens one: the tokens of the default theme
in `freelens.theme.yaml` carry Lens' blue accent (#3d90ce), its greys and its status colours for
both variants, with the navigator's selection derived from `borderFaintColor` exactly as Lens
mixes it. That file is the one vendored file whose data OxideLens owns; the theme system
needs the tokens where the renderer reads them, and an overlay could only fight the inline
properties the renderer sets on `:root`. The parts a colour token cannot express live in
`oxide/lens-parity.scss` carries the 2026.11 chrome metrics: a 49px top bar with the arrows at
x=80, a 64px hotbar of 47x48 slots, a 391px navigator whose header is 36px and whose cluster
switcher is a 45px row, 26px navigator rows, 36px view tabs, a 44px list toolbar, a 47px table header
and a 21px status bar. The 36px data rows come from the table's `rowPadding` default (9.5). The
hotbar starts empty on a new profile: the fork's Welcome and Catalog shortcuts are not seeded,
and they are removed from existing stores. The status bar shows the connected cluster and its
server version from the catalog entity's
`metadata.kubeVersion`; the shell fills that on connection. Lens' licence, upgrade and account
items are intentionally absent: they are commercial chrome, not part of the interface to copy.

The navigator is Lens' drill-down tree, not the fork's reorderable menu. Its scope stack runs
from Home through the Kubernetes Clusters section and Local Kubeconfigs to one cluster. The
selector above the tree names the current scope and lists the scopes back to Home; the tree rows
carry the same back, expand and drill chevrons as Lens. Home and Local Kubeconfigs list every
Kubernetes cluster entity, and only the active context expands into its resources; the cluster
scope shows one context and its pages. The tree renders inside the cluster frame because that
frame owns the resource items, but it reads the catalog through the registry, which every renderer
receives over IPC. The scope stack is kept in session storage, so the frame that opens after a
drill reads the scope its predecessor chose.

Clicking a context's drill chevron activates that cluster through the existing Rust activation
channel before navigating to `/cluster/<id>`. The current frame stays visible while the
connection is established, the row shows a spinner, and a failed activation leaves the frame in
place with the refresh and warning controls Lens shows instead of replacing the window with the
full-screen "Connecting" status. Clicking the row itself only expands or collapses a context;
entering a cluster is the chevron's job. Context and root expansion live in the sidebar storage,
and the magnifier opens the cluster command palette. The context row carries the hotbar menu, the
connection dot, and the Lens warning state. The cluster dropdown the fork drew,
`sidebar-cluster.tsx`, is gone.

Cluster pages follow Lens' tab model: one preview tab (italic) follows the open page and is
replaced by the next navigation, while a double-click pins a tab and pinned tabs stay until they
are closed. Closing the last tab returns to the catalog. The tabs live in the cluster frame that
owns the page and its navigator, so every open cluster keeps its own set for the session; the
fork's section tabs (Config Maps / Secrets / …) are not rendered, because the page tab carries
the title.

`oxide/typography.scss` keeps Lens' type scale (14px body, 12px secondary, 16px headings) and gives
table columns a minimum width taken from their column class. Upstream sizes columns by a flex
share of the window, so a narrow window squeezes them below the width of their own header and the
labels are clipped mid-word; the class carries the minimum to the header and the rows alike, which
keeps the two aligned, and columns resize from the header as before.

Build the renderer with `scripts/build-oxide-renderer.sh` (Node 24, pinned pnpm). The default
Tauri configuration keeps the interim shell; `apps/desktop/src-tauri/tauri.oxide.conf.json`
selects the vendored renderer, enables `withGlobalTauri`, and points `frontendDist` at
`vendor/freelens/oxide/dist`. Run it with
`TAURI_CONFIG="$(cat apps/desktop/src-tauri/tauri.oxide.conf.json)" cargo run -p oxidelens-desktop`
or with the Tauri CLI's `--config` flag.

The shell feeds the renderer catalog from `catalog:items`; kubeconfig contexts are also seeded
into the renderer's cluster store over `store-sync-renderer:<path>` once its listener is
registered. The renderer's own store updates arrive on `store-sync-main:<path>` and Rust writes
them to the user data directory. `activate-cluster` and `deactivate-cluster` call
`ClusterService`, and each transition is broadcast as `cluster-state-sync`. Activation is
idempotent: re-opening an active cluster keeps its frame and only re-broadcasts the cached
discovery result, and a forced activation (`force`, the Reconnect button) replaces the
connection without broadcasting an intermediate disconnect. The renderer drops a cluster frame
as soon as its state reports `disconnected`, so a needless disconnect leaves the view stuck on
"Connecting" with no frame to show. Cluster frames stay
on the same origin (the cluster id travels in the query string) because Tauri's custom protocol
does not resolve subdomains; a `conf` shim backed by `localStorage` lets a frame build its store
before its dependency graph starts.

Cluster frames are same-origin iframes, and Tauri injects its JavaScript API into the main
frame only. The `tauri-api` shim therefore resolves `window.__TAURI__` in the frame itself and
falls back to `window.top` for a same-origin frame; command calls, event subscriptions, and the
kube-proxy channel all use the root frame's API. The same shim fills WebKit gaps that Electron's
Chromium hid: the renderer's render-delay component calls `requestIdleCallback`, which WebKit
does not provide, and the catalog crashes without it. The shell also mirrors renderer log
entries into `tracing`, so a frame that fails to boot is visible in the shell's log instead of
only in the renderer's log file. The top bar declares `-webkit-app-region: drag`, an Electron
feature WebKit ignores, so a shim starts the native Tauri window drag on mousedown over the bar
and leaves links, buttons, form fields, and upstream's `no-drag` elements alone. WebKit also
opens its own context menu on right-click, which Electron did only when the renderer asked for
it; an early `contextmenu` guard prevents that menu outside editable fields, so the hotbar's
"Remove from Hotbar" and the table and terminal menus are not covered by the platform one.

Kubernetes API traffic from a cluster frame is proxied by Rust. The renderer shim replaces
`globalThis.fetch` and turns any request under `/api-kube/` into one of three commands:
`freelens_kube_request` for complete responses, `freelens_kube_watch` for streams, and
`freelens_kube_watch_cancel` to stop one. Requests carry only a method, a path, and a body; the
adapter joins the path with the cluster's server address and attaches the connection's
credentials, so the renderer can name neither the host nor the token. Watches stream base64
chunks over a Tauri channel, are registered by a renderer-chosen id, and are cancelled when the
frame drops the stream or the cluster disconnects.

The renderer also needs to know which resources to show: it builds its routes from
`resourcesToShow` in the cluster state. Rust computes that answer when a cluster connects —
API discovery for the served kinds, `SelfSubjectRulesReview` per reachable namespace for the
listable ones, and `SelfSubjectAccessReview` for the admin and global-watch flags — caches it on
the connection, and re-runs it when the renderer reports a change in custom resource definitions.

Terminals do not travel over the Kubernetes proxy. The renderer opens a WebSocket to `/api`
and speaks Freelens' `TerminalMessage` protocol over it; `terminal-socket.ts` recognizes that URL
and replaces it with a Rust PTY session (`freelens_shell_open`, `_write`, `_resize`, `_close`)
while keeping the `WebSocket` surface the renderer expects. Local and cluster shells run the
user's shell; pod terminals run `kubectl exec` or `attach` with the cluster's context and
kubeconfig, so credentials stay in Rust and Kubernetes names are validated before they become
arguments. Node shells and debug-container terminals are not implemented yet.

Port-forwards use the same fetch shim for the renderer's main-process routes: `/api/pods/port-forward/…`
is answered by `freelens_port_forward_start`, `_get`, and `_stop` instead of a local HTTP proxy.
Rust starts `kubectl port-forward`, parses the local port from its output, and returns it to the
renderer; the registry stops the process when the forward is deleted, the cluster disconnects, or
the application exits, so no listener outlives the window. The renderer cannot choose a kubeconfig
or inject arguments: the context and path come from the connected candidate, and names and the
address are validated first. A requested local port is bound as a probe before kubectl starts, and
a service is checked for ready endpoints, so a busy port or a selector with no pods fails
immediately instead of waiting for the start timeout.

Helm releases are read from the cluster, not from a `helm` binary. Helm stores every revision as
a Secret (or, with the `configmap` driver, a ConfigMap) labelled `owner=helm`, and
`HelmService` in `oxidelens-app` lists those objects through the same authenticated API client
as every other request, decodes the base64 payload, gunzips it, and parses the release JSON.
Listing keeps the object with the highest `version` label per release before decoding, so a
cluster with many superseded revisions costs one request page and one decode per release. The
renderer gets the list and the details over its `list-helm-releases` and `get-helm-release`
channels and the details view renders values, notes, and the resources decoded from the
manifest. History and values, which Freelens serves over main-process HTTP routes, are answered
by the fetch shim with `freelens_helm_release_history` and `freelens_helm_release_values`; the
history reads the superseded revisions too, while every other view shows the latest one. Chart
repositories and the write actions (install, upgrade, rollback, delete) still need a helm
binary and are not implemented.

The secret details include a summary of the X.509 certificates in a secret's data, which
Freelens parses in its main process. The shell answers the renderer's `parse-secret-certificates`
channel from `oxidelens-app`: the renderer sends only the PEM certificate blocks it found, Rust
reads them with `x509-parser`, and returns the common name, organization, issuer, DNS names, IP
addresses, serial number, and validity dates. A block that does not parse is skipped, and a key
without a parsable certificate is left out, so one broken entry cannot hide the rest. That
channel used to have no answer, and the renderer stored `null` where it expected a list, which
failed the cluster frame as soon as a secret with a certificate was opened. The vendored
component now checks the reply before storing it, so a missing answer leaves the section empty.

The same drawer has a Docker config section for `kubernetes.io/dockerconfigjson` (and the older
`kubernetes.io/dockercfg`). The renderer parses `.dockerconfigjson` / `.dockercfg` itself, keeps
one entry per registry, splits an `auth` field into its user and password, and masks the password
and identity token until they are shown. No IPC is involved: the values are already in the
renderer's copy of the secret, and Lens shows only the base64 string, so this section is an
OxideLens addition rather than a parity fix.

Prometheus metrics are not implemented either, and the renderer asks for them through
`POST /api/metrics` as main-process routes. The shim answers that request with an empty result
set, which is exactly what Freelens returns for a cluster without a Prometheus configuration.
A failing request would not be harmless: the renderer's async computed stays pending when the
metrics request rejects, so the cluster overview and the pod details drawer would spin forever.
The empty answer lets them render their own "metrics are not available" panels instead.

## 3. State and concurrency

- Tokio multi-threaded runtime (Tauri default).
- `AppState` holds `Arc` handles to services; Tauri manages it as shared state.
- A `ClusterId` is a stable, opaque identifier derived from the kubeconfig context identity
  (the MD5 of path + context name, matching Freelens), never from a display name or list index.
- Watch and log tasks are spawned per subscription and cancelled through `CancellationToken`
  when the UI unsubscribes or the cluster disconnects. No orphaned tasks, no polling loops.
- Backpressure: streams are coalesced/batched before crossing IPC; the UI receives deltas, not
  full snapshots per event.

## 4. Error model

- Core defines `OxideError` with a `kind` (`InvalidInput`, `NotFound`, `Unauthorized`,
  `Unavailable`, `Internal`) and a safe message.
- Adapters attach context but must redact credentials, tokens, and certificate material.
- The desktop layer serialises errors as `{ kind, message }`; the UI maps `kind` to the same
  notification/error surfaces Freelens uses.

## 5. Security

- Kubeconfig files are read locally; they are never uploaded or sent to the webview.
- The Tauri capability set is minimal: only the commands the renderer needs.
- CSP is restrictive; no remote content is loaded into the main window.
- Secrets are not logged. Debug logging of request headers/bodies is disabled by default.
- Terminal and port-forward sessions validate Kubernetes names and build the `kubectl` argv
  directly; the renderer cannot inject shell words or pick a kubeconfig path.
- Token refresh, exec credential plugins, and proxy support are implemented in Rust; plugin
  execution runs as an explicit, auditable subprocess.

## 6. Decisions (ADRs)

### ADR-001 — Tauri instead of Electron

Electron bundles Chromium and Node.js per app. Tauri uses the OS WebView and a Rust core, which
matches the memory goal and keeps the renderer portable. Trade-off: WebView differences across
platforms must be tested; macOS (WKWebView) is the reference platform first.

### ADR-002 — Reuse the Freelens React renderer

The UI must be identical. Freelens is MIT-licensed, so its renderer is vendored (pinned upstream
commit) and its Electron messaging layer is replaced by a Tauri bridge. This is cheaper and more
faithful than reimplementing thousands of components. Attribution is preserved in `NOTICE`.

### ADR-003 — kube-rs as the Kubernetes client

`kube`/`kube-client` provides typed resources, watches, exec, and port-forward with rustls. It is
the de-facto Rust client and avoids reimplementing discovery, auth, and watch semantics.

### ADR-004 — Ports and adapters, four crates

Domain purity keeps business rules testable without a cluster and allows swapping transport
(kube-rs, mocks, future extension host). The dependency rule is enforced by workspace review and
`cargo deny`-style checks later.

### ADR-005 — Interim UI shell

Until the upstream renderer is vendored (Phase 2), `apps/desktop/ui` contains a deliberately
small React shell that uses the same layout primitives and theme tokens. It exists to prove the
IPC vertical slice and is expected to be replaced by the vendored renderer, not extended
indefinitely.

## 7. Build and packaging

- `cargo` workspace builds the Rust side; Vite builds the renderer.
- Tauri bundles the app: `.app`/`.dmg` on macOS, `.msi` and AppImage/deb later.
- Release builds use LTO and `codegen-units = 1` for size and startup time.
- Verification runs locally before every commit: formatting, clippy, tests, and
  the renderer build. CI pipelines are deferred until the project stabilises.
- Releases are tag-driven: a strict `vX.Y.Z` tag is validated against the
  workspace and renderer versions, then the arm64 macOS bundles are built
  locally with the Tauri CLI and published to the Releases page. See
  `docs/releasing.md`.
- Signing/notarisation are release concerns and are not part of local development.
