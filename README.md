# OxideLens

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
apps/desktop        Tauri shell + React renderer (IPC commands, capabilities)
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

# Desktop app (Tauri + Vite)
cd apps/desktop/ui && npm install
cd .. && cargo tauri dev   # or: cargo run --manifest-path apps/desktop/Cargo.toml
```

## License and attribution

MIT. OxideLens is independent software but reuses UI code and design from Freelens/OpenLens;
their copyright notices are preserved in [`NOTICE`](NOTICE).
