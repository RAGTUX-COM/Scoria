#!/usr/bin/env bash
set -euo pipefail

SCRIPT_DIR="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
ROOT_DIR="$(cd "$SCRIPT_DIR/../../.." && pwd)"

if [[ -d "$HOME/.cargo/bin" ]]; then
  export PATH="$HOME/.cargo/bin:$PATH"
fi

CARGO_TARGET_ROOT="${CARGO_TARGET_DIR:-$ROOT_DIR/target}"
HEADER_STAGE_DIR="$ROOT_DIR/target/scoria-mobile-headers"
XCFRAMEWORK_OUT="$ROOT_DIR/target/ScoriaMobile.xcframework"
HEADER_SRC="$ROOT_DIR/crates/scoria-mobile/include/scoria_mobile.h"

for target in aarch64-apple-ios aarch64-apple-ios-sim; do
  if ! rustup target list --installed | grep -qx "$target"; then
    echo "Installing missing Rust target: $target"
    rustup target add "$target"
  fi
done

echo "Building scoria-mobile for iOS device and simulator..."
cargo build --manifest-path "$ROOT_DIR/Cargo.toml" --release --target aarch64-apple-ios -p scoria-mobile
cargo build --manifest-path "$ROOT_DIR/Cargo.toml" --release --target aarch64-apple-ios-sim -p scoria-mobile

rm -rf "$HEADER_STAGE_DIR" "$XCFRAMEWORK_OUT"
mkdir -p "$HEADER_STAGE_DIR" "$(dirname "$XCFRAMEWORK_OUT")"
cp "$HEADER_SRC" "$HEADER_STAGE_DIR/scoria_mobile.h"

cat > "$HEADER_STAGE_DIR/module.modulemap" <<'EOF'
module ScoriaMobileFFI {
    header "scoria_mobile.h"
    export *
}
EOF

xcodebuild -create-xcframework \
  -library "$CARGO_TARGET_ROOT/aarch64-apple-ios/release/libscoria_mobile.a" \
  -headers "$HEADER_STAGE_DIR" \
  -library "$CARGO_TARGET_ROOT/aarch64-apple-ios-sim/release/libscoria_mobile.a" \
  -headers "$HEADER_STAGE_DIR" \
  -output "$XCFRAMEWORK_OUT"

echo "Built $XCFRAMEWORK_OUT"
