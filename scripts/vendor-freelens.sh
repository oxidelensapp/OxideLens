#!/usr/bin/env bash
# Import the Freelens renderer sources into vendor/freelens.
#
# Usage: scripts/vendor-freelens.sh <upstream-checkout> [target]
#
# The upstream checkout must already be at the pinned commit recorded in
# vendor/freelens/UPSTREAM.md. OxideLens additions (UPSTREAM.md, oxide/ and the
# Vite config) are preserved across imports.

set -euo pipefail

upstream="${1:?usage: scripts/vendor-freelens.sh <upstream-checkout> [target]}"
target="${2:-vendor/freelens}"

if [[ ! -f "$upstream/package.json" || ! -d "$upstream/packages" ]]; then
  echo "error: $upstream does not look like a Freelens checkout" >&2
  exit 1
fi

mkdir -p "$target"

rsync -a --delete \
  --exclude '.git' \
  --exclude 'node_modules' \
  --exclude 'docs' \
  --exclude '.github' \
  --exclude 'plugins' \
  --exclude 'schemas' \
  --exclude 'integration' \
  --exclude 'static/build' \
  --exclude '*.test.*' \
  --exclude '__tests__' \
  --exclude 'UPSTREAM.md' \
  --exclude 'oxide' \
  --exclude 'vite.oxide.config.ts' \
  "$upstream"/ "$target"/

echo "Imported $upstream into $target"
