# Vendored Freelens renderer

This directory contains the Freelens monorepo at a pinned upstream commit. It
is the source of the OxideLens renderer; the Electron main process, the
Electron runtime, and the packaging scripts are not used.

| Field | Value |
| --- | --- |
| Upstream | https://github.com/freelensapp/freelens |
| Tag | `v2.1.0` |
| Commit | `c4700f914040d55207078f34cb37385686d61e7b` |
| License | MIT (see `LICENSE`) |

## What is included

- `freelens/` — the application package: renderer sources, build tooling, static assets.
- `packages/` — workspace packages used by the renderer and shared code.
- Root workspace files: `package.json`, `pnpm-lock.yaml`, `pnpm-workspace.yaml`,
  `patches/`, `scripts/`, TypeScript configuration.

## What is excluded

- `.git/`, `node_modules/`, `docs/`, `.github/`, `plugins/`, `schemas/`,
  `freelens/integration/`, built output (`freelens/static/build/`).
- Test files (`*.test.*`, `__tests__/`).

Excluded files do not participate in the renderer build. Do not add them back
without a reason recorded in the same commit.

## OxideLens additions

Files that do not come from upstream are kept in `oxide/` and in
`freelens/vite.oxide.config.ts`:

- `oxide/` — Tauri entry point, Electron and Node shims, polyfills.
- `freelens/vite.oxide.config.ts` — browser-target Vite configuration.
- Root `package.json` / `pnpm-lock.yaml` — browser polyfill devDependencies:
  `assert`, `buffer`, `events`, `path-browserify`, `process`, `stream-browserify`,
  `url`, `util`, `os-browserify`, `crypto-browserify`, `timers-browserify`,
  `browserify-zlib`, `vm-browserify`, `tty-browserify`.

Keep changes to upstream files to a minimum. When a change is unavoidable,
record it in `docs/architecture.md` and prefer a patch in `oxide/` over editing
a large upstream file.

## Updating

1. Check out the new tag in a local upstream clone.
2. Re-run the import with the same exclusions (see `scripts/vendor-freelens.sh`).
3. Reapply or adapt the files under `oxide/`.
4. Run the renderer build and the Tauri root-frame smoke check.
5. Update this table and the compatibility notes in `docs/architecture.md`.
