#!/usr/bin/env bash
# Rebuilds the sample plugin the plugin runtime's tests load.
# Needs the wasm32-wasip2 target: rustup target add wasm32-wasip2
set -euo pipefail
root="$(cd "$(dirname "$0")/.." && pwd)"
fixture="$root/crates/plugins/tests/fixtures/sample-plugin"
cargo build --release --target wasm32-wasip2 --manifest-path "$fixture/Cargo.toml" --target-dir "$root/target/plugin-fixture"
cp "$root/target/plugin-fixture/wasm32-wasip2/release/sample_plugin.wasm" "$fixture.wasm"
echo "Wrote $fixture.wasm"
