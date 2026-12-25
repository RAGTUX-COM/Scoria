#!/usr/bin/env bash
# Rebuilds the components tests/host.rs loads from this guest: ../guest.wasm
# (the event handler, the settings tab, menu rows and suggest modals, in a
# world the guest writes itself), ../guest-events.wasm and
# ../guest-settings.wasm (the handler or the tab, the worlds `plugin-events`
# and `plugin-settings`), ../guest-plain.wasm (none: the world `plugin`) and
# ../guest-workspace.wasm (the vault's event handler and the workspace's, in
# a world of the guest's own), ../guest-protocol.wasm (the links' handler
# alone, a second world's export joined to `plugin`) and
# ../guest-protocol-late.wasm (a links' handler that changes a file and then
# does not answer `ok`). ../guest-0.8.wasm is not
# rebuilt: it is the guest as releases 0.8.1 and 0.8.2 had it, kept to show
# that a component built for their world still loads. ../lift.wasm is put
# together from ../lift, a core module written by hand. Needs cargo with
# the wasm32-unknown-unknown target, lld and wasm-tools on the path; on NixOS,
# inside the repo's nix-shell: `nix-shell -p lld wasm-tools --run 'jig plugin-guest'`.
set -euo pipefail
here="$(cd "$(dirname "$0")" && pwd)"
target="${PLUGIN_GUEST_TARGET_DIR:-$here/target}"
(cd "$here" && CARGO_TARGET_DIR="$target" cargo build --release --locked --target wasm32-unknown-unknown)
wasm-tools component new \
  "$target/wasm32-unknown-unknown/release/scoria_plugin_test_guest.wasm" \
  -o "$here/../guest.wasm"
for one in events settings workspace protocol protocol-late; do
  (cd "$here" && CARGO_TARGET_DIR="$target/$one" cargo build --release --locked --no-default-features --features "$one" --target wasm32-unknown-unknown)
  wasm-tools component new \
    "$target/$one/wasm32-unknown-unknown/release/scoria_plugin_test_guest.wasm" \
    -o "$here/../guest-$one.wasm"
done
(cd "$here" && CARGO_TARGET_DIR="$target/plain" cargo build --release --locked --no-default-features --target wasm32-unknown-unknown)
wasm-tools component new \
  "$target/plain/wasm32-unknown-unknown/release/scoria_plugin_test_guest.wasm" \
  -o "$here/../guest-plain.wasm"
# The hand-written guest: its world includes the package's, which is laid out
# beside it as a dependency for the length of the build.
lift="$(mktemp -d)"
trap 'rm -rf "$lift"' EXIT
mkdir -p "$lift/deps/plugin"
cp "$here/../lift/world.wit" "$lift/"
cp "$here/../../wit/plugin.wit" "$lift/deps/plugin/"
wasm-tools component embed "$lift" --world lift "$here/../lift/lift.wat" -o "$lift/core.wasm"
wasm-tools component new "$lift/core.wasm" -o "$here/../lift.wasm"
ls -l "$here"/../guest.wasm "$here"/../guest-events.wasm "$here"/../guest-settings.wasm "$here"/../guest-plain.wasm "$here"/../guest-workspace.wasm "$here"/../guest-protocol.wasm "$here"/../guest-protocol-late.wasm "$here"/../lift.wasm
