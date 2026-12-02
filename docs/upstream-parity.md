# Upstream parity matrix

Status legend: `—` not started, `~` in progress, `x` done.

Upstream reference: [freelensapp/freelens](https://github.com/freelensapp/freelens).
Update this file whenever a feature lands; it is the checklist for "all OpenLens features".

## Clusters and navigation

| Feature | Upstream area | Status |
| --- | --- | --- |
| Kubeconfig discovery and context list | `core/features/add-cluster`, main cluster manager | x |
| Connect / disconnect lifecycle | main cluster manager | x |
| Cluster sidebar and status | `cluster-sidebar`, `core/renderer/frames` | ~ (interim shell) |
| Namespace filtering | `core/features/namespace-filtering` | — |
| Resource search and command palette | `command-pallet`, `search-store` | — |
| Hotbar and favourites | `hotbar`, `favorites` | — |
| Multi-window / deep links (`lens://`) | `protocol-handler` | — |

## Workloads

| Feature | Upstream area | Status |
| --- | --- | --- |
| Pods list, live logs, container selection | `core/features/pod-logs`, `kube-object` | x |
| Pod details panel | `kube-object` | x |
| Pod terminal (exec/attach) | `pod-terminal`, `terminal` | x |
| Port-forward | `core/renderer/port-forward` | x |
| Deployments / ReplicaSets / StatefulSets / DaemonSets | `core/features/workloads` | — |
| Jobs and CronJobs | `core/features/workloads` | — |
| Read-only YAML view (pods) | resource actions | x |
| Scale, restart, delete, edit | resource actions | — |

## Config and storage

| Feature | Upstream area | Status |
| --- | --- | --- |
| ConfigMaps and Secrets (masked, certificate summary) | `kube-object`, `secret-certificates`, editing | ~ |
| HPA, LimitRanges, ResourceQuotas, PDBs | resource registries | — |
| PersistentVolumes / Claims / StorageClasses | `persistent-storage` | — |
| Namespaces and Nodes | resource registries | — |

## Network and access

| Feature | Upstream area | Status |
| --- | --- | --- |
| Services, Endpoints, EndpointSlices | resource registries | — |
| Ingresses and NetworkPolicies | resource registries | — |
| ServiceAccounts, Roles, Bindings | resource registries | — |
| CRDs and custom resources | `custom-resources` | — |
| Events | resource registries | — |

## Operations

| Feature | Upstream area | Status |
| --- | --- | --- |
| Helm releases and charts | `core/features/helm-releases`, `helm-charts` | ~ (releases: list, details, values, history; charts and write actions pending) |
| Metrics (Prometheus) dashboards | `metrics`, `core/features/metrics` | ~ (views show the renderer's "metrics are not available" state; no Prometheus client yet) |
| Catalog (cluster templates/apps) | `catalog` | — |
| Logs to file / debug containers | `population-of-logs-to-a-file`, `debug-containers` | — |
| Shell sync and standalone terminal | `shell-sync`, `standalone-terminal` | ~ (shells work; sync/resume does not) |

## Platform

| Feature | Upstream area | Status |
| --- | --- | --- |
| Preferences | `core/features/preferences` | — |
| Themes | `theme`, `docs/themes.md` | — |
| Status bar | `status-bar` | — |
| Kubeconfig add/remove/merge | `add-cluster`, main | — |
| SSO/OIDC and proxy | `resolve-system-proxy`, main auth | — |
| Extensions (JS API and catalog) | `core/extensions`, `extensions` | — |
| Auto-update and notifications | main | — |
| Tray, menu, app lifecycle | `application-menu`, `quitting-and-restarting-the-app` | — |

## Non-functional

| Target | Status |
| --- | --- |
| Idle < 150 MB RSS | — (measured after Phase 2) |
| Connected, 5k pods < 400 MB RSS | — |
| Cold start < 1.5 s | — |
| No polling; event-driven watches | ~ (design rule) |
