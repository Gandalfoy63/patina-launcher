#!/usr/bin/env bash
# Regenerates the launcher icons from shared/packages/ui/src/brand/app-icon.svg.
# Keeps only the sizes Windows and Linux use (macOS, iOS and the stores are out of scope).
set -euo pipefail

root=$(cd "$(dirname "$0")/.." && pwd)
icons="$root/crates/launcher/icons"

pnpm --dir "$root" exec tauri icon "$root/shared/packages/ui/src/brand/app-icon.svg" --output "$icons"
rm -rf "$icons/android" "$icons/ios" "$icons/icon.icns" "$icons"/Square*.png "$icons/StoreLogo.png"
echo "Icons written to crates/launcher/icons"
