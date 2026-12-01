import { dirname, resolve } from "node:path";
import { fileURLToPath } from "node:url";

import tailwindcss from "@tailwindcss/postcss";
import react from "@vitejs/plugin-react";
import { defineConfig, type Plugin } from "vite";

import { standardDecorators } from "../scripts/vite-plugin-standard-decorators.mjs";

const here = dirname(fileURLToPath(import.meta.url));
const oxide = resolve(here, "../oxide");

// Exact matches only: a package whose name starts with a builtin, such as
// "path-to-regexp", must stay untouched.
const aliases: Array<{ find: RegExp; replacement: string }> = [
  { find: /^electron$/, replacement: resolve(oxide, "electron-shim.ts") },
  { find: /^(node:)?assert$/, replacement: "assert" },
  { find: /^(node:)?buffer$/, replacement: "buffer" },
  { find: /^(node:)?child_process$/, replacement: resolve(oxide, "child-process-shim.ts") },
  { find: /^(node:)?crypto$/, replacement: "crypto-browserify" },
  { find: /^(node:)?events$/, replacement: "events" },
  { find: /^(node:)?fs$/, replacement: resolve(oxide, "fs-shim.ts") },
  { find: /^(node:)?fs\/promises$/, replacement: resolve(oxide, "fs-promises-shim.ts") },
  // graceful-fs monkey-patches its `require("fs")` result; the shim is an ES
  // module namespace, whose properties are getters. Use the shim directly.
  { find: /^graceful-fs$/, replacement: resolve(oxide, "fs-shim.ts") },
  { find: /^(node:)?os$/, replacement: resolve(oxide, "os-shim.ts") },
  { find: /^(node:)?path$/, replacement: resolve(oxide, "path-shim.ts") },
  { find: /^(node:)?process$/, replacement: "process/browser" },
  // The JSON API client frames list parameters with `node:querystring`, which
  // Vite would otherwise leave as an empty browser-external module.
  { find: /^(node:)?querystring$/, replacement: resolve(oxide, "querystring-shim.ts") },
  { find: /^(node:)?stream$/, replacement: "stream-browserify" },
  { find: /^(node:)?timers$/, replacement: "timers-browserify" },
  { find: /^(node:)?tty$/, replacement: "tty-browserify" },
  { find: /^(node:)?url$/, replacement: "url" },
  // Only the `node:` specifier: the shim itself imports the `util` package,
  // and aliasing the bare name would make that import resolve to the shim.
  { find: /^node:util$/, replacement: resolve(oxide, "util-shim.ts") },
  { find: /^(node:)?vm$/, replacement: "vm-browserify" },
  { find: /^(node:)?zlib$/, replacement: "browserify-zlib" },
  // `conf` reads its JSON file synchronously, which a webview cannot do. The
  // shim serves the store from a localStorage cache the shell fills.
  { find: /^conf$/, replacement: resolve(oxide, "conf-shim.ts") },
  // The renderer probes a local port after stopping a forward. Rust stops the
  // process before the request resolves, and `net` has no browser equivalent.
  { find: /^tcp-port-used$/, replacement: resolve(oxide, "tcp-port-used-shim.ts") },
];

// Cluster frames must stay on the same origin behind Tauri's custom protocol;
// upstream addresses them through a subdomain. A resolver plugin replaces the
// module regardless of whether it is imported through a relative or aliased
// specifier, which a plain Vite alias does not handle for relative imports.
function clusterFrameUrlShim(): Plugin {
  const upstream = resolve(here, "../freelens/packages/core/src/common/utils/cluster-id-url-parsing");
  const shim = resolve(oxide, "cluster-frame-url.ts");

  return {
    name: "oxide-cluster-frame-url",
    enforce: "pre",
    resolveId(source) {
      if (source === upstream || source.endsWith("cluster-id-url-parsing")) {
        return shim;
      }

      return null;
    },
  };
}

export default defineConfig({
  root: oxide,
  base: "./",
  plugins: [standardDecorators(), clusterFrameUrlShim(), react()],
  resolve: {
    alias: aliases,
  },
  define: {
    "process.env.NODE_ENV": JSON.stringify("production"),
    global: "globalThis",
  },
  css: {
    postcss: {
      plugins: [tailwindcss()],
    },
    modules: {
      generateScopedName: "[name]__[local]--[hash:base64:5]",
    },
  },
  worker: {
    format: "es",
  },
  build: {
    outDir: resolve(oxide, "dist"),
    emptyOutDir: true,
    minify: false,
    sourcemap: true,
    target: "esnext",
  },
});
