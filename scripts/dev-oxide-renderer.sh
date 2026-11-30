#!/usr/bin/env bash
# Build the vendored renderer once and serve the static output for `tauri dev
# --config apps/desktop/src-tauri/tauri.oxide.conf.json`.

set -euo pipefail

repo_root="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"

"$repo_root/scripts/build-oxide-renderer.sh"

exec python3 -m http.server 4173 --directory "$repo_root/vendor/freelens/oxide/dist"
