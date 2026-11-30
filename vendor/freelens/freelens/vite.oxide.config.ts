import { dirname, resolve } from "node:path";
import { fileURLToPath } from "node:url";

import tailwindcss from "@tailwindcss/postcss";
import react from "@vitejs/plugin-react";
import { defineConfig } from "vite";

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
  { find: /^(node:)?os$/, replacement: "os-browserify/browser" },
  { find: /^(node:)?path$/, replacement: "path-browserify" },
  { find: /^(node:)?process$/, replacement: "process/browser" },
  { find: /^(node:)?stream$/, replacement: "stream-browserify" },
  { find: /^(node:)?timers$/, replacement: "timers-browserify" },
  { find: /^(node:)?tty$/, replacement: "tty-browserify" },
  { find: /^(node:)?url$/, replacement: "url" },
  { find: /^(node:)?util$/, replacement: "util" },
  { find: /^(node:)?vm$/, replacement: "vm-browserify" },
  { find: /^(node:)?zlib$/, replacement: "browserify-zlib" },
];

export default defineConfig({
  root: oxide,
  base: "./",
  plugins: [standardDecorators(), react()],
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
