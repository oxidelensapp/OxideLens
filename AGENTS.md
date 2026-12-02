# AGENTS.md — OxideLens Working Guide

OxideLens is a Rust reimplementation of the [Freelens](https://github.com/freelensapp/freelens)
Kubernetes IDE. The product goal is functional parity with OpenLens/Freelens while replacing
the Electron main process and its Node.js runtime with a Rust core, and replacing Electron with
Tauri (system WebView) to cut memory usage.

This file is the single source of truth for architecture, conventions, and process. Read it
before changing code. Keep it current: every structural decision and every finished milestone
must be reflected here in the same commit. The Russian translation lives in `AGENTS_RU.md` and
must be updated together with this file.

---

## 1. Goals and non-goals

Goals:

- Reimplement all Freelens/OpenLens features on a Rust core (Kubernetes client, catalogue,
  cluster lifecycle, logs, terminal, port-forward, Helm, metrics, preferences, hotbar, etc.).
- Keep the user interface visually and behaviourally identical to Freelens.
- Replace Electron with Tauri. The renderer is a webview; all native work happens in Rust.
- Ship a small, fast, memory-efficient application with a clean, testable architecture.

Non-goals (for now):

- Redesigning the UI. Visual changes are out of scope unless required for parity.
- Supporting the legacy Electron main process. Electron is never reintroduced.
- A brand-new extension API. The JS extension layer is deferred, but the architecture must keep
  a seam for it (see §7).

## 2. Current status

Milestone 0 (repository bootstrap) is complete. Milestone 1 (foundation and first vertical
slice) is in progress: the Cargo workspace, Tauri shell, kubeconfig discovery, connection
lifecycle, namespace listing, the pod table, cancellable pod log streaming, the read-only
pod manifest view, and the pod details panel are implemented. Phase 2 has started: the Freelens
renderer is vendored at `v2.1.0`, builds for the webview, and boots its root frame through the
Tauri IPC bridge. Every kubeconfig context in `~/.kube` populates the catalog, the navigator
drills from Home through Local Kubeconfigs into one cluster, activation happens before the
drill navigates, pages open as preview/pinned tabs, connect/disconnect is driven by Rust,
cluster frames render same-origin, and their Kubernetes API traffic (requests and watches) is
proxied through Rust, which also discovers resources and reviews permissions for them. Terminal
tabs run through a Rust PTY bridge: local and cluster shells plus pod `exec`/`attach`; node
shells and debug containers are pending. Port-forwards for pods and services run
`kubectl port-forward` from Rust and stop with the cluster or the application. Helm releases are
read from the cluster's release Secrets and ConfigMaps, so the release list, its details, values,
and history need no helm binary. Covering the remaining main-process channels and the parity
checks are the next milestones.

See `docs/roadmap.md` for the live checklist and `docs/upstream-parity.md` for the feature
matrix. Update both when a feature lands.

## 3. Repository layout

```
crates/
  oxidelens-core/   Pure domain types, ports (traits), errors. No I/O, no async runtime deps.
  oxidelens-kube/   kube-rs adapters: kubeconfig discovery, client factory, resource readers.
  oxidelens-app/    Application services/use-cases orchestrating core ports.
apps/
  desktop/
    src-tauri/      Tauri shell (Rust), IPC commands, capabilities, bundling.
    ui/             React renderer (Vite), typed bridge to the shell.
docs/               Architecture, roadmap, parity matrix (EN + _RU).
reference/          Local, git-ignored checkout of upstream Freelens. Never committed.
vendor/freelens/    Vendored Freelens renderer at a pinned tag; oxide/ holds the Tauri entry and shims.
scripts/            Repository tooling (vendoring, release checks, renderer builds).
```

Dependency direction is strictly inward:

```
desktop -> oxidelens-app -> oxidelens-core
                    \-----> oxidelens-kube (adapter implements core ports)
```

`oxidelens-core` must not depend on `kube`, `tauri`, `tokio`, or any transport crate.
`oxidelens-app` depends on `core` and on ports only; adapters are injected by `desktop`.

## 4. Rust conventions

- Edition 2024, stable toolchain pinned in `rust-toolchain.toml`. Never bump the channel
  without updating the docs and the pinned version used by local builds.
- `#![forbid(unsafe_code)]` in every crate unless a documented exception is required.
- Formatting: `cargo fmt` with the repo `rustfmt.toml`; formatting is not a style debate.
- Lints: workspace lint table (see root `Cargo.toml`); the lint command is
  `cargo clippy --workspace --all-targets -- -D warnings`.
- Libraries return typed errors with `thiserror`. `anyhow` is allowed only in the binary crate
  and in tests. Never `unwrap`/`expect` on fallible I/O in production paths; use `?`.
- Prefer `Arc<str>`/`Arc<[T]>` for immutable shared data crossing tasks; avoid `String` clones
  in hot paths.
- Async: Tokio. Do not block the async runtime with synchronous I/O; use `spawn_blocking` for
  filesystem-heavy or blocking library calls.
- Public items get `///` docs. Document invariants and error conditions, not restatements of
  the signature.
- Naming: types `UpperCamelCase`, functions `snake_case`, DTO fields `snake_case` in Rust and
  `camelCase` on the wire (`#[serde(rename_all = "camelCase")]`).
- Module layout: one responsibility per module; `mod.rs` is avoided in favour of `foo.rs`.
- No `println!`/`eprintln!` in libraries; use `tracing`.

## 5. Architecture rules

- Ports and adapters. Domain logic never knows about Kubernetes HTTP, Tauri, or the webview.
  Define traits in `oxidelens-core`, implement them in `oxidelens-kube`/`oxidelens-app`.
- The Tauri layer is thin: argument validation, mapping to services, error serialisation.
  No business logic in command handlers.
- State: one `AppState` owned by Tauri, holding `Arc` service handles. Connections are keyed by
  a stable `ClusterId`; never key by display name.
- Long-running watches stream to the UI through Tauri events, not polling. Watches must be
  cancellable and must clean up on disconnect.
- Secrets: kubeconfig credentials, tokens, and certificates never appear in logs, errors, or
  DTOs. Redact on serialisation where relevant.
- Feature seams for future extensions: define service traits so a Node sidecar or WASM plugin
  host can be added without rewriting call sites.

## 6. Frontend conventions

- React + TypeScript + Vite. Strict TypeScript (`strict`, `noUncheckedIndexedAccess`).
- The renderer talks to Rust only through the typed bridge in `apps/desktop/ui/src/api`.
  Keep IPC payload types in one place and mirror them in Rust DTOs.
- No Node.js APIs in the renderer. No `electron` imports.
- UI parity target: the Freelens renderer, vendored at `vendor/freelens`. Its browser build uses
  `vendor/freelens/oxide` for the Tauri entry, Electron shims, and Node polyfills. Do not edit
  upstream files when a shim or an overlay in `oxide/` can carry the change. The interim shell
  under `apps/desktop/ui` remains until the vendored renderer reaches parity.
- Accessibility and keyboard behaviour are part of parity, not polish.
- Brand fonts: Open Sans for the interface (Lens 2026.11's variable font), JetBrains Mono for
  code and logs. Both are bundled in `vendor/freelens/oxide/fonts` and applied by
  `oxide/fonts.scss`; the terminal and editor fonts remain user preferences, seeded with JetBrains
  Mono at 13px by the shell. The interface is 14px/21px at weight 500.
- Lens parity: the app follows the system appearance (light or dark) and the renderer uses the
  Lens palette: the default theme's tokens in
  `vendor/freelens/packages/core/src/features/theme/files/common/freelens.theme.yaml` carry Lens'
  colours, and `vendor/freelens/oxide/lens-parity.scss` carries the structural differences (the
  grey current-item pill, table borders and 39px rows, the sidebar's cluster dropdown, the tab
  shape). `oxide/typography.scss` keeps the 14/12/16 type steps and the per-column minimum widths
  that stop table headers from being clipped. Change these files, not other vendored sources.

## 7. Extensions (deferred)

FreeLens extensions are JS/TS modules injected into the main and renderer processes. The
long-term plan is a compatibility host as a separate process (Node sidecar or embedded runtime),
speaking a versioned protocol to the Rust core. Until then:

- Keep the extension-facing API surface in mind when designing services.
- Do not hard-code assumptions that only one cluster/one window exists.

## 8. Testing

- Every crate has unit tests. Pure domain logic is tested without I/O.
- Kubernetes adapters are tested with fixture kubeconfigs and, where useful, `kube`'s mock
  client. No test may require a live cluster by default. Live checks are marked `#[ignore]` and
  run explicitly: `OXIDELENS_LIVE_CONTEXT=<context> cargo test -p oxidelens-kube --test
  live_cluster -- --ignored`.
- Application services are tested with fake ports (in-memory implementations).
- Tauri commands are tested at the service level; do not spin up a webview in tests.
- Test names describe behaviour: `returns_error_when_context_is_missing`.
- Run before every commit:
  - `cargo fmt --all -- --check`
  - `cargo clippy --workspace --all-targets -- -D warnings`
  - `cargo test --workspace`
  - frontend: `npm run typecheck && npm run build` (in `apps/desktop/ui`)

## 9. Git workflow

- `main` is protected by convention: no direct feature commits.
- Work happens on short-lived branches named `<type>/<slug>`, e.g. `feat/kubeconfig-cluster-list`,
  `fix/pod-log-stream-leak`, `chore/repository-bootstrap`, `docs/architecture`.
- Commit messages follow Conventional Commits, in English:
  `type(scope): imperative summary`, types: `feat`, `fix`, `docs`, `chore`, `refactor`, `test`,
  `perf`, `build`, `ci`.
- Commits are logical units: one concern per commit, building and tested. No "wip" commits on
  `main`.
- Merge into `main` with `git merge --no-ff <branch>` so branch history is preserved. Delete the
  branch after merge only if it has no follow-up work.
- Never commit secrets, `.env*`, kubeconfigs, or the `reference/` checkout.
- `.gitignore` is authoritative; review `git status` and stage explicit paths.
- Releases are cut from `main` only: bump the workspace and renderer versions,
  merge a `chore(release): vX.Y.Z` commit, then push an annotated `vX.Y.Z` tag.
  Tags must be strict SemVer and match the versions; see `docs/releasing.md`.

## 10. Documentation

- English is the primary language for code, comments, commits, and docs.
- User-facing/project docs are mirrored in Russian with the `_RU` suffix:
  `README.md`/`README_RU.md`, `AGENTS.md`/`AGENTS_RU.md`,
  `docs/architecture.md`/`docs/architecture_RU.md`, and so on.
- When behaviour or architecture changes, update the docs in the same commit.
- Record non-obvious decisions as short ADR-style sections in `docs/architecture.md`.

## 11. Performance budgets (targets)

- Idle (window open, no cluster): < 150 MB RSS total.
- One connected cluster, 5k pods: < 400 MB RSS.
- Cold start to interactive: < 1.5 s on Apple silicon.
- No busy polling; event-driven watches only.

These are targets, not yet enforced. When benchmarks exist, record the measured numbers in
`docs/roadmap.md` next to the milestone that introduced them.

## 12. Definition of done

A change is done when: code builds without warnings, tests cover the new behaviour, docs
(including `_RU` mirrors) are updated, `AGENTS.md` reflects structural changes, and the change
is merged into `main` with a Conventional Commit history.
