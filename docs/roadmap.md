# Roadmap

Phases are ordered by dependency, not by marketing value. Each phase ships in short-lived
branches merged into `main`. A phase is complete only when its exit criteria are met and the
parity matrix is updated.

## Phase 0 — Repository bootstrap (done)

- [x] MIT licence with upstream attribution (`LICENSE`, `NOTICE`)
- [x] `AGENTS.md` / `AGENTS_RU.md` conventions
- [x] Rust toolchain pinned, formatting and lint policy
- [x] Architecture, roadmap, parity matrix (EN + RU)

## Phase 1 — Foundation and first vertical slice (in progress)

- [x] Cargo workspace: `oxidelens-core`, `oxidelens-kube`, `oxidelens-app`, `apps/desktop`
- [x] Tauri shell that starts, loads the renderer, and exposes typed commands
- [x] Kubeconfig discovery (`$KUBECONFIG`, `~/.kube/config`) and context listing
- [x] Connect/disconnect lifecycle with typed connection state
- [x] Namespace listing, pod listing per namespace
- [x] Pod log streaming with cancellation
- [x] Read-only YAML view of a pod
- [x] Pod details panel: containers, conditions, events, owner, labels
- [x] Opt-in live smoke test: namespaces, pods, log stream, manifest
- [x] Interim UI shell: sidebar with contexts, cluster frame, resource table
- [x] Local check suite (fmt, clippy, tests, renderer build) before every commit
- [x] Local release builds for strict SemVer tags (`vX.Y.Z`)
- [ ] CI pipelines and automated GitHub Releases (deferred; everything builds locally for now)
- [ ] Unit/integration tests with fixtures; `fmt`, `clippy -D warnings`, `cargo test` green

Exit criteria: launch the app against a real cluster, browse namespaces/pods, open logs and a
read-only manifest, with no Electron and no Node process at runtime.

## Phase 2 — Renderer parity

- [x] Vendor the upstream Freelens renderer at a pinned commit (`vendor/freelens`, v2.1.0)
- [x] Build the renderer for the webview with Electron and Node shims
- [x] Boot the root frame through the Tauri IPC bridge (`freelens_ipc_invoke` / `freelens:ipc`)
- [x] Populate the catalog from every local kubeconfig context and seed the renderer cluster store
- [x] Connect and disconnect clusters through Rust with live state sync
- [x] Render same-origin cluster frames (sidebar, overview) in the webview
- [x] Run the full cluster frame UI: iframe IPC bridge and WebKit polyfills
- [x] Proxy cluster frame Kubernetes API requests through Rust, including watches
- [x] Cluster accessibility: API discovery and permission reviews in Rust
- [x] Brand fonts: Open Sans for the interface (Lens 2026.11), JetBrains Mono for code and logs
- [x] Readable interface scale: larger type steps, intact table headers, no infinite metrics spinners
- [x] Lens look: system light/dark appearance, Lens palette, table borders and 36px rows, tab and sidebar chrome
- [x] Lens 2026.11 metrics: Open Sans 14/21 at weight 500, 49px top bar, 64px hotbar, 391px navigator, 36px tabs, 21px status bar with the cluster/version
- [x] Lens 2026.11 navigator: Home → Kubernetes Clusters → Local Kubeconfigs → cluster drill-down, Lens tree geometry and colours, pre-activation with inline failure state
- [x] Lens 2026.11 page tabs: preview and pinned tabs, closable, one per open page instead of the section tabs
- [ ] Cover the remaining main-process channels (extensions, remaining persistence)
- [ ] Theme, layout, navigation, and keyboard parity checks
- [ ] Remove the interim shell once parity is verified

Exit criteria: side-by-side screenshot parity for core screens; renderer runs unmodified apart
from the transport adapter.

## Phase 3 — Resource coverage

- [ ] Workloads: Deployments, StatefulSets, DaemonSets, Jobs, CronJobs, ReplicaSets, Pods
- [ ] Config: ConfigMaps, HPA, LimitRanges, ResourceQuotas, PDBs
- [x] Secrets: masked data, certificate summary parsed in Rust, Docker config section
- [ ] Network: Services, Endpoints, Ingresses, NetworkPolicies, EndpointSlices
- [ ] Storage: PVs, PVCs, StorageClasses
- [ ] Access: ServiceAccounts, Roles, RoleBindings, ClusterRoles, ClusterRoleBindings
- [ ] CRDs and custom resources; Events; Nodes; Namespaces
- [ ] Resource actions: scale, restart, delete, cordon/drain, edit YAML

## Phase 4 — Cluster workflows

- [x] Local and pod terminals over the PTY protocol (`exec`/`attach`)
- [ ] Node shells and debug-container terminals
- [x] Port-forward with lifecycle management (pods and services, `kubectl`)
- [x] Helm releases: list, details, values, history (read from the cluster's release objects)
- [ ] Helm charts and repositories; install, upgrade, rollback, delete
- [ ] Metrics (Prometheus integration), cluster and workload dashboards
- [ ] Catalog of cluster templates/apps
- [ ] Multi-cluster workspace and cluster switching

## Phase 5 — Platform features

- [ ] Preferences, hotbar, favourites, status bar
- [ ] Kubeconfig management (add/remove contexts, merge paths)
- [ ] Proxy support and SSO/OIDC flows
- [ ] Deep links (`lens://`), tray, menus, multi-window
- [ ] Notifications and update checks

## Phase 6 — Extensions and hardening

- [ ] Extension host compatibility layer (Node sidecar), versioned protocol
- [ ] Performance benchmarks against the budgets in `AGENTS.md`
- [ ] Packaging, signing, notarisation; Windows and Linux builds
- [ ] Security review (capabilities, CSP, credential handling)
