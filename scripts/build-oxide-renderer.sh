#!/usr/bin/env bash
# Install the pinned Freelens workspace dependencies and build the renderer for
# the Tauri webview. Output: vendor/freelens/oxide/dist.
#
# Requires Node 24 (the engine pinned by Freelens) and network access on the
# first run for pnpm and the workspace dependencies.

set -euo pipefail

repo_root="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"
vendor="$repo_root/vendor/freelens"

node_major="$(node -p 'process.versions.node.split(".")[0]')"

if (( node_major < 24 )); then
  echo "error: Freelens requires Node 24 or newer (found $(node --version))" >&2
  echo "hint: run the build under Node 24, for example: npx -y node@24 scripts/build-oxide-renderer.sh" >&2
  exit 1
fi

cd "$vendor"

if command -v pnpm >/dev/null 2>&1; then
  pnpm install --frozen-lockfile
else
  npx --yes pnpm@12.21.0 install --frozen-lockfile
fi

./node_modules/.bin/vite build --config freelens/vite.oxide.config.ts

echo "Renderer written to vendor/freelens/oxide/dist"
