#!/usr/bin/env bash
# Rebuilds ../guest.wasm, the component tests/host.rs loads, and
# ../guest-plain.wasm, the same guest without the event handler. Needs cargo with
# the wasm32-unknown-unknown target, lld and wasm-tools on the path; on NixOS,
# inside the repo's nix-shell: `nix-shell -p lld wasm-tools --run 'just plugin-guest'`.
set -euo pipefail
here="$(cd "$(dirname "$0")" && pwd)"
target="${PLUGIN_GUEST_TARGET_DIR:-$here/target}"
(cd "$here" && CARGO_TARGET_DIR="$target" cargo build --release --locked --target wasm32-unknown-unknown)
wasm-tools component new \
  "$target/wasm32-unknown-unknown/release/scoria_plugin_test_guest.wasm" \
  -o "$here/../guest.wasm"
(cd "$here" && CARGO_TARGET_DIR="$target/plain" cargo build --release --locked --no-default-features --target wasm32-unknown-unknown)
wasm-tools component new \
  "$target/plain/wasm32-unknown-unknown/release/scoria_plugin_test_guest.wasm" \
  -o "$here/../guest-plain.wasm"
ls -l "$here/../guest.wasm" "$here/../guest-plain.wasm"
