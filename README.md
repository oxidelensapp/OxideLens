# OxideLens

[![CI](https://github.com/tox1koman/OxideLens/actions/workflows/ci.yml/badge.svg)](https://github.com/tox1koman/OxideLens/actions/workflows/ci.yml)
[![Release](https://github.com/tox1koman/OxideLens/actions/workflows/release.yml/badge.svg)](https://github.com/tox1koman/OxideLens/actions/workflows/release.yml)

OxideLens is a Rust reimplementation of the [Freelens](https://github.com/freelensapp/freelens)
Kubernetes IDE (the maintained OpenLens fork). It targets full feature parity with the same
user interface, but with a Rust core and a Tauri shell instead of Electron and Node.js.

Status: early foundation. See [`docs/roadmap.md`](docs/roadmap.md).

## Why

Electron ships a full Chromium and Node.js runtime per window; a Kubernetes IDE with many
watches compounds that cost. OxideLens keeps the web UI (system WebView via Tauri) and moves
the Kubernetes client, cluster lifecycle, and data processing into Rust.

## Architecture

```
apps/desktop        Tauri shell (src-tauri) + React renderer (ui)
crates/oxidelens-app    application services (use-cases)
crates/oxidelens-core   domain model, ports, errors (no I/O)
crates/oxidelens-kube   kube-rs adapters (kubeconfig, clients, readers)
```

Dependencies point inward; the Tauri layer is a thin adapter. See
[`docs/architecture.md`](docs/architecture.md) and [`AGENTS.md`](AGENTS.md).

## Requirements

- Rust 1.100.1 (installed via rustup; pinned in `rust-toolchain.toml`)
- Node.js 22+ and npm
- macOS with Xcode Command Line Tools (Windows/Linux support is planned)
- A kubeconfig at `$KUBECONFIG` or `~/.kube/config`

## Development

```sh
# Rust checks
cargo fmt --all -- --check
cargo clippy --workspace --all-targets -- -D warnings
cargo test --workspace

# Desktop app (Tauri + Vite). Two terminals:
cd apps/desktop/ui && npm install && npm run dev
cargo run -p oxidelens-desktop
```

The debug build loads the Vite dev server (`http://localhost:5173`), so start it first. Release
builds embed `apps/desktop/ui/dist`; run `npm run build` before `cargo build --release`.

## Releases

Stable macOS builds are published from SemVer tags (`vX.Y.Z`) to
[GitHub Releases](https://github.com/tox1koman/OxideLens/releases). Tagging and
version rules are documented in [`docs/releasing.md`](docs/releasing.md).

## License and attribution

MIT. OxideLens is independent software but reuses UI code and design from Freelens/OpenLens;
their copyright notices are preserved in [`NOTICE`](NOTICE).
