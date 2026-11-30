# OxideLens renderer entry

The upstream Freelens renderer is written for an Electron renderer with Node
integration. This directory supplies the browser-side substitutions:

- `index.html`, `index.ts` — Tauri entry point; imports the upstream renderer.
- `polyfills.ts` — `process`, `Buffer`, `global`, and `setImmediate` globals.
- `electron-shim.ts` — `ipcRenderer`, `shell`, `webFrame`, and inert
  placeholders for main-process APIs.
- `tauri-api.ts` — dynamic access to the Tauri global and the `freelens:ipc`
  event.
- `fs-shim.ts`, `fs-promises-shim.ts`, `child-process-shim.ts` — fail-loud
  placeholders until these operations are implemented as Rust commands.
- `../freelens/vite.oxide.config.ts` — browser-target Vite config and node
  polyfill aliases.

Build from the repository root:

```sh
scripts/build-oxide-renderer.sh
```

The output is `vendor/freelens/oxide/dist`, which the Tauri shell serves when
the OxideLens renderer configuration is selected.
