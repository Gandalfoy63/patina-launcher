#!/usr/bin/env bash
# Starts the Patina launcher from a checkout.
#
#   scripts/launch.sh             development mode: hot reload, debug build
#   scripts/launch.sh --release   optimized build, rebuilt when the sources changed
#
# Dependencies install on the first run.
set -euo pipefail

root=$(cd "$(dirname "$0")/.." && pwd)
cd "$root"

usage() {
  sed -n '2,7p' "$0" | sed 's/^# \{0,1\}//'
}

if [[ ! -d node_modules ]]; then
  echo "Installing frontend dependencies"
  pnpm install --frozen-lockfile
fi

case "${1:-}" in
  "")
    exec pnpm launcher
    ;;
  --release)
    # Cargo and Vite rebuild only what changed, so this is quick after the first build.
    pnpm tauri build --no-bundle
    binary=target/release/patina
    [[ -x "$binary" ]] || binary=target/release/patina.exe
    exec "$binary"
    ;;
  -h | --help)
    usage
    ;;
  *)
    usage >&2
    exit 2
    ;;
esac
