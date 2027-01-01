#!/usr/bin/env bash
set -euo pipefail

SCRIPT_DIR="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
ROOT_DIR="$(cd "$SCRIPT_DIR/../../.." && pwd)"

if [[ -d "$HOME/.cargo/bin" ]]; then
  export PATH="$HOME/.cargo/bin:$PATH"
fi

if ! command -v cargo-ndk >/dev/null 2>&1; then
  echo "error: cargo-ndk not found. Install it with: cargo install cargo-ndk" >&2
  exit 1
fi

for target in aarch64-linux-android armv7-linux-androideabi x86_64-linux-android; do
  if ! rustup target list --installed | grep -qx "$target"; then
    echo "Installing missing Rust target: $target"
    rustup target add "$target"
  fi
done

JNI_LIBS_OUT="$ROOT_DIR/mobile/android/app/src/main/jniLibs"
mkdir -p "$JNI_LIBS_OUT"

echo "Building scoria-mobile shared libraries for Android ABIs..."
cargo ndk \
  -t arm64-v8a \
  -t armeabi-v7a \
  -t x86_64 \
  -o "$JNI_LIBS_OUT" \
  build --manifest-path "$ROOT_DIR/Cargo.toml" --release -p scoria-mobile

echo "Built JNI libraries in $JNI_LIBS_OUT"
